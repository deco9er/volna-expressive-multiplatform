use super::*;
use super::loading::load_track;
use crate::player::queue::ListPlay;
use crate::player::wave_session::Resume;
use crate::player::{After, Player};
use std::collections::VecDeque;
use std::io::Cursor;

#[test]
fn failed_download_does_not_finish_or_repeat_the_track() {
    for repeat in [Repeat::Off, Repeat::One] {
        let mut engine = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
        engine.q.repeat = repeat;
        engine.q.current = crate::api::parse_track(&serde_json::json!({"id": 7, "title": "track"}));
        engine.current_buf = Some(Buf::failed_for_test());
        engine.loaded = true;
        engine.finish_track();
        assert_eq!(engine.errors_in_row, 1);
        assert!(engine.q.history.is_empty());
        assert!(engine.sh().error.as_ref().unwrap().0.contains("загрузка прервалась"));
    }
}

#[test]
fn excellent_quality_opens_flac_and_falls_back_to_playable_mp3() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    for (codec, valid_audio, expected) in [("flac-mp4", true, "FLAC"), ("mp3", true, "MP3"), ("flac-mp4", false, "MP3")] {
        let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let base = format!("http://{}", server.local_addr().unwrap());
        let api = Api::local_server(base.clone());
        let worker = thread::spawn(move || {
            let mut requests = Vec::new();
            loop {
                let (mut client, _) = server.accept().unwrap();
                let mut reader = BufReader::new(&client);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let path = line.split_whitespace().nth(1).unwrap().to_owned();
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let body = if path.starts_with("/get-file-info?") {
                    let (format, file) = if path.contains("quality=lossless") { (codec, "first") } else { ("mp3", "lossy") };
                    serde_json::json!({"result": {"downloadInfo": {"codec": format, "url": format!("{base}/{file}")}}})
                        .to_string()
                        .into_bytes()
                } else if path.starts_with("/tracks/7/download-info") {
                    br#"{"result":[]}"#.to_vec()
                } else if path == "/first" && valid_audio {
                    include_bytes!("../../../tests/fixtures/flac24.m4a").to_vec()
                } else {
                    assert!(matches!(path.as_str(), "/first" | "/lossy"));
                    include_bytes!("../../../tests/fixtures/silence.mp3").to_vec()
                };
                write!(client, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                client.write_all(&body).unwrap();
                let done = path == "/lossy" || (path == "/first" && expected == "FLAC");
                requests.push(path);
                if done {
                    return requests;
                }
            }
        });
        let track = crate::api::parse_track(&serde_json::json!({"id": 7, "title": "track"})).unwrap();
        let (_, mut decoder, label) = load_track(&api, &track, 0).unwrap();
        assert_eq!(label, expected);
        assert!(decoder.next().is_some());
        let requests = worker.join().unwrap();
        assert!(requests[0].contains("quality=lossless"));
        assert_eq!(requests.iter().any(|p| p.contains("download-info")), expected == "MP3");
    }
}

#[test]
fn superseded_prefetch_starts_a_new_worker() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let (tx, rx) = mpsc::channel();
    let mut engine = Engine::new(tx, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    engine.api = Some(Api::local_server(format!("http://{}", server.local_addr().unwrap())));
    let track = crate::api::parse_track(&serde_json::json!({"id": 7, "title": "track"})).unwrap();
    let key = PrefetchKey::current(&track.id);
    engine.prefetching = Some(PrefetchKey { id: key.id.clone(), quality: key.quality.wrapping_add(1) });
    engine.q.queue.push_back(track);
    engine.sh().duration = 10.0;
    engine.prefetch_next();
    assert!(engine.prefetching.as_ref() == Some(&key));
    let worker = thread::spawn(move || {
        let (mut client, _) = server.accept().unwrap();
        let mut reader = BufReader::new(&client);
        let mut path = String::new();
        reader.read_line(&mut path).unwrap();
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap() == 0 || header == "\r\n" {
                break;
            }
        }
        write!(client, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}").unwrap();
        path
    });
    let msg = rx.recv_timeout(Duration::from_secs(10)).expect("нет результата новой предзагрузки");
    assert!(matches!(msg, Msg::Prefetch { key: ref got, .. } if *got == key));
    let path = worker.join().unwrap();
    if key.quality == 0 {
        assert!(path.contains("quality=lossless"));
    } else {
        assert!(path.contains("/tracks/7/download-info"));
    }
}

