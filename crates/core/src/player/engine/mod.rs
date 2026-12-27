//! Движок плеера: главный цикл, команды и сообщения; выход, реакции, очередь и загрузка — в подмодулях.

mod flow;
mod loading;
mod output;
mod progress;
mod checkpoint;
mod reactions;
mod ynison;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rodio::Sink;

use crate::api::{Api, Track};
use crate::api::auth::AccountBinding;
use crate::audio::decode::Decoded;
use crate::audio::eq::EqParams;
use crate::audio::fade::FadeOut;
use crate::audio::output::Output;
use crate::audio::stream::Buf;
use crate::config::log;

use super::queue::QueueState;
use super::wave_session::{fetch_resume, Feedback, WaveTracker};
use super::{Audio, Cmd, Job, Likes, Loudness, Msg, Notify, PrefetchKey, Reaction, Repeat, Shared, Source, Status};

use reactions::ReactionWrite;
use ynison::Ynison;

/// Пауза перед повтором входа после сетевой ошибки: 2, 5, 10, 20, 30 с, дальше раз в минуту.
fn account_retry_delay(attempt: u32) -> Duration {
    const STEPS: [u64; 5] = [2, 5, 10, 20, 30];
    Duration::from_secs(STEPS.get(attempt.saturating_sub(1) as usize).copied().unwrap_or(60))
}

enum End {
    Finished,
    Skip,
    Dislike,
    /// Волну запустили заново: пропуск, но очередь уже свежая.
    Restart,
}

pub(super) struct Engine {
    tx: Sender<Msg>,
    bg: Sender<Job>,
    shared: Arc<Mutex<Shared>>,
    likes: Likes,
    // Запоминаем подтверждённые реакции, чтобы запоздалый список с сервера их не заменил.
    reaction_writes: HashMap<String, ReactionWrite>,
    reaction_seq: u64,
    pub(super) dislikes: Likes,
    notify: Notify,
    eq: Arc<EqParams>,
    #[cfg(target_os = "android")]
    focus_track: Option<u64>,
    audio: Option<(Output, Sink)>,
    fade_out: Arc<FadeOut>,
    fading: Option<Sink>,
    crossfade: Duration,
    fade_in: Duration,
    #[cfg(windows)]
    out_name: Option<String>,
    #[cfg(windows)]
    out_checked: Instant,
    broke_at: Option<Instant>,
    held_pos: Option<f32>,
    stall: (f32, Instant),
    api: Option<Api>,
    uid: String,
    q: QueueState,
    wave: WaveTracker,
    current_buf: Option<Arc<Buf>>,
    resume_at: Option<(String, f32)>,
    /// Места в выпусках, записанные за этот запуск: свежее, чем `streamProgress` в треках.
    progress: HashMap<String, f32>,
    progress_at: Instant,
    checkpoint: Option<(u64, bool, f32, Instant)>,
    ynison: Ynison,
    account_retry: Option<(Instant, u32)>,
    account_binding: Option<AccountBinding>,
    account_request: u64,
    local_stats_epoch: u64,
    gen: u64,
    loaded: bool,
    paused: bool,
    volume: f32,
    loudness: Loudness,
    prefetch: Option<(PrefetchKey, Audio)>,
    prefetching: Option<PrefetchKey>,
    prefetch_request: u64,
    errors_in_row: u32,
    was_playing: bool,
    handled_seek: u64,
}

impl Engine {
    pub(super) fn new(tx: Sender<Msg>, shared: Arc<Mutex<Shared>>, likes: Likes, notify: Notify, eq: Arc<EqParams>) -> Self {
        // Фидбек и лайки — по порядку в отдельном потоке, чтобы не блокировать плеер.
        let (bg, bg_rx) = mpsc::channel::<Job>();
        thread::Builder::new()
            .name("bg".into())
            .spawn(move || {
                for job in bg_rx {
                    job();
                }
            })
            .expect("bg thread");
        Engine {
            tx,
            bg,
            shared,
            likes,
            reaction_writes: HashMap::new(),
            reaction_seq: 0,
            dislikes: Default::default(),
            notify,
            eq,
            #[cfg(target_os = "android")]
            focus_track: None,
            audio: None,
            #[cfg(windows)]
            out_name: None,
            #[cfg(windows)]
            out_checked: Instant::now(),
            broke_at: None,
            held_pos: None,
            stall: (0.0, Instant::now()),
            api: None,
            uid: String::new(),
            q: QueueState::default(),
            wave: WaveTracker::default(),
            current_buf: None,
            resume_at: None,
            progress: HashMap::new(),
            progress_at: Instant::now(),
            checkpoint: None,
            ynison: Ynison::default(),
            account_retry: None,
            account_binding: None,
            account_request: 0,
            local_stats_epoch: 0,
            gen: 0,
            loaded: false,
            paused: true,
            volume: 0.6,
            loudness: Loudness::Square,
            prefetch: None,
            prefetching: None,
            prefetch_request: 0,
            errors_in_row: 0,
            was_playing: false,
            handled_seek: 0,
            fade_out: Arc::default(),
            fading: None,
            crossfade: Duration::ZERO,
            fade_in: Duration::ZERO,
        }
    }

