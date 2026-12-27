//! Движок воспроизведения: очередь, сессия волны, предзагрузка и аудиопоток.

mod engine;
mod queue;
pub mod trailer;
mod wave_session;

use crate::api::{Account, Batch, Res, Track, WAVE};
use crate::audio::decode::Decoded;
use crate::audio::eq::EqParams;
use crate::audio::stream::Buf;
use std::collections::HashSet;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use engine::Engine;
use wave_session::Resume;

#[derive(Clone, PartialEq, Default, Debug)]
pub enum Status {
    #[default]
    LoggedOut,
    Connecting,
    Ready,
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum ListKind {
    Playlist,
    Album,
    Artist,
    Likes,
    Tracks,
}

/// Что сейчас играет.
#[derive(Clone, PartialEq, Debug, Default)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Source {
    #[default]
    Wave,
    /// Волна по станции: `artist:ID`, `track:ID`, `album:ID`, `playlist:UID_KIND`.
    Seed { station: String, header: String, title: String },
    List { kind: ListKind, id: String, title: String },
}

impl Source {
    pub fn station(&self) -> Option<&str> {
        match self {
            Source::Wave => Some(WAVE),
            Source::Seed { station, .. } => Some(station),
            Source::List { .. } => None,
        }
    }
}

/// Что играть, когда список закончится.
#[derive(Clone, Debug)]
pub enum After {
    Loop,
    Wave(Source),
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Default)]
pub struct Shared {
    pub status: Status,
    pub(super) account_request: u64,
    pub uid: String,
    pub login: String,
    pub has_plus: bool,
    pub track: Option<Track>,
    pub source: Source,
    pub upcoming: Vec<Track>,
    pub playing: bool,
    /// Пауза по воле слушателя, а не ожидание следующего трека.
    pub paused: bool,
    pub likes_revision: i32,
    /// Текущий трек в «Не нравится».
    pub disliked: bool,
    pub loading: bool,
    pub position: f32,
    pub(super) track_generation: u64,
    pub(super) seek_request: u64,
    pub duration: f32,
    pub volume: f32,
    pub repeat: Repeat,
    pub shuffle: bool,
    pub error: Option<(String, Instant)>,
    /// Трек продолжен с того места, где его оставили в прошлый раз: плеер виден сразу, на паузе.
    pub resumed: bool,
    /// Формат играющего файла: «MP3 320», «AAC».
    pub format: String,
    /// Сколько прослушиваний принял сервер: по нему обновляется история.
    pub plays_sent: u64,
}

pub const SEEK_FAILED_MESSAGE: &str = "Не удалось перемотать трек";

impl Shared {
    /// A playback occurrence, not a catalog track ID: repeating the same track
    /// starts a new generation and invalidates a gesture begun on the old one.
    pub fn track_generation(&self) -> u64 { self.track_generation }
}

/// Как положение ползунка громкости переводится в усиление.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Loudness {
    Square,
    /// 50 дБ на всю шкалу: каждый шаг ползунка на слух одинаковый (#44).
    Decibels,
}

pub enum Cmd {
    Login(String),
    /// Runtime own-app PKCE grant (or an encrypted session bound to the same
    /// configured app). The actor verifies this exact app ID, never an unbound fallback.
    LoginBound { token: String, client_id: String },
    Logout,
    PlayPause,
    /// Снять с паузы (если уже играет — ничего не делать).
    Resume,
    /// Explicit system-media intent. Repeated Play or Pause never toggles twice.
    SetPlaying(bool),
    #[cfg(target_os = "android")]
    FocusInterrupted,
    #[cfg(target_os = "android")]
    FocusReturned,
    Next,
    Prev,
    Seek(f32),
    Volume(f32),
    /// Уровень мультимедиа на телефоне. Звук уже регулирует сама система.
    #[cfg(any(target_os = "android", test))]
    SystemVolume(i32, i32),
    Loudness(Loudness),
    LikeTrack(Track, Option<LikeCompleted>),
    Dislike(Option<LikeCompleted>),
    /// Дизлайк трека из меню или снять его, если уже стоит; трек не пропускается.
    DislikeTrack(Track, Option<LikeCompleted>),
    Wave(Source),
    /// Заново начать «Мою волну» с настройками (seeds `setting…`).
    TuneWave(Vec<String>),
    PlayList { source: Source, tracks: Vec<Track>, start: usize, after: After },
    /// Перейти к треку из очереди (индекс в `upcoming`).
    Jump(usize),
    Repeat(Repeat),
    Shuffle(bool),
    /// «Играть следующим» (`next`) или «Добавить в конец очереди».
    Enqueue { tracks: Vec<Track>, next: bool },
    /// Переключатель «Треки 18+».
    AllowExplicit(bool),
    /// Сколько треки перетекают друг в друга; ноль — без кроссфейда.
    Crossfade(Duration),
    /// Приложение закрывается: записать в Ynison, где остановились, и ответить.
    Leave(Sender<()>),
    /// Перевести воспроизведение на другое устройство (`Some(id)`) или забрать на это (`None`).
    TransferDevice(Option<String>, Box<dyn FnOnce(Res<()>) + Send>),
}