#[test]
fn changing_quality_discards_ready_and_inflight_prefetch() {
    let mut engine = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let track = crate::api::parse_track(&serde_json::json!({"id": 7, "title": "track"})).unwrap();
    let buf = Buf::from_bytes(include_bytes!("../../../tests/fixtures/silence.mp3"));
    let audio = || (buf.clone(), Decoded::open(buf.reader()).unwrap(), "MP3".into());
    let mut key = PrefetchKey::current(&track.id);
    key.quality = key.quality.wrapping_add(1);
    engine.q.queue.push_back(track.clone());
    engine.q.current = Some(track);
    engine.prefetch = Some((key.clone(), audio()));
    engine.loaded = true;
    engine.paused = false;
    engine.crossfade = Duration::from_secs(1);
    engine.sh().duration = 10.0;
    engine.held_pos = Some(9.5);
    assert!(!engine.crossfade_due(), "кроссфейд принял трек в прежнем качестве");
    engine.start_current();
    assert!(engine.prefetch.is_none() && engine.current_buf.is_none() && engine.sh().error.is_none(), "устаревший трек передан в плеер");
    engine.prefetching = Some(key.clone());
    engine.handle(Msg::Prefetch { request: engine.prefetch_request.wrapping_sub(1), key: key.clone(), res: Ok(audio()) });
    assert!(engine.prefetching.is_some() && engine.prefetch.is_none());
    engine.handle(Msg::Prefetch { request: engine.prefetch_request, key, res: Ok(audio()) });
    assert!(engine.prefetching.is_none() && engine.prefetch.is_none() && engine.current_buf.is_none());
}

#[test]
fn login_retries_after_network_error() {
    let mut e = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    e.api = Some(Api::new(""));
    e.account_binding=Some(AccountBinding::RuntimeClient("synthetic-owner".into()));
    e.handle(Msg::Account(0,Err("сеть: operation timed out".into())));
    assert!(matches!(e.sh().status, Status::Failed(_)));
    assert!(e.api.is_some());
    let (at, n) = e.account_retry.expect("повтор назначен");
    assert_eq!(n, 1);
    assert!(at > Instant::now() + Duration::from_millis(1500));
    e.handle(Msg::Account(0,Err("сеть: connection refused".into())));
    assert_eq!(e.sh().status, Status::Connecting);
    assert_eq!(e.account_retry.map(|(_, n)| n), Some(2));
    e.handle(Msg::Account(0,Err("нет доступа (HTTP 401) — токен не подошёл или истёк.".into())));
    assert!(e.account_retry.is_none() && e.api.is_none() && e.account_binding.is_none());
    assert_eq!(account_retry_delay(1), Duration::from_secs(2));
    assert_eq!(account_retry_delay(5), Duration::from_secs(30));
    assert_eq!(account_retry_delay(9), Duration::from_secs(60));
}

#[test]
fn wave_skip_keeps_tracks_returned_by_back() {
    let mut e = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let t = |id: u32| {
        let mut t = crate::api::parse_track(&serde_json::json!({"id": id, "title": "t"})).unwrap();
        t.batch_id = "b".into();
        t
    };
    e.wave.session = "s".into();
    e.q.queue = VecDeque::from([t(2), t(3), t(9)]);
    e.q.returned = 2;
    e.play_from_queue();
    e.refresh_wave();
    assert_eq!(e.q.queue.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["3"]);
}

#[test]
fn enqueued_list_keeps_its_order() {
    let mut e = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let t = |id: u32| crate::api::parse_track(&serde_json::json!({"id": id, "title": "t"})).unwrap();
    let ids = |e: &Engine| e.q.queue.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
    e.q.queue.push_back(t(1));
    e.cmd(Cmd::Enqueue { tracks: vec![t(2), t(3)], next: true });
    assert_eq!(ids(&e), ["2", "3", "1"]);
    e.cmd(Cmd::Enqueue { tracks: vec![t(4), t(5)], next: false });
    assert_eq!(ids(&e), ["2", "3", "1", "4", "5"]);
}

#[test]
fn closing_while_restored_track_loads_keeps_ynison_position() {
    let mut engine = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let track = crate::api::parse_track(&serde_json::json!({"id": 7, "title": "Track", "durationMs": 120000})).unwrap();
    engine.apply_resume(Resume {
        source: Source::Wave, tracks: vec![track], index: 0, position: 37.5, repeat: Repeat::Off, order: None,
    });
    assert!(!engine.loaded);
    let now = engine.ynison_now().unwrap();
    assert_eq!(now.playback.progress_ms, 37_500);
}