    pub(super) fn run(mut self, rx: Receiver<Msg>) {
        loop {
            match rx.recv_timeout(self.ynison.timeout()) {
                Ok(msg) => {
                    let leave = matches!(msg, Msg::Cmd(Cmd::Leave(_)));
                    self.capture_local_stats();
                    if leave { self.checkpoint(true); crate::local_stats::flush(); }
                    self.handle(msg);
                    if leave {
                        break;
                    }
                    self.sync();
                    (self.notify)();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.tick();
        }
        crate::local_stats::flush();
    }

    pub(super) fn sh(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap()
    }

    pub(super) fn error(&self, e: impl Into<String>) {
        let e = e.into();
        log(format!("error: {e}"));
        self.sh().error = Some((e, Instant::now()));
        (self.notify)();
    }

    pub(super) fn feedback(&mut self, kind: &'static str, track: Option<&Track>, played: Option<f64>) {
        self.wave.send_feedback(&self.q.source, self.api.clone(), &self.bg, Feedback { kind, track, played, defer: true });
    }

    pub(super) fn end_current(&mut self, fb: Option<&'static str>, defer: bool, reason: &'static str) {
        if self.loaded && self.ynison.session.is_some() {
            if let Some(mut p) = self.playback() {
                if reason == "finish" {
                    p.progress_ms = p.duration_ms;
                }
                self.ynison.last_playback = Some(p);
            }
        }
        self.save_progress(reason == "finish");
        let pos = self.pos();
        let sent = self.play_sent();
        self.wave.end_current(&self.q.source, self.api.clone(), &self.uid, &self.bg, pos, fb, defer, reason, sent);
    }

    fn play_sent(&self) -> impl FnOnce() + Send + 'static {
        let tx = self.tx.clone();
        move || {
            let _ = tx.send(Msg::PlaySent);
        }
    }

    pub(super) fn clear_queue(&mut self) {
        self.wave.clear_queue(self.api.clone(), &self.bg);
        self.q.clear_queue();
        self.prefetch = None;
        self.prefetching = None;
    }

    fn reset(&mut self) {
        self.checkpoint(true);
        self.checkpoint = None;
        self.ynison.reset();
        self.paused = true;
        self.resume_at = None;
        self.stop_audio();
        self.release_output();
        self.gen += 1;
        self.wave.reset(self.api.clone(), &self.bg);
        self.q.reset();
        self.prefetch = None;
        self.prefetching = None;
        self.current_buf = None;
        let mut s = self.sh();
        s.track = None;
        s.source = Source::Wave;
        s.loading = false;
    }

    pub(super) fn set_source(&mut self, src: Source) {
        self.q.set_source(src.clone());
        self.sh().source = src;
    }

    fn capture_local_stats(&self) {
        let ready = { let s = self.sh(); s.status == Status::Ready && s.account_request == self.account_request && s.uid == self.uid };
        let active = ready && self.loaded && !self.paused && self.sink().is_some_and(|s| !s.is_paused() && !s.empty());
        crate::local_stats::sample(if ready { &self.uid } else { "" }, self.q.current.as_ref(), self.gen, self.local_stats_epoch, self.pos(), active);
    }

    /// Состояние движка → Shared для UI.
    pub(super) fn sync(&mut self) {
        self.checkpoint(false);
        self.capture_local_stats();
        let playing = self.loaded && !self.paused && self.sink().map(|s| !s.is_paused()).unwrap_or(false);
        let pos = if self.loaded { self.pos() } else { 0.0 };
        let queue_changed = {
            let state = self.sh();
            !state.upcoming.iter().map(|t| &t.id).eq(self.q.queue.iter().take(30).map(|t| &t.id))
        };
        let upcoming = queue_changed.then(|| self.q.upcoming(30));
        let mut s = self.shared.lock().unwrap();
        s.playing = playing;
        s.paused = self.paused;
        if s.seek_request == self.handled_seek || s.track.is_none() {
            s.position = pos;
        }
        s.volume = self.volume;
        s.repeat = self.q.repeat;
        s.shuffle = self.q.shuffle;
        if let Some(upcoming) = upcoming { s.upcoming = upcoming; }
    }

    fn tick(&mut self) {
        self.capture_local_stats();
        #[cfg(windows)]
        self.check_output();
        self.check_broken();
        self.check_stall();
        self.tick_ynison();
        let playing = self.loaded && !self.paused;
        if playing && self.progress_at.elapsed() >= progress::PROGRESS_EVERY {
            self.save_progress(false);
        }
        if playing {
            let (pos, sent) = (self.pos(), self.play_sent());
            self.wave.report_partial(self.api.clone(), &self.uid, &self.bg, pos, sent);
        }
        if let Some(at) = self.wave.retry_at {
            if Instant::now() >= at {
                self.wave.retry_at = None;
                self.fetch_batch();
            }
        }
        if let (Some((at, n)), Some(api), Some(binding)) = (self.account_retry, self.api.clone(), self.account_binding.clone()) {
            if Instant::now() >= at {
                self.account_retry = Some((Instant::now() + Duration::from_secs(3600), n));
                let request = self.account_request;
                {
                    let mut s = self.sh();
                    if s.account_request != request { return; }
                    s.status = Status::Connecting;
                }
                let tx = self.tx.clone();
                thread::spawn(move || {
                    let _ = tx.send(Msg::Account(request,crate::api::auth::account_with_binding(&api,&binding)));
                });
            }
        }
        if self.fading.as_ref().is_some_and(|s| s.empty()) {
            self.fading = None;
        }
        if self.crossfade_due() {
            self.start_crossfade();
            self.sync();
            (self.notify)();
            return;
        }
        if self.loaded && !self.paused && self.sink().map(|s| s.empty()).unwrap_or(false) {
            self.finish_track();
            self.sync();
            (self.notify)();
            return;
        }
        self.sync();
        if self.loaded && !self.prefetch.as_ref().is_some_and(|(key, _)| self.q.queue.front().is_some_and(|t| key.matches(&t.id))) {
            self.prefetch_next();
        }
        let playing = self.sh().playing;
        if playing != self.was_playing {
            self.was_playing = playing;
            (self.notify)();
        }
    }

    pub(super) fn finish_track(&mut self) {
        if let Some(error) = self.current_buf.as_ref().and_then(|buf| buf.error()) {
            self.stop_audio();
            self.on_load_error(error);
            return;
        }
        self.errors_in_row = 0;
        if self.q.repeat == Repeat::One && self.current_buf.is_some() {
            if let Some(l) = &mut self.wave.listen {
                l.repeated = true;
            }
            self.end_current(None, true, "finish");
            if self.replay() {
                self.publish_status();
                if let Some(t) = self.q.current.clone() {
                    self.wave.begin_listen(&self.q.source, &self.uid, &t, self.loaded && !self.paused, false);
                }
                return;
            }
        }
        self.advance(End::Finished);
    }

    fn replay(&mut self) -> bool {
        self.local_stats_epoch = self.local_stats_epoch.wrapping_add(1);
        let Some(buf) = self.current_buf.clone() else { return false };
        let length = buf.clone();
        let Ok(src) = Decoded::open_stream_with_length(buf.reader(), false, move || length.media_length()) else { return false };
        let src = self.source(src, Duration::ZERO);
        let Some(sink) = self.track_sink() else { return false };
        sink.append(src);
        sink.play();
        true
    }

    pub(super) fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Cmd(c) => self.cmd(c),
            Msg::Session(request,c) => {
                if self.sh().account_request != request { return; }
                self.account_request = request;
                self.cmd(c);
            }
            Msg::Remote { request, .. } if request != self.ynison.remote_request || self.ynison.session.is_none() => {}
            Msg::Remote { paused, res, .. } => {
                self.ynison.remote_pending = false;
                if let Ok(Some(r)) = res {
                    self.paused = paused;
                    self.apply_resume(r);
                } else {
                    self.lose_ynison();
                }
            }
            Msg::TransferOut => self.lose_ynison(),
            Msg::Claimed { res, done } => {
                match res {
                    Ok(Some(r)) => {
                        self.paused = false;
                        self.apply_resume(r);
                        self.ynison.remote_load = None;
                    }
                    _ => self.resume(),
                }
                done(Ok(()));
            }
            Msg::Seek { seconds, track_generation, request } => {
                if self.gen == track_generation && self.sh().seek_request == request {
                    // Latest genuine UI/OS commit. Unlike a stale gesture, a
                    // decoder refusal is meaningful: reconcile the optimistic
                    // position and tell the listener instead of silently snapping back.
                    self.ynison.cancel_remote();
                    if self.seek_to(seconds) {
                        self.ynison.seek_due = Some(Instant::now() + Duration::from_millis(200));
                    } else {
                        self.error(super::SEEK_FAILED_MESSAGE);
                    }
                }
                self.handled_seek = request;
            }
            Msg::Account(request, _) if request != self.account_request || request != self.sh().account_request || self.account_binding.is_none() => {},
            Msg::Account(request,res) => match res {
                Ok(acc) => {
                    self.account_retry = None;
                    {
                        let mut s = self.sh();
                        if s.account_request != request { return; }
                        s.status = Status::Ready;
                        s.uid = acc.uid.clone();
                        s.login = acc.login;
                        s.has_plus = acc.has_plus;
                        s.error = None;
                    }
                    self.uid = acc.uid.clone();
                    if self.api.as_ref().is_some_and(|api|api.media_access_configured()) {
                        self.feedback("radioStarted", None, None);
                    }
                    if let Some(api) = self.api.clone() {
                        let tx = self.tx.clone();
                        if api.media_access_configured() {
                            let owner = self.uid.clone();
                            let (resume_api, resume_tx, gen) = (api.clone(), tx.clone(), self.gen);
                            thread::spawn(move || {
                                let result = match checkpoint::restore(&resume_api, &owner) {
                                    Some(saved) => Ok(Some(saved)),
                                    None => fetch_resume(&resume_api),
                                };
                                let _ = resume_tx.send(Msg::Resume(gen, result));
                            });
                        }
                        let uid = acc.uid;
                        thread::spawn(move || {
                            let ids = api.liked_ids(&uid);
                            let _ = tx.send(Msg::Likes(uid.clone(), ids));
                            let ids = api.disliked_ids(&uid);
                            let _ = tx.send(Msg::Dislikes(uid, ids));
                        });
                    }
                }
                Err(e) if e.starts_with("сеть") && self.api.is_some() => {
                    log(format!("account: {e}"));
                    let n = self.account_retry.map_or(0, |(_, n)| n) + 1;
                    self.account_retry = Some((Instant::now() + account_retry_delay(n), n));
                    let mut s = self.sh();
                    if s.account_request == request { s.status = if n == 1 { Status::Failed(e) } else { Status::Connecting }; }
                }
                Err(e) => {
                    // Login diagnostic codes belong only in the local UI. A
                    // fresh user-initiated retry is required, not background polling.
                    if crate::api::auth::account_diagnostic_hint(&e).is_none() {
                        log(format!("account: {e}"));
                    }
                    self.account_retry = None;
                    self.account_binding = None;
                    self.api = None;
                    let mut s = self.sh();
                    if s.account_request == request { s.status = Status::Failed(e); }
                }
            },
            Msg::PlaySent => self.sh().plays_sent += 1,
            Msg::Resume(gen, _) if gen != self.gen => {}
            Msg::Resume(_, res) => match res {
                Ok(Some(r)) if self.paused && self.q.current.is_none() => self.apply_resume(r),
                Ok(_) => self.fetch_batch(),
                Err(e) => {
                    log(format!("продолжение: {e}"));
                    self.fetch_batch();
                }
            },
            Msg::Likes(uid, _) if uid != self.uid => {}
            Msg::Likes(_, res) => match res {
                Ok(ids) => self.merge_reactions(ids, Reaction::Like),
                Err(e) => log(format!("likes: {e}")),
            },
            Msg::Dislikes(uid, _) if uid != self.uid => {}
            Msg::Dislikes(_, res) => match res {
                Ok(ids) => self.merge_reactions(ids, Reaction::Dislike),
                Err(e) => log(format!("dislikes: {e}")),
            },
            Msg::ReactionFinished { uid, id, seq, kind, remove, result } => {
                if uid == self.uid {
                    self.finish_reaction(&id, seq, kind, remove, result);
                }
            }
            Msg::Batch { res, replace, gen } => {
                if gen != self.wave.batch_gen {
                    return;
                }
                self.wave.fetching = false;
                match res {
                    Ok(b) => self.on_batch(b, replace),
                    Err(e) => {
                        self.error(format!("Не удалось получить треки волны: {e}"));
                        self.wave.retry_at = Some(Instant::now() + Duration::from_secs(5));
                    }
                }
            }
            Msg::Audio { gen, res } => {
                if gen == self.gen {
                    match res {
                        Ok(b) => self.play_loaded(b),
                        Err(e) => self.on_load_error(e),
                    }
                }
            }
            Msg::Prefetch { request, key, res } => {
                if request != self.prefetch_request || self.prefetching.as_ref() != Some(&key) {
                    return;
                }
                self.prefetching = None;
                let id = &key.id;
                let waiting = !self.loaded && self.q.current.as_ref().is_some_and(|t| t.id == *id);
                if !key.matches(id) {
                    if waiting {
                        self.start_download();
                    }
                    return;
                }
                match res {
                    Ok(b) if waiting => self.play_loaded(b),
                    Ok(b) => self.prefetch = Some((key, b)),
                    Err(e) => {
                        log(format!("prefetch {id}: {e}"));
                        if waiting {
                            self.start_download();
                        }
                    }
                }
            }
        }
    }

    fn pause(&mut self) {
        self.save_progress(false);
        self.paused = true;
        if let Some(l) = &mut self.wave.listen {
            l.stop();
            l.pause = true;
        }
        self.release_output();
    }

    fn seek_to(&mut self, sec: f32) -> bool {
        self.local_stats_epoch = self.local_stats_epoch.wrapping_add(1);
        if !self.loaded || !sec.is_finite() {
            return false;
        }
        let duration = self.sh().duration;
        let sec = if duration.is_finite() && duration > 0.0 { sec.clamp(0.0, duration) } else { sec.max(0.0) };
        if let Some(l) = &mut self.wave.listen {
            l.seek = true;
        }
        self.fading = None;
        if let Some(s) = self.sink() {
            let before = self.pos();
            // Rodio 0.20 assigns its reported position even when the decoder
            // returns an error. Reconcile from the actual previous position and
            // never present the rejected target as successful playback.
            if let Err(e) = s.try_seek(Duration::from_secs_f32(sec)) {
                log(format!("seek: {e:?}"));
                self.audio = None;
                self.held_pos = Some(before);
                // A successfully cached local buffer can recover immediately.
                // Never force a second blocking seek on a still-growing file.
                let complete = self.current_buf.as_ref().is_some_and(|buf| buf.done() && buf.error().is_none());
                if !complete || !self.restore_at(before) {
                    self.paused = true;
                    if let Some(l) = &mut self.wave.listen { l.stop(); l.pause = true; }
                    self.held_pos = Some(before);
                }
                return false;
            }
        } else if self.held_pos.is_some() {
            self.held_pos = Some(sec);
        } else {
            return false;
        }
        true
    }

    /// One generation and one exact provider client binding for every account
    /// request. The runtime branch never falls back to an unbound app.
    fn begin_account_login(&mut self,token:String,binding:AccountBinding) {
        self.account_retry = None;
        self.account_binding = None;
        self.reset();
        self.uid.clear();
        self.reaction_writes.clear();
        self.dislikes.lock().unwrap().clear();
        self.sh().disliked = false;
        self.likes.lock().unwrap().clear();
        self.likes_changed();
        if binding.client_id().is_none() {
            self.api = None;
            let mut s = self.sh();
            if s.account_request == self.account_request {
                s.status = Status::Failed(binding.configuration_error().into());
                s.uid.clear();
                s.login.clear();
                s.has_plus = false;
            }
            return;
        }
        let api = Api::new(&token);
        self.api = Some(api.clone());
        self.account_binding = Some(binding.clone());
        {
            let mut s = self.sh();
            if s.account_request != self.account_request { return; }
            s.status = Status::Connecting;
            s.uid.clear();
            s.error = None;
        }
        let tx = self.tx.clone();
        let request = self.account_request;
        thread::spawn(move || {
            let _ = tx.send(Msg::Account(request,crate::api::auth::account_with_binding(&api,&binding)));
        });
    }

    pub(super) fn cmd(&mut self, c: Cmd) {
        // A verified account can access its authorized catalogue; playback and
        // remote transport remain blocked without the pre-existing media grant.
        let media_blocked=self.api.as_ref().is_some_and(|api|!api.media_access_configured()||self.uid.is_empty());
        if media_blocked && matches!(&c,Cmd::Resume|Cmd::SetPlaying(true)|Cmd::PlayPause|Cmd::Next|Cmd::Prev|Cmd::Seek(_)
            |Cmd::Wave(_)|Cmd::TuneWave(_)|Cmd::PlayList{..}|Cmd::Jump(_)|Cmd::Enqueue{..}) {
            self.error(crate::api::auth::MEDIA_CONFIG_UNAVAILABLE);return;
        }
        #[cfg(target_os = "android")]
        if matches!(&c, Cmd::SetPlaying(_) | Cmd::PlayPause | Cmd::Resume | Cmd::Logout |
            Cmd::Next | Cmd::Prev | Cmd::Jump(_) | Cmd::PlayList { .. } | Cmd::Wave(_)) {
            if self.focus_track.take().is_some() && matches!(&c, Cmd::SetPlaying(false)) && self.paused {
                self.release_output();
            }
        }
        // Check the intention on the audio thread, not a possibly outdated UI
        // snapshot. An already-applied command must not cancel/publish again.
        if matches!(&c, Cmd::SetPlaying(want) if *want == !self.paused) { return; }
        if matches!(c, Cmd::PlayList { .. } | Cmd::Next | Cmd::Prev | Cmd::Jump(_) | Cmd::Wave(_) | Cmd::TuneWave(_)
            | Cmd::Seek(_) | Cmd::Resume | Cmd::SetPlaying(_) | Cmd::PlayPause | Cmd::Shuffle(_) | Cmd::Enqueue { .. } | Cmd::Repeat(_)) {
            self.ynison.cancel_remote();
        }
        match c {
            Cmd::Login(token) => self.begin_account_login(token,AccountBinding::Unbound),
            Cmd::LoginBound {token,client_id} => self.begin_account_login(token,AccountBinding::RuntimeClient(client_id)),
            Cmd::Logout => {
                self.account_retry = None;
                self.account_binding = None;
                self.reset();
                self.api = None;
                self.uid.clear();
                self.likes.lock().unwrap().clear();
                self.reaction_writes.clear();
                self.dislikes.lock().unwrap().clear();
                self.sh().disliked = false;
                self.likes_changed();
                let mut s = self.sh();
                if s.account_request == self.account_request {
                    s.status = Status::LoggedOut;
                    s.login.clear();
                    s.uid.clear();
                }
            }
            #[cfg(target_os = "android")]
            Cmd::FocusInterrupted => {
                if self.paused || !self.loaded { return; }
                let generation = self.sh().track_generation();
                self.focus_track = Some(generation);
                self.ynison.cancel_remote();
                // Keep the buffered decoder and its cursor through a temporary interruption.
                self.paused = true;
                if let Some(s) = self.sink() { s.pause(); }
                self.fading = None;
                if let Some(l) = &mut self.wave.listen { l.stop(); l.pause = true; }
                self.publish_status();
            }
            #[cfg(target_os = "android")]
            Cmd::FocusReturned => {
                let Some(generation) = self.focus_track.take() else { return };
                if !media_blocked && self.paused && self.loaded && self.sh().track_generation() == generation {
                    self.ynison.cancel_remote();
                    self.stall = (self.pos(), Instant::now());
                    self.resume();
                }
            }
            Cmd::Resume | Cmd::SetPlaying(true) => self.resume(),
            Cmd::SetPlaying(false) => {
                self.pause();
                self.publish_status();
            }
            Cmd::Leave(done) => self.leave(done),
            Cmd::TransferDevice(target, done) => {
                if media_blocked {done(Err(crate::api::auth::MEDIA_CONFIG_UNAVAILABLE.into()));}
                else {self.transfer_device(target, done);}
            },
            Cmd::PlayPause if self.paused => self.resume(),
            Cmd::PlayPause => {
                self.pause();
                self.publish_status();
            }
            Cmd::Next => {
                self.errors_in_row = 0;
                if self.q.current.is_some() {
                    self.advance(End::Skip);
                }
            }
            Cmd::Prev => self.prev(),
            Cmd::Seek(sec) => {
                if self.seek_to(sec) {
                    self.ynison.seek_due = Some(Instant::now() + Duration::from_millis(200));
                }
            }
            #[cfg(any(target_os = "android", test))]
            Cmd::SystemVolume(level, max) => {
                if max <= 0 {
                    return;
                }
                let v = level.clamp(0, max) as f32 / max as f32;
                if self.ynison.system_volume != Some(v) {
                    self.ynison.system_volume = Some(v);
                    self.ynison.volume_due = Some(Instant::now() + Duration::from_millis(250));
                }
            }
            Cmd::Volume(v) => {
                let v = v.clamp(0.0, 1.0);
                if v.is_finite() && v != self.volume {
                    self.volume = v;
                    self.apply_volume();
                    self.ynison.volume_due = Some(Instant::now() + Duration::from_millis(250));
                }
            }
            Cmd::Loudness(l) => {
                self.loudness = l;
                self.apply_volume();
            }
            Cmd::LikeTrack(t, saved) => self.toggle_like(t, saved),
            Cmd::Dislike(done) => {
                let Some(track) = self.q.current.clone() else { return };
                let remove = self.dislikes.lock().unwrap().contains(&track.id);
                self.write_reaction(&track, Reaction::Dislike, remove, done);
                if !remove {
                    self.advance(End::Dislike);
                }
            }
            Cmd::DislikeTrack(track, done) => {
                let remove = self.dislikes.lock().unwrap().contains(&track.id);
                self.write_reaction(&track, Reaction::Dislike, remove, done);
            }
            Cmd::Wave(src) => self.start_wave(src, true),
            Cmd::TuneWave(settings) => {
                self.start_wave(Source::Wave, false);
                self.wave.session.clear();
                self.wave.clone_pending = false;
                self.wave.restore_last = None;
                self.wave.wave_restored = true;
                self.wave.tune = Some(settings);
                self.fetch_batch_with(true);
            }
            Cmd::PlayList { source, tracks, start, after } => {
                if tracks.is_empty() {
                    return;
                }
                if !crate::api::allow_explicit() && tracks.iter().all(|t| t.explicit) {
                    self.error("Здесь только треки 18+. Их можно включить в меню профиля");
                    return;
                }
                self.end_current(Some("skip"), true, "other_track");
                self.clear_queue();
                self.q.push_current_to_history();
                self.q.prepare_play_list(tracks, start, after);
                self.set_source(source);
                self.advance(End::Skip);
            }
            Cmd::Jump(i) => {
                if i >= self.q.queue.len() {
                    return;
                }
                self.end_current(Some("skip"), true, "other_track");
                if self.q.jump(i) {
                    self.stop_audio();
                    self.play_from_queue();
                    self.refresh_wave();
                    self.wave.flush_feedback(self.api.clone(), &self.bg);
                }
            }
            Cmd::Repeat(r) => {
                if r != self.q.repeat {
                    self.q.repeat = r;
                    self.publish_queue();
                }
            }
            Cmd::Enqueue { tracks, next } => {
                if tracks.is_empty() {
                    return;
                }
                self.q.enqueue(tracks, next);
                self.publish_queue();
                if next {
                    self.prefetch = None;
                    if self.loaded {
                        self.prefetch_next();
                    }
                }
            }
            Cmd::AllowExplicit(allow) => self.set_allow_explicit(allow),
            Cmd::Crossfade(over) => self.crossfade = over,
            Cmd::Shuffle(on) => {
                if self.q.set_shuffle(on) {
                    self.publish_queue();
                    self.prefetch = None;
                    if self.loaded {
                        self.prefetch_next();
                    }
                }
            }
        }
    }
}