#[derive(Clone, PartialEq, Eq)]
struct PrefetchKey {
    id: String,
    quality: u8,
}

impl PrefetchKey {
    fn current(id: &str) -> Self {
        Self { id: id.to_owned(), quality: crate::api::QUALITY.load(std::sync::atomic::Ordering::Relaxed) }
    }

    fn matches(&self, id: &str) -> bool {
        self.id == id && self.quality == crate::api::QUALITY.load(std::sync::atomic::Ordering::Relaxed)
    }
}

type Audio = (Arc<Buf>, Decoded, String);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reaction {
    Like,
    Dislike,
}

impl Reaction {
    fn applied(self, saved: Option<Self>, remove: bool) -> Option<Self> {
        if remove { saved.filter(|old| *old != self) } else { Some(self) }
    }
}

enum Msg {
    Cmd(Cmd),
    Session(u64, Cmd),
    Seek { seconds: f32, track_generation: u64, request: u64 },
    Account(u64, Res<Account>),
    Likes(String, Res<Vec<String>>),
    Dislikes(String, Res<Vec<String>>),
    ReactionFinished { uid: String, id: String, seq: u64, kind: Reaction, remove: bool, result: Res<()> },
    Batch { res: Res<Batch>, replace: bool, gen: u64 },
    Audio { gen: u64, res: Res<Audio> },
    Prefetch { request: u64, key: PrefetchKey, res: Res<Audio> },
    Resume(u64, Res<Option<Resume>>),
    Remote { request: u64, paused: bool, res: Res<Option<Resume>> },
    TransferOut,
    Claimed { res: Res<Option<Resume>>, done: Box<dyn FnOnce(Res<()>) + Send> },
    PlaySent,
}

type Notify = Arc<dyn Fn() + Send + Sync>;
pub type LikeCompleted = Box<dyn FnOnce(&Track, bool, &Res<()>) + Send>;
type Job = Box<dyn FnOnce() + Send>;
pub type Likes = Arc<Mutex<HashSet<String>>>;

#[derive(Clone)]
pub struct Player {
    tx: Sender<Msg>,
    shared: Arc<Mutex<Shared>>,
    likes: Likes,
    dislikes: Likes,
    pub eq: Arc<EqParams>,
}