#[test]
fn latest_seek_failure_restores_actual_position_but_stale_request_is_quiet() {
    let (tx, rx) = mpsc::channel();
    let mut e = Engine::new(tx.clone(), Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let player = Player { tx, shared: e.shared.clone(), likes: e.likes.clone(), dislikes: e.dislikes.clone(), eq: e.eq.clone() };
    e.sh().track = crate::api::parse_track(&serde_json::json!({"id": 1, "title": "synthetic seek"}));
    e.sh().duration = 100.0;
    // No loaded decoder/output: synthetic refusal, no audio or account.
    assert_eq!(player.seek_for_generation(0, 40.0), Some(40.0));
    e.handle(rx.recv().unwrap()); e.sync();
    assert_eq!(player.state().position, 0.0);
    assert!(player.state().error.is_some_and(|(m, _)| m == "Не удалось перемотать трек"));
    e.sh().error = None;
    assert_eq!(player.seek_for_generation(0, 65.0), Some(65.0));
    e.gen += 1;
    e.handle(rx.recv().unwrap()); e.sync();
    assert_eq!(player.state().position, 0.0);
    assert!(player.state().error.is_none());
}

#[test]
fn seek_keeps_latest_position_until_audio_acknowledges_it() {
    let (tx, rx) = mpsc::channel();
    let mut e = Engine::new(tx.clone(), Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let player = Player { tx, shared: e.shared.clone(), likes: e.likes.clone(), dislikes: e.dislikes.clone(), eq: e.eq.clone() };
    e.loaded = true;
    e.held_pos = Some(10.0);
    e.sh().track = crate::api::parse_track(&serde_json::json!({"id": 1, "title": "seek"}));
    e.sh().duration = 100.0;

    for seconds in [80.0, 20.0] {
        assert_eq!(player.seek(seconds), Some(seconds));
        e.sync();
        assert_eq!(player.state().position, seconds);
    }
    e.handle(rx.recv().unwrap());
    e.sync();
    assert_eq!(e.held_pos, Some(10.0));
    assert_eq!(player.state().position, 20.0);
    e.handle(rx.recv().unwrap());
    e.sync();
    assert_eq!(e.held_pos, Some(20.0));
    e.held_pos = Some(21.0);
    e.sync();
    assert_eq!(player.state().position, 21.0);

    player.seek(90.0);
    e.gen += 1;
    e.held_pos = Some(0.0);
    e.handle(rx.recv().unwrap());
    e.sync();
    assert_eq!(player.state().position, 0.0);
}

#[test]
fn dislike_survives_an_earlier_like_reply() {
    let mut e = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let (bg, _jobs) = mpsc::channel();
    e.bg = bg;
    e.api = Some(Api::new(""));
    e.uid = "account".into();
    let track = crate::api::parse_track(&serde_json::json!({"id": 7, "title": "Track"})).unwrap();
    e.q.current = Some(track.clone());
    e.toggle_like(track, None);
    e.cmd(Cmd::Dislike(None));
    e.handle(Msg::ReactionFinished { uid: "account".into(), id: "7".into(), seq: 1, kind: Reaction::Like, remove: false, result: Ok(()) });
    assert!(!e.likes.lock().unwrap().contains("7"));
    assert!(e.dislikes.lock().unwrap().contains("7"));
    e.handle(Msg::Likes("account".into(), Ok(vec!["7".into()])));
    assert!(!e.likes.lock().unwrap().contains("7"));
    e.handle(Msg::ReactionFinished {
        uid: "account".into(),
        id: "7".into(),
        seq: 2,
        kind: Reaction::Dislike,
        remove: false,
        result: Err("offline".into()),
    });
    assert!(e.likes.lock().unwrap().contains("7"));
    assert!(!e.dislikes.lock().unwrap().contains("7"));
}

#[test]
fn queued_likes_keep_the_last_saved_state_on_error() {
    let mut e = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let (bg, _jobs) = mpsc::channel();
    e.bg = bg;
    e.api = Some(Api::new(""));
    e.uid = "account".into();
    let track = crate::api::parse_track(&serde_json::json!({"id": 7, "title": "Track"})).unwrap();
    let reply = |seq, remove, result| Msg::ReactionFinished { uid: "account".into(), id: "7".into(), seq, kind: Reaction::Like, remove, result };
    e.toggle_like(track.clone(), None);
    e.toggle_like(track.clone(), None);
    e.handle(reply(1, false, Ok(())));
    assert!(!e.likes.lock().unwrap().contains("7"));
    e.handle(reply(2, true, Err("offline".into())));
    assert!(e.likes.lock().unwrap().contains("7"));
    e.toggle_like(track, None);
    e.handle(reply(3, true, Ok(())));
    e.handle(Msg::Likes("account".into(), Ok(vec!["7".into(), "9".into()])));
    let likes = e.likes.lock().unwrap();
    assert!(!likes.contains("7"));
    assert!(likes.contains("9"));
}

#[test]
fn explicit_filter_survives_repeat_and_previous() {
    let mut engine = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let blocked = crate::api::parse_track(&serde_json::json!({"id":1,"title":"E","explicit":true})).unwrap();
    let allowed = crate::api::parse_track(&serde_json::json!({"id":2,"title":"A"})).unwrap();
    let previous = crate::api::ALLOW_EXPLICIT.swap(false, std::sync::atomic::Ordering::Relaxed);
    engine.q.list = Some(ListPlay { deferred: VecDeque::new(), all: vec![blocked.clone(), allowed.clone()], after: After::Loop });
    engine.q.repeat = Repeat::All;
    engine.play_from_queue();
    let repeated = engine.q.current.take().map(|t| t.id);
    engine.q.history = vec![allowed, blocked];
    engine.prev();
    let previous_track = engine.q.current.take().unwrap().id;
    let explicit = engine.q.list.as_ref().unwrap().all[0].clone();
    engine.q.list.as_mut().unwrap().all = vec![explicit.clone()];
    engine.q.list.as_mut().unwrap().after = After::Wave(Source::Wave);
    engine.q.repeat = Repeat::Off;
    engine.q.queue = VecDeque::from([explicit]);
    engine.play_from_queue();
    engine.set_allow_explicit(true);
    engine.cmd(Cmd::PlayPause);
    let resumed = engine.q.current.take().map(|t| t.id);
    crate::api::ALLOW_EXPLICIT.store(false, std::sync::atomic::Ordering::Relaxed);
    let kept = engine.q.list.as_ref().unwrap().all[0].clone();
    let mut other = kept.clone();
    other.id = "3".into();
    engine.q.current = Some(kept.clone());
    engine.cmd(Cmd::PlayList { source: Source::Wave, tracks: vec![other, kept], start: 1, after: After::Loop });
    let still = engine.q.current.as_ref().map(|t| t.id.clone());
    let told = engine.sh().error.is_some();
    // Keep global explicit-setting mutations in this single test. A saved
    // blocked song must not turn a playlist into unrelated radio on startup.
    let mut res = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let blocked = engine.q.current.clone().unwrap();
    let allowed = crate::api::parse_track(&serde_json::json!({"id":4,"title":"Clean","durationMs":120000})).unwrap();
    let source = Source::List { kind: crate::player::ListKind::Playlist, id: "77:9".into(), title: "Test".into() };
    res.apply_resume(Resume {
        source: source.clone(), tracks: vec![allowed, blocked.clone()], index: 1, position: 7.5,
        repeat: Repeat::Off, order: Some(vec![1,0]),
    });
    let selected = res.q.current.as_ref().map(|t| t.id.clone());
    let correct_source = res.q.source == source;
    let clean_position = res.playback().map(|p| (p.progress_ms,p.paused));
    res.apply_resume(Resume {
        source: source.clone(), tracks: vec![blocked], index: 0, position: 7.5, repeat: Repeat::Off, order: None,
    });
    let stayed_idle = res.q.current.is_none() && res.q.source == source && res.paused;
    crate::api::ALLOW_EXPLICIT.store(previous, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(selected.as_deref(), Some("4"));
    assert!(correct_source && stayed_idle);
    assert_eq!(clean_position, Some((0,true)));
    assert_eq!(still.as_deref(), Some("1"));
    assert!(told);
    assert_eq!(resumed.as_deref(), Some("1"));
    assert_eq!(repeated.as_deref(), Some("2"));
    assert_eq!(previous_track, "2");
}

#[test]
fn pause_releases_the_playback_stream() {
    let mut engine = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let Some(before) = crate::audio::output::our_playback_streams() else { return };
    if !engine.ensure_audio() {
        return;
    }
    engine.loaded = true;
    engine.paused = false;
    std::thread::sleep(std::time::Duration::from_millis(400));
    let during = crate::audio::output::our_playback_streams().expect("pw-dump");
    engine.cmd(Cmd::PlayPause);
    std::thread::sleep(std::time::Duration::from_millis(400));
    let after = crate::audio::output::our_playback_streams().expect("pw-dump");
    assert!(during > before, "выход не открылся: было {before}, стало {during}");
    assert!(engine.audio.is_none(), "пауза оставила звуковую карту открытой");
    assert!(engine.held_pos.is_some(), "пауза не запомнила позицию");
    assert_eq!(after, before, "после паузы поток PipeWire остался: {after}");
}

#[test]
fn wave_drops_list_repeat_and_keeps_track_repeat() {
    let mut engine = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    engine.q.repeat = Repeat::All;
    engine.cmd(Cmd::Wave(Source::Wave));
    let after_list = engine.q.repeat;
    engine.cmd(Cmd::Repeat(Repeat::One));
    engine.cmd(Cmd::Wave(Source::Seed { station: "activity:road-trip".into(), header: String::new(), title: String::new() }));
    assert_eq!(after_list, Repeat::Off);
    assert_eq!(engine.q.repeat, Repeat::One);
}

/// Сетевой тест: ссылка на поток → скачивание → декодирование (без токена — 30-сек превью).
#[test]
#[ignore]
fn stream_and_decode() {
    let api = Api::new("");
    let link = api.stream_url("57703", 0).expect("stream url");
    let bytes = api.fetch_bytes(&link.url).expect("download");
    assert!(bytes.len() > 50_000);
    let dec = Decoded::open(Cursor::new(bytes)).expect("decode");
    let samples = dec.take(44100).count();
    assert!(samples > 1000);
}

#[test]
fn explicit_system_play_pause_is_idempotent_even_without_loaded_audio() {
    // No API, queue, audio stream or fixture file: test intention while waiting.
    let mut engine = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    assert!(engine.paused);
    engine.cmd(Cmd::SetPlaying(true));
    assert!(!engine.paused);
    engine.cmd(Cmd::SetPlaying(true));
    assert!(!engine.paused, "duplicate Play toggled to pause");
    engine.cmd(Cmd::SetPlaying(false));
    assert!(engine.paused, "Pause must also work before audio loads");
    engine.cmd(Cmd::SetPlaying(false));
    assert!(engine.paused, "duplicate Pause resumed player");
}

#[test]
fn superseded_account_reply_is_ignored_before_and_after_logout() {
    let mut e = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    e.account_request = 1;
    { let mut s=e.sh(); s.account_request=2; s.status=Status::LoggedOut; s.uid.clear(); }
    let old_account = || crate::api::Account { uid:"synthetic-old".into(),login:"Old".into(),has_plus:false };
    e.handle(Msg::Account(1,Ok(old_account())));
    e.handle(Msg::Account(1,Err("сеть: synthetic stale response".into())));
    assert_eq!(e.sh().status,Status::LoggedOut);
    assert!(e.account_retry.is_none());
    e.handle(Msg::Session(2,Cmd::Logout));
    e.handle(Msg::Account(1,Ok(old_account())));
    assert_eq!(e.sh().status,Status::LoggedOut);
    assert!(e.uid.is_empty());
    assert!(e.sh().uid.is_empty());
    // A genuinely new, synthetic account is accepted. No Api is installed:
    // no live request can be issued by this unit test.
    { let mut s=e.sh(); s.account_request=3; s.status=Status::Connecting; }
    e.account_request=3;
    e.account_binding=Some(AccountBinding::RuntimeClient("synthetic-current-app".into()));
    e.handle(Msg::Account(3,Ok(crate::api::Account {uid:"synthetic-new".into(),login:"New".into(),has_plus:false})));
    assert_eq!(e.sh().status,Status::Ready);
    assert_eq!(e.sh().uid,"synthetic-new");
    e.handle(Msg::Account(1,Ok(old_account())));
    assert_eq!(e.sh().uid,"synthetic-new");
}

#[test]
fn all_seek_paths_invalidate_local_progress_sample() {
    let mut e = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    let epoch=e.local_stats_epoch;
    e.cmd(Cmd::Seek(0.1)); // legacy direct seek, no actual sink or network
    assert_eq!(e.local_stats_epoch,epoch.wrapping_add(1));
    assert!(!e.restore_at(0.1));
    assert_eq!(e.local_stats_epoch,epoch.wrapping_add(2));
    assert!(!e.replay());
    assert_eq!(e.local_stats_epoch,epoch.wrapping_add(3));
}

#[test]
fn public_build_without_integration_rejects_login_before_creating_api() {
    if crate::api::auth::integration_configured() { return; }
    let mut e = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    e.cmd(Cmd::Login("synthetic-test-not-a-token".into()));
    assert!(e.api.is_none());
    assert!(e.uid.is_empty());
    assert!(matches!(&e.sh().status, Status::Failed(msg) if msg == crate::api::auth::SERVICE_CONFIG_UNAVAILABLE));
}

#[test]
fn bound_login_invalid_client_and_empty_token_fail_without_provider_requests() {
    let (tx,rx)=mpsc::channel();
    let mut e=Engine::new(tx,Default::default(),Default::default(),Arc::new(||{}),Default::default());
    e.cmd(Cmd::LoginBound{token:"synthetic".into(),client_id:"bad id".into()});
    assert!(e.api.is_none()&&e.account_binding.is_none());
    assert!(matches!(&e.sh().status,Status::Failed(_)));
    assert!(rx.try_recv().is_err());
    // Valid runtime app ID, deliberately EMPTY credential: the worker rejects
    // this before any request to ID or Music and cannot unlock.
    e.cmd(Cmd::LoginBound{token:String::new(),client_id:"owner-app".into()});
    assert!(matches!(&e.account_binding,Some(AccountBinding::RuntimeClient(id)) if id=="owner-app"));
    assert_eq!(e.sh().status,Status::Connecting);
    let response=rx.recv_timeout(Duration::from_secs(5)).expect("local validation reply");
    assert!(matches!(&response,Msg::Account(_,Err(e)) if e=="ACCOUNT-CHECK/ID/TOKEN/0"));
    e.handle(response);
    assert!(e.api.is_none()&&e.account_binding.is_none());
    assert!(matches!(&e.sh().status,Status::Failed(e) if e=="ACCOUNT-CHECK/ID/TOKEN/0"));
    assert!(e.sh().uid.is_empty());
    // A reply without a live binding must not open the app even if the
    // generation happened to match after a terminal result.
    e.handle(Msg::Account(e.account_request,Ok(crate::api::Account{
        uid:"synthetic-unbound".into(),login:String::new(),has_plus:false})));
    assert!(matches!(&e.sh().status,Status::Failed(_)));assert!(e.sh().uid.is_empty());
}

#[test]
fn local_checkpoint_restores_last_track_and_seek_without_autoplay() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    let uid = format!("99887654{}", std::process::id());
    let file = crate::config::dir().join(format!("playback-{uid}.json"));
    let mut e = Engine::new(mpsc::channel().0, Default::default(), Default::default(), Arc::new(|| {}), Default::default());
    e.uid = uid.clone();
    e.loaded = true;
    e.paused = true;
    e.held_pos = Some(42.25);
    e.q.current = crate::api::parse_track(&serde_json::json!({"id":7,"title":"Test","durationMs":90000}));
    e.checkpoint(true);
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let api = Api::local_server(format!("http://{}",server.local_addr().unwrap()));
    assert!(checkpoint::restore(&api,"../invalid").is_none());
    let worker = thread::spawn(move || {
        let (mut client,_) = server.accept().unwrap();
        let mut reader = BufReader::new(&client);
        let mut size = 0;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap()==0 || line=="\r\n" {break;}
            if let Some(len)=line.to_lowercase().strip_prefix("content-length:") {size=len.trim().parse::<usize>().unwrap();}
        }
        let mut data = vec![0;size];
        reader.read_exact(&mut data).unwrap();
        let json = r#"{"result":[{"id":7,"title":"Test","durationMs":90000}]}"#;
        write!(client,"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",json.len(),json).unwrap();
    });
    let r = checkpoint::restore(&api,&uid).unwrap();
    worker.join().unwrap();
    assert_eq!(r.tracks[0].id,"7");
    assert_eq!(r.position,42.25);
    e.loaded=false;
    e.q.current=None;
    e.apply_resume(r);
    assert!(e.paused);
    assert_eq!(e.resume_at,Some(("7".into(),42.25)));
    std::fs::write(&file,b"{").unwrap();
    assert!(checkpoint::restore(&api,&uid).is_none());
    std::fs::remove_file(file).unwrap();
}