impl Player {
    pub fn spawn(notify: Notify) -> Player {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared { volume: 0.6, ..Default::default() }));
        let likes: Likes = Default::default();
        let eq: Arc<EqParams> = Default::default();
        let dislikes: Likes = Default::default();
        let p = Player { tx: tx.clone(), shared: shared.clone(), likes: likes.clone(), dislikes: dislikes.clone(), eq: eq.clone() };
        thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let mut engine = Engine::new(tx, shared, likes, notify, eq);
                engine.dislikes = dislikes;
                engine.run(rx)
            })
            .expect("audio thread");
        p
    }

    pub fn send(&self, c: Cmd) {
        let status = match &c { Cmd::Login(_) | Cmd::LoginBound {..} => Some(Status::Connecting), Cmd::Logout => Some(Status::LoggedOut), _ => None };
        let msg = if let Some(status) = status {
            // Make an old account unavailable to the UI immediately, even before
            // the actor receives the command. Correlate asynchronous account replies.
            let mut s = self.shared.lock().unwrap();
            s.account_request = s.account_request.wrapping_add(1);
            s.status = status;
            s.uid.clear();
            s.login.clear();
            s.has_plus = false;
            Msg::Session(s.account_request, c)
        } else { Msg::Cmd(c) };
        let _ = self.tx.send(msg);
    }

    /// Перед выходом: дождаться, пока Ynison запишет, где остановились, но не дольше 3 секунд.
    pub fn leave(&self) {
        let (done, wait) = mpsc::channel();
        self.send(Cmd::Leave(done));
        let _ = wait.recv_timeout(Duration::from_secs(3));
    }

    /// Сразу запоминаем выбранное время, иначе бегунок на миг вернётся к старой позиции.
    pub fn seek(&self, seconds: f32) -> Option<f32> {
        self.seek_checked(seconds, None, None)
    }

    /// An OS SetPosition is tied to the current track. Ignore stale IDs or
    /// absolute positions outside this track; generation guards the queued seek.
    pub fn seek_for_track(&self, track_id: &str, seconds: f32) -> Option<f32> {
        self.seek_checked(seconds, Some(track_id), None)
    }

    /// Absolute MPRIS SetPosition must match both catalog ID and the exact
    /// occurrence captured by the system callback, and reject out-of-range time.
    pub fn seek_for_track_generation(&self, id: &str, generation: u64, seconds: f32) -> Option<f32> {
        self.seek_checked(seconds, Some(id), Some(generation))
    }

    /// Commit a local UI gesture only if it still refers to the same playback
    /// occurrence. A repeated catalog track, next/previous, or logout can
    /// invalidate it between pointer-down and pointer-up. No I/O during drag.
    pub fn seek_for_generation(&self, generation: u64, seconds: f32) -> Option<f32> {
        self.seek_checked(seconds, None, Some(generation))
    }

    fn seek_checked(&self, seconds: f32, expected_id: Option<&str>, expected_generation: Option<u64>) -> Option<f32> {
        let mut s = self.shared.lock().unwrap();
        if !seconds.is_finite() || !s.duration.is_finite() || s.loading || s.track.is_none() || s.duration <= 0.0 {
            return None;
        }
        if expected_generation.is_some_and(|generation| generation != s.track_generation) {
            return None;
        }
        if let Some(id) = expected_id {
            if s.track.as_ref().map(|track| track.id.as_str()) != Some(id)
                || seconds < 0.0 || seconds > s.duration {
                return None;
            }
        }
        let seconds = seconds.clamp(0.0, s.duration);
        let request = s.seek_request.wrapping_add(1);
        self.tx.send(Msg::Seek { seconds, track_generation: s.track_generation, request }).ok()?;
        s.seek_request = request;
        s.position = seconds;
        Some(seconds)
    }

    pub fn playback_clock(&self) -> (f32, f32, bool) {
        let s = self.shared.lock().unwrap();
        (s.position, s.duration, s.playing && !s.paused)
    }

    pub fn state(&self) -> Shared {
        self.shared.lock().unwrap().clone()
    }

    pub fn is_liked(&self, id: &str) -> bool {
        self.likes.lock().unwrap().contains(id)
    }

    pub fn is_disliked(&self, id: &str) -> bool {
        self.dislikes.lock().unwrap().contains(id)
    }
}

#[cfg(test)]
mod media_command_tests {
    use super::*;
    fn player_with_track() -> (Player, mpsc::Receiver<Msg>) {
        let (tx, rx) = mpsc::channel();
        let track = crate::api::parse_track(&serde_json::json!({"id": "test-track", "title": "Synthetic"})).expect("fixture");
        let s = Shared { track: Some(track), duration: 120.0, track_generation: 19, ..Default::default() };
        (Player { tx, shared: Arc::new(Mutex::new(s)), likes: Default::default(), dislikes: Default::default(), eq: Default::default() }, rx)
    }
    #[test]
    fn desktop_release_commits_once_only_to_captured_generation() {
        let (p, rx) = player_with_track();
        let captured = p.state().track_generation();
        assert_eq!(captured, 19);
        // A replay of the same catalog ID still invalidates the old gesture.
        p.shared.lock().unwrap().track_generation = 20;
        assert_eq!(p.seek_for_generation(captured, 30.0), None);
        assert!(rx.try_recv().is_err());
        assert_eq!(p.state().position, 0.0);
        p.shared.lock().unwrap().loading = true;
        assert_eq!(p.seek_for_generation(20, 42.0), None);
        assert!(rx.try_recv().is_err());
        p.shared.lock().unwrap().loading = false;
        assert_eq!(p.seek_for_generation(20, 42.0), Some(42.0));
        assert_eq!(p.state().position, 42.0); // optimistic synchronous UI value
        assert!(matches!(rx.try_recv(), Ok(Msg::Seek { seconds:42.0, track_generation:20, request:1 })));
        assert!(rx.try_recv().is_err()); // one release = one engine command
    }
    #[test]
    fn desktop_seek_rejects_nonfinite_or_trackless_commit_and_clamps_new_length() {
        let (p, rx) = player_with_track();
        assert_eq!(p.seek_for_generation(19, f32::NAN), None);
        assert_eq!(p.seek_for_generation(19, f32::INFINITY), None);
        p.shared.lock().unwrap().duration = 80.0;
        assert_eq!(p.seek_for_generation(19, 110.0), Some(80.0));
        assert!(matches!(rx.try_recv(), Ok(Msg::Seek { seconds:80.0, .. })));
        p.shared.lock().unwrap().track = None;
        assert_eq!(p.seek_for_generation(19, 50.0), None);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn mpris_same_catalog_track_new_occurrence_rejects_old_absolute_seek() {
        let (p, rx) = player_with_track();
        p.shared.lock().unwrap().track_generation = 20;
        assert_eq!(p.seek_for_track_generation("test-track",19,60.0),None);
        assert_eq!(p.seek_for_track_generation("old-track",20,60.0),None);
        assert_eq!(p.seek_for_track_generation("test-track",20,121.0),None);
        assert!(rx.try_recv().is_err());
        assert_eq!(p.seek_for_track_generation("test-track",20,60.0),Some(60.0));
        assert!(matches!(rx.try_recv(),Ok(Msg::Seek{track_generation:20,seconds:60.0,..})));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn os_seek_ignores_stale_track_and_out_of_bounds() {
        let (p, rx) = player_with_track();
        for (id, pos) in [("old-track", 30.0), ("test-track", -1.0), ("test-track", 121.0), ("test-track", f32::NAN)] {
            assert_eq!(p.seek_for_track(id,pos), None);
        }
        assert!(rx.try_recv().is_err());
        assert_eq!(p.state().position,0.0);
    }
    #[test]
    fn os_seek_captures_current_generation_and_does_not_send_on_loading() {
        let (p, rx) = player_with_track();
        assert_eq!(p.seek_for_track("test-track", 40.0), Some(40.0));
        match rx.try_recv().unwrap() {
            Msg::Seek { seconds, track_generation, request } => {
                assert_eq!(seconds,40.0); assert_eq!(track_generation,19); assert_eq!(request,1);
            }
            _ => panic!("expected generation-bound seek"),
        }
        p.shared.lock().unwrap().loading = true;
        assert_eq!(p.seek_for_track("test-track",50.0),None);
        assert!(rx.try_recv().is_err());
        assert_eq!(p.state().position,40.0);
    }
    #[test]
    fn bound_login_advances_session_and_clears_previous_identity_synchronously() {
        let (p,rx)=player_with_track();
        {let mut s=p.shared.lock().unwrap();s.status=Status::Ready;s.uid="synthetic-old".into();
            s.login="old".into();s.has_plus=true;}
        p.send(Cmd::LoginBound{token:"synthetic".into(),client_id:"owner-app".into()});
        let first=p.state();
        assert_eq!(first.status,Status::Connecting);assert!(first.uid.is_empty()&&first.login.is_empty());
        assert!(!first.has_plus);
        assert!(matches!(rx.try_recv(),Ok(Msg::Session(n,Cmd::LoginBound{token,client_id}))
            if n==first.account_request&&token=="synthetic"&&client_id=="owner-app"));
        p.send(Cmd::Logout);
        let second=p.state();
        assert_eq!(second.account_request,first.account_request.wrapping_add(1));
        assert_eq!(second.status,Status::LoggedOut);
        assert!(matches!(rx.try_recv(),Ok(Msg::Session(n,Cmd::Logout)) if n==second.account_request));
    }
    #[test]
    fn ordinary_seek_stays_clamped_and_nonfinite_duration_rejected() {
        let (p, rx) = player_with_track();
        assert_eq!(p.seek(1000.0),Some(120.0));
        assert!(matches!(rx.try_recv(),Ok(Msg::Seek { seconds:120.0, .. })));
        p.shared.lock().unwrap().duration = f32::INFINITY;
        assert_eq!(p.seek(1.0),None);
    }
}
