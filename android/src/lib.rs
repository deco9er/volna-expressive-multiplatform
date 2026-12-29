#![cfg_attr(windows, windows_subsystem = "windows")]
//! Яндекс Музыка RS для Android: окно, системные вызовы и фон «Моей волны» поверх `yamusic-core`.
#[cfg(target_os = "android")]
mod storage;
#[cfg(not(target_os = "android"))]
#[path = "../../windows/storage.rs"]
mod storage;

mod blob;
mod covers;
#[path = "../../shared_ui/art_meter.rs"]
mod art_meter;
#[path = "../../shared_ui/particle_orb.rs"]
mod particle_orb;
mod download;
mod home;
#[cfg(target_os = "android")]
mod media;
mod mood;
mod now;
mod local_identity;
mod pages;
mod profile;
mod screen_policy;
mod spotify;
#[cfg(target_os = "android")]
mod sys;
#[cfg(windows)]
#[path = "../../windows/tray.rs"]
mod tray;
#[cfg(windows)]
#[path = "../../windows/sys.rs"]
mod sys;
#[cfg(target_os = "linux")]
#[path = "../../linux/sys.rs"]
mod sys;
mod wave_gl;

use covers::Images;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use yamusic_core::api::{self, auth, Api, Track};
use yamusic_core::config::{self, log, Config, Secrets};
use yamusic_core::player::{After, Cmd, ListKind, Player, Repeat, Source, Status};

slint::include_modules!();

static UI: std::sync::OnceLock<slint::Weak<App>> = std::sync::OnceLock::new();
// Новая попытка входа или выход отменяют результаты прежнего фонового опроса.
static AUTH_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
thread_local! { static LAST_SEEK_ERROR: RefCell<Option<Instant>> = const { RefCell::new(None) }; }
static PREVIOUS_REQUEST: AtomicBool = AtomicBool::new(false);
static PLUS_WARNED: AtomicBool = AtomicBool::new(false);

/// Предупредить один раз за сессию, если нет подписки Яндекс Плюс.
pub(crate) fn warn_no_plus(s: &yamusic_core::player::Shared) {
    if s.status == Status::Ready && !s.has_plus && !PLUS_WARNED.swap(true, Ordering::Relaxed) {
        toast("Нет активной подписки Яндекс Плюс — сервер отдаёт рекламу вместо треков");
    }
}

/// Короткое сообщение над мини-плеером, с любого потока.
pub fn toast(text: impl Into<String>) {
    let text = text.into();
    let Some(weak) = UI.get().cloned() else { return };
    let _ = slint::invoke_from_event_loop(move || {
        let Some(ui) = weak.upgrade() else { return };
        ui.global::<Now>().set_toast(text.as_str().into());
        let weak = ui.as_weak();
        slint::Timer::single_shot(Duration::from_secs(3), move || {
            if let Some(ui) = weak.upgrade() {
                if ui.global::<Now>().get_toast() == text.as_str() {
                    ui.global::<Now>().set_toast("".into());
                }
            }
        });
    });
}

thread_local! {
    static IMAGES: Images = Images::new();
    static SCREEN: RefCell<screen_policy::ScreenPolicy> = RefCell::new(screen_policy::ScreenPolicy::default());
}

/// Таймер сна: пауза в назначенное время или когда доиграет трек `after_track`.
#[derive(Default)]
struct SleepTimer {
    at: Option<Instant>,
    after_track: Option<String>,
}

#[cfg(not(target_os = "android"))]
fn main() -> Result<(), slint::PlatformError> {
    sys::init();
    update_awake_foreground(true);
    run()
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: slint::android::AndroidApp) {
    // Slint ставит платформу раз на процесс: второе окно в живом процессе останется чёрным.
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        std::process::exit(0);
    }
    sys::init(&app);
    config::init(config::resolve_app_dir(&sys::config_base()), sys::cache_base().join("yamusic-rs"), Secrets::noop());
    // cpal на Android сам берёт 44,1 кГц. Пока выход не на частоте микшера, sinc не запускается,
    // а систему слышно: она пересчитывает поток быстрым ресемплером.
    let rate = match sys::output_sample_rate() {
        Some(rate) => rate,
        None => {
            log("частота устройства не прочиталась, берём 48 кГц");
            48_000
        }
    };
    yamusic_core::audio::output::set_device_rate(rate);
    if let Err(e) = slint::android::init_with_event_listener(app, on_lifecycle) {
        log(format!("slint: {e}"));
        return;
    }
    if let Err(e) = run() {
        log(format!("окно: {e}"));
    }
    update_awake_foreground(false);

}

#[cfg(target_os = "android")]
fn bind_deco_press(ui:&App) {
    let weak=ui.as_weak();
    i_slint_backend_android_activity::set_press_observer(move|_x,_y| {
        let Some(ui)=weak.upgrade() else{return};
        if !ui.get_logged_in() || !ui.get_foreground_active() || !ui.get_particle_background() || !ui.global::<Prof>().get_wave_motion(){return;}
        ui.set_deco_tap_revision(ui.get_deco_tap_revision().wrapping_add(1));
    });
}

/// Keep the display on only when a loaded audio sink is playing in a resumed Activity.
fn update_awake_foreground(active: bool) {
    profile::update_foreground(active);
    SCREEN.with(|screen| {
        let mut policy = screen.borrow_mut();
        policy.foreground = active;
        policy.update(sys::set_keep_screen_on);
    });
    if let Some(ui) = UI.get().and_then(|weak| weak.upgrade()) {
        ui.set_foreground_active(active);
        if active { refresh_monet_colors(&ui); }
    }
}

/// Refresh Android 12+ dynamic color roles on startup and activity resume.
/// Older versions and failed resource lookups use the Slint MD3 fallbacks.
fn refresh_monet_colors(ui: &App) {
    #[cfg(target_os = "android")]
    if let Some(colors) = sys::monet_palette(false) {
        ui.set_monet_dark_colors(ModelRc::from(Rc::new(VecModel::from(colors.to_vec()))));
    }
    #[cfg(target_os = "android")]
    if let Some(colors) = sys::monet_palette(true) {
        ui.set_monet_light_colors(ModelRc::from(Rc::new(VecModel::from(colors.to_vec()))));
    }
}

fn update_awake_playback(playing: bool) {
    SCREEN.with(|screen| {
        let mut policy = screen.borrow_mut();
        policy.playing = playing;
        policy.update(sys::set_keep_screen_on);
    });
}

/// Приложение скрыто или системе не хватает памяти: обложки скачаются заново, когда понадобятся,
/// а освобождённое аллокатор сразу отдаёт системе.
#[cfg(target_os = "android")]
fn on_lifecycle(event: &slint::android::android_activity::PollEvent<'_>) {
    use slint::android::android_activity::{MainEvent, PollEvent};
    match event {
        PollEvent::Main(MainEvent::Resume { .. }) => update_awake_foreground(true),
        PollEvent::Main(MainEvent::Pause | MainEvent::Stop | MainEvent::Destroy) => update_awake_foreground(false),
        _ => {}
    }
    if let PollEvent::Main(MainEvent::Stop | MainEvent::LowMemory) = event {
        IMAGES.with(|i| i.clear());
        // M_PURGE_ALL у scudo, Android 12+. На старых версиях вызов просто ничего не делает.
        const M_PURGE_ALL: i32 = -104;
        unsafe extern "C" {
            fn mallopt(param: i32, value: i32) -> i32;
        }
        unsafe { mallopt(M_PURGE_ALL, 0) };
    }
}

fn run() -> Result<(), slint::PlatformError> {
    let ui = App::new()?;
    ui.set_particle_background(storage::get_particle_background());
    art_meter::bind(ui.global::<ArtworkMeter>());
    particle_orb::bind(ui.global::<OrbPainter>());
    let _ = UI.set(ui.as_weak());
    #[cfg(not(target_os = "android"))]
    {
        ui.global::<Prof>().set_pc(true);
        ui.window().set_size(slint::LogicalSize::new(1040., 720.));
    }
    #[cfg(target_os = "android")]
    {
    bind_deco_press(&ui);
    let back_ui = ui.as_weak();
    i_slint_backend_android_activity::set_back_handler(move || {
        if let Some(ui) = back_ui.upgrade() {
            ui.invoke_handle_back();
        }
    });
    }
    ui.on_background_app(sys::background_task);
    ui.set_foreground_active(SCREEN.with(|screen| screen.borrow().foreground));
    refresh_monet_colors(&ui);
    ui.set_expressive_theme(match storage::get_theme() {
        id @ 0..=14 => id,
        _ => 14,
    });
    ui.on_particle_background_changed(|enabled| {
        if !storage::set_particle_background(enabled) {
            toast("Не удалось сохранить выбор фона. Проверьте свободное место.");
        }
    });
    ui.on_theme_changed(|i| {
        if !storage::set_theme(i) {
            toast("Не удалось сохранить тему. Проверьте свободное место.");
        }
    });

    #[cfg(target_os = "android")]
    if let Some(top) = sys::status_bar_height() {
        ui.global::<T>().set_top(top);
    }
    // Draw the first frame from bundled artwork and system fonts: no catalog traffic
    // and no waiting for fonts/SVGs from a remote site or another installed app.
    ui.global::<T>().set_display_font("Google Sans".into());
    set_icons(&ui, local_identity::icons());
    let wave: Rc<RefCell<Option<wave_gl::Wave>>> = Default::default();
    install_wave(&ui, include_str!("wave.frag").to_owned(), wave.clone());

    let weak = ui.as_weak();
    let player = Player::spawn(std::sync::Arc::new(move || {
        #[cfg(target_os = "android")]
        media::changed();
        let weak = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ui.invoke_refresh();
            }
        });
    }));

    // Local gain is independent of the OS mixer on both platforms.
    {
        let v = storage::get_volume();
        ui.global::<Now>().set_volume(v);
        player.send(Cmd::Volume(v));
        let p = player.clone();
        let weak = ui.as_weak();
        ui.global::<Now>().on_volume_adjust(move |value, save| {
            let v = value.clamp(0.0, 1.0);
            if let Some(app) = weak.upgrade() {
                app.global::<Now>().set_volume(v);
            }
            p.send(Cmd::Volume(v));
            if save { storage::set_volume(v); }
        });
    }
    #[cfg(not(target_os = "android"))]
    let shutdown = player.clone();
    #[cfg(target_os = "android")]
    media::start(player.clone());
    profile::bind(&ui, &player);
    {
        let (weak, p) = (ui.as_weak(), player.clone());
        ui.global::<Prof>().on_logout(move || {
            let Some(ui) = weak.upgrade() else { return };
            logout(&ui, &p);
        });
    }
    let cfg = Config::load();
    api::QUALITY.store(cfg.quality, std::sync::atomic::Ordering::Relaxed);
    ui.global::<Now>().set_quality(quality_index(cfg.quality));
    // Гостевого режима нет: без сохранённого токена показываем вход по коду устройства.
    ui.on_guest_hint(|| {});
    if let Some(token) = cfg.token {
        logged_in(&ui, &token, &player);
        player.send(Cmd::Login(token));
    } else {
        start_login(&ui, player.clone());
    }

    let sleep: Rc<RefCell<SleepTimer>> = Default::default();
    bind_player(&ui, &player, &sleep);
    {
        let p = player.clone();
        ui.on_play_wheel(move |i| {
            let Some(w) = home::wheel_item(i as usize) else { return };
            let source = match w.station() {
                Some(station) => Source::Seed { station, header: "Моя волна".into(), title: w.name },
                None => Source::Wave,
            };
            p.send(Cmd::Wave(source));
            p.send(Cmd::Resume);
        });
    }
    {
        let weak = ui.as_weak();
        let p = player.clone();
        ui.on_retry_login(move || {
            if let Some(ui) = weak.upgrade() {
                start_login(&ui, p.clone());
            }
        });
    }
    {
        let weak = ui.as_weak();
        let p = player.clone();
        ui.on_restart_login(move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_logged_in() { return; }
            p.send(Cmd::Logout);
            start_login(&ui, p.clone());
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_open_login(move || {
            if let Some(ui) = weak.upgrade() {
                open_device_login(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_open_device_login(move || {
            if let Some(ui) = weak.upgrade() {
                open_device_login(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_copy_device_code(move || {
            if let Some(ui) = weak.upgrade() {
                copy_device_code(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let p = player.clone();
        ui.on_cancel_login(move || {
            if let Some(ui) = weak.upgrade() {
                cancel_login(&ui, &p);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let p = player.clone();
        ui.on_cancel_device_login(move || {
            if let Some(ui) = weak.upgrade() {
                cancel_login(&ui, &p);
            }
        });
    }

    // Плеер шлёт notify на каждое событие, а позиция трека меняется и без событий.
    let refresh = {
        let weak = ui.as_weak();
        let player = player.clone();
        let wave = wave.clone();
        let queue: Rc<RefCell<Vec<String>>> = Default::default();
        move || {
            if let Some(ui) = weak.upgrade() {
                if !ui.get_logged_in() { update_awake_playback(false); return; }
                let state = player.state();
                sync(&ui, &player, &wave, &queue, &state);
                tick_sleep(&ui, &player, &sleep, &state);
            }
        }
    };
    ui.on_refresh(refresh.clone());
    #[cfg(target_os = "android")]
    ui.on_light_bars_changed(sys::set_light_bars);
    let timer = slint::Timer::default();
    // Events update metadata. Between them only sample the playback clock.
    let weak = ui.as_weak();
    let last_full = std::cell::Cell::new(Instant::now());
    let last_remote = std::cell::Cell::new(Instant::now() - Duration::from_secs(10));
    let remote_state: Arc<std::sync::Mutex<Option<(Instant, u64, u64, bool)>>> = Default::default();
    let remote_busy = Arc::new(AtomicBool::new(false));
    let p_remote = player.clone();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(100), move || {
        let Some(ui) = weak.upgrade() else { return };
        if !ui.get_logged_in() { return; }
        if ui.get_foreground_active() && !ui.global::<Now>().get_playing() {
            if last_remote.get().elapsed() >= Duration::from_secs(4) && !remote_busy.swap(true, Ordering::SeqCst) {
                last_remote.set(Instant::now());
                let (weak_r, busy_r, p_r, rs_clone) = (weak.clone(), remote_busy.clone(), p_remote.clone(), remote_state.clone());
                if let Some(api) = now::api() {
                    let token = api.token().to_string();
                    std::thread::spawn(move || {
                        let res = api::ynison::remote_now(&token, &api::ynison::device_id());
                        if let Err(ref e) = res {
                            log(format!("ynison remote: {e}"));
                        }
                        let payload = res.ok().flatten().and_then(|rp| {
                            let t = api.tracks(&[rp.track_id.clone()]).ok()?.into_iter().next()?;
                            Some((rp.device_name, t.title, t.artists, rp.progress_ms, rp.duration_ms, rp.paused))
                        });
                        busy_r.store(false, Ordering::SeqCst);
                        let _ = slint::invoke_from_event_loop(move || {
                            let Some(ui) = weak_r.upgrade() else { return };
                            let now = ui.global::<Now>();
                            if let Some((dev, title, artist, pos_ms, dur_ms, paused)) = payload {
                                if !p_r.state().playing {
                                    let label = if paused { format!("{dev} (пауза)") } else { dev };
                                    now.set_remote_playing(true);
                                    now.set_remote_device_name(label.into());
                                    now.set_remote_title(title.into());
                                    now.set_remote_artist(artist.into());
                                    now.set_remote_position_text(now::time(pos_ms as f32 / 1000.0).into());
                                    now.set_remote_duration_text(now::time(dur_ms as f32 / 1000.0).into());
                                    if let Ok(mut g) = rs_clone.lock() { *g = Some((Instant::now(), pos_ms, dur_ms, paused)); }
                                    return;
                                }
                            }
                            now.set_remote_playing(false);
                            if let Ok(mut g) = rs_clone.lock() { *g = None; }
                        });
                    });
                } else {
                    remote_busy.store(false, Ordering::SeqCst);
                }
            } else if let Some((at, pos_ms, dur_ms, paused)) = remote_state.lock().ok().and_then(|g| *g) {
                if !paused {
                    let cur_ms = pos_ms.saturating_add(at.elapsed().as_millis() as u64).min(dur_ms.max(pos_ms));
                    ui.global::<Now>().set_remote_position_text(now::time(cur_ms as f32 / 1000.0).into());
                }
            }
        }
        if last_full.get().elapsed() >= Duration::from_secs(1) {
            last_full.set(Instant::now());
            refresh();
        } else if ui.get_foreground_active() && ui.global::<Now>().get_playing() {
            let (position, duration, playing) = player.playback_clock();
            if playing && duration.is_finite() && duration > 0.0 && position.is_finite() {
                let now = ui.global::<Now>();
                let progress = (position / duration).clamp(0.0, 1.0);
                if now.get_progress() != progress {
                    now.set_progress(progress);
                    now.set_position_text(now::time(position).into());
                    now.set_lyric(now::lyric_at(position));
                }
            }
        }
    });

    #[cfg(windows)]
    {
        // Winit creates the native HWND once the event loop resumes.
        tray::schedule(ui.as_weak(), 20);
    }
    let result = ui.run();
    #[cfg(not(target_os = "android"))]
    shutdown.leave();
    result
}

fn logged_in(ui: &App, token: &str, player: &Player) {
    let api = Arc::new(Api::new(token));
    let images = IMAGES.with(|i| i.clone());
    home::start(ui, api.clone(), images.clone());
    pages::start(ui, api.clone(), player.clone());
    now::start(ui, api.clone(), images);
    let p = player.clone();
    let a = api.clone();
    ui.global::<Now>().on_download(move || {
        let s = p.state();
        if let Some(t) = s.track.clone() {
            download::start(a.clone(), std::path::Path::new(""), yamusic_core::data::save::Naming::Plain, vec![t]);
            warn_no_plus(&s);
        }
    });
    profile::start(ui, api);
    ui.set_logged_in(true);
    #[cfg(target_os = "android")]
    media::set_authorized(true);
}

fn logout(ui: &App, player: &Player) {
    #[cfg(target_os = "android")]
    media::set_authorized(false);
    AUTH_GENERATION.fetch_add(1, Ordering::SeqCst);
    PLUS_WARNED.store(false, Ordering::Relaxed);
    let token = Config::load().token.clone();
    player.send(Cmd::Logout);
    if let Some(token) = token {
        std::thread::spawn(move || {
            if let Err(e) = auth::revoke(&token) {
                log(format!("выход: токен не отозван: {e}"));
            }
        });
    }
    let mut c = Config::load();
    c.forget_token();
    c.forget_refresh();
    c.token_expires = None;
    c.save();
    profile::clear(ui);
    pages::clear_account(ui);
    ui.set_tab(0);
    ui.global::<Pages>().set_shown(false);
    start_login(ui, player.clone());
}

/// Сбросить на экране входа код устройства и состояние ожидания.
fn reset_login_ui(ui: &App, hint: &str) {
    ui.set_logged_in(false);
    ui.set_login_loading(false);
    ui.set_login_device_active(false);
    ui.set_login_device_code("".into());
    ui.set_login_device_seconds(0);
    ui.set_login_hint(hint.into());
}

fn cancel_login(ui: &App, player: &Player) {
    if ui.get_logged_in() {
        return;
    }
    AUTH_GENERATION.fetch_add(1, Ordering::SeqCst);
    player.send(Cmd::Logout);
    reset_login_ui(ui, "Вход отменён. Нажмите «Получить код», чтобы начать заново.");
}

/// Вход по коду устройства из yamusic-rs-monet 1.2.2: OAuth-приложение Android,
/// ya.ru/device, токен и refresh_token сохраняются в Config.
fn start_login(ui: &App, player: Player) {
    let generation = AUTH_GENERATION.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    reset_login_ui(ui, "Получаем код…");
    ui.set_login_loading(true);
    let weak = ui.as_weak();
    let hostname = Some(std::env::consts::OS);
    std::thread::spawn(move || {
        let alive = move || AUTH_GENERATION.load(Ordering::SeqCst) == generation;
        let show = |hint: String, loading: bool| {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if !alive() { return; }
                if let Some(ui) = weak.upgrade() {
                    reset_login_ui(&ui, &hint);
                    ui.set_login_loading(loading);
                }
            });
        };
        let code = match auth::device_code(env!("APP_NAME"), hostname.as_deref()) {
            Ok(c) => c,
            Err(e) => return show(format!("Не удалось получить код: {e}"), false),
        };
        if !alive() {
            return;
        }
        let expires_at = Instant::now() + Duration::from_secs(code.expires_in.max(1));
        let user_code = code.user_code.clone();
        {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if !alive() { return; }
                if let Some(ui) = weak.upgrade() {
                    ui.set_login_loading(false);
                    ui.set_login_device_active(true);
                    ui.set_login_device_code(user_code.into());
                    ui.set_login_hint("Нажмите кнопку и вставьте код на странице Яндекса.".into());
                }
            });
        }
        let mut poll_at = Instant::now() + Duration::from_secs(code.interval.max(1));
        loop {
            let left = expires_at.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as u64;
            {
                let weak = weak.clone();
                let seconds = left.min(i32::MAX as u64) as i32;
                let _ = slint::invoke_from_event_loop(move || {
                    if !alive() { return; }
                    if let Some(ui) = weak.upgrade() {
                        ui.set_login_device_seconds(seconds);
                    }
                });
            }
            if left == 0 {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
            if Instant::now() < poll_at && alive() { continue; }
            if Instant::now() >= expires_at { break; }
            if !alive() {
                return;
            }
            match auth::poll(&code.device_code) {
                auth::Poll::Pending => { poll_at = Instant::now() + Duration::from_secs(code.interval.max(1)); continue; },
                auth::Poll::Failed(e) => {
                    if alive() {
                        show(format!("Не удалось войти: {e}"), false);
                    }
                    return;
                }
                auth::Poll::Done(token) => {
                    if !alive() {
                        return;
                    }
                    let mut c = Config::load();
                    c.token = Some(token.access.clone());
                    c.refresh_token = token.refresh;
                    c.token_expires = token.expires_in.map(|s| config::now_secs() + s);
                    c.save();
                    player.send(Cmd::Login(token.access.clone()));
                    let weak = weak.clone();
                    let player = player.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = weak.upgrade() {
                            if alive() {
                                logged_in(&ui, &token.access, &player);
                            }
                        }
                    });
                    return;
                }
            }
        }
        if alive() {
            show("Код истёк. Нажмите «Получить код», чтобы начать заново.".into(), false);
        }
    });
}

fn device_code_live(ui: &App) -> bool {
    !ui.get_logged_in() && ui.get_login_device_active() && !ui.get_login_device_code().is_empty() && ui.get_login_device_seconds() > 0
}

fn open_device_login(ui: &App) {
    if device_code_live(ui) {
        copy_device_code(ui);
        sys::open_url("https://ya.ru/device");
    }
}

fn copy_device_code(ui: &App) {
    if !device_code_live(ui) { return; }
    if sys::copy_device_code(ui.get_login_device_code().as_str()) {
        ui.set_login_hint("Код скопирован. Откройте ya.ru/device и введите его.".into());
    } else {
        ui.set_login_hint("Не удалось скопировать код. Введите его вручную.".into());
    }
}
/// Local fractional seek commit, never called for pointer movement. The
/// opaque generation prevents a swipe begun on the old track from seeking
/// the new track; publish the accepted value synchronously before preview ends.
fn commit_seek_fraction(ui: &App, player: &Player, fraction: f32, revision: &str) {
    if !fraction.is_finite() { return; }
    let Ok(generation) = revision.parse::<u64>() else { return };
    let s = player.state();
    if s.track_generation() != generation || !s.duration.is_finite() || s.duration <= 0.0 { return; }
    if let Some(position) = player.seek_for_generation(generation, fraction.clamp(0.0, 1.0) * s.duration) {
        let now = ui.global::<Now>();
        now.set_progress((position / s.duration).clamp(0.0, 1.0));
        now.set_position_text(now::time(position).into());
    }
}

/// Кнопки плеера, шторок и плашки волны.
fn bind_player(ui: &App, player: &Player, sleep: &Rc<RefCell<SleepTimer>>) {
    let p_wave = player.clone();
    ui.on_wave_filter_changed(move |mood, lang| {
        let mut seeds = Vec::new();
        if !mood.is_empty() { seeds.push(mood.to_string()); }
        if !lang.is_empty() { seeds.push(lang.to_string()); }
        p_wave.send(Cmd::TuneWave(seeds));
    });
    let prof = ui.global::<Prof>();
    #[cfg(windows)]
    {
        let [hk_prev, hk_next, hk_play] = storage::get_hotkeys();
        prof.set_hotkey_prev(hk_prev.into());
        prof.set_hotkey_next(hk_next.into());
        prof.set_hotkey_play(hk_play.into());
        let weak_hk = ui.as_weak();
        prof.on_save_hotkeys(move |prev, next, play| {
            let Some(ui) = weak_hk.upgrade() else { return };
            let prof = ui.global::<Prof>();
            let (p, n, pl) = (prev.trim().to_string(), next.trim().to_string(), play.trim().to_string());
            let [ok_p, ok_n, ok_pl] = tray::apply_hotkeys(&p, &n, &pl);
            storage::set_hotkeys(&p, &n, &pl);
            let mut failed = Vec::new();
            if !ok_p { failed.push("Предыдущий"); }
            if !ok_n { failed.push("Следующий"); }
            if !ok_pl { failed.push("Пауза/Пуск"); }
            if failed.is_empty() {
                prof.set_hotkey_status("Клавиши сохранены и применены!".into());
            } else {
                prof.set_hotkey_status(format!("Не удалось назначить (неверный формат или заняты): {}", failed.join(", ")).into());
            }
        });
        let weak_rst = ui.as_weak();
        prof.on_reset_hotkeys(move || {
            let Some(ui) = weak_rst.upgrade() else { return };
            let prof = ui.global::<Prof>();
            let [p, n, pl] = storage::DEFAULT_HOTKEYS;
            prof.set_hotkey_prev(p.into());
            prof.set_hotkey_next(n.into());
            prof.set_hotkey_play(pl.into());
            storage::set_hotkeys(p, n, pl);
            let _ = tray::apply_hotkeys(p, n, pl);
            prof.set_hotkey_status("Сброшено на Ctrl+Alt+Left / Right / Space.".into());
        });
    }
    let spotify_pkce: Arc<std::sync::Mutex<Option<spotify::PkceSession>>> = Default::default();
    let spotify_token: Arc<std::sync::Mutex<Option<String>>> = Default::default();
    let (weak_login, pkce_login, tok_login) = (ui.as_weak(), spotify_pkce.clone(), spotify_token.clone());
    prof.on_spotify_login(move |raw_cid| {
        let Some(ui) = weak_login.upgrade() else { return };
        let prof = ui.global::<Prof>();
        let session = match spotify::create_pkce_session(&raw_cid) {
            Ok(s) => s,
            Err(e) => { prof.set_spotify_status(e.into()); return; }
        };
        let auth_url = session.auth_url.clone();
        *pkce_login.lock().unwrap() = Some(session.clone());
        prof.set_spotify_auth_waiting(true);
        prof.set_spotify_status("Открываем браузер для входа в Spotify…".into());
        sys::open_url(&auth_url);
        #[cfg(not(target_os = "android"))]
        {
            let (weak_cb, tok_cb, expected_state) = (weak_login.clone(), tok_login.clone(), session.state.clone());
            std::thread::spawn(move || {
                let res = spotify::wait_for_local_callback(&expected_state)
                    .and_then(|code| spotify::exchange_pkce_code(&session, &code));
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = weak_cb.upgrade() else { return };
                    let prof = ui.global::<Prof>();
                    match res {
                        Ok(token) => {
                            *tok_cb.lock().unwrap() = Some(token);
                            prof.set_spotify_auth_waiting(false);
                            prof.set_spotify_logged_in(true);
                            prof.set_spotify_status("Spotify подключён! Нажмите «Сканировать и перенести всё».".into());
                        }
                        Err(e) => {
                            prof.set_spotify_status(e.into());
                        }
                    }
                });
            });
        }
    });
    let (weak_cb, pkce_cb, tok_cb) = (ui.as_weak(), spotify_pkce.clone(), spotify_token.clone());
    prof.on_spotify_submit_callback(move |raw_url| {
        let Some(ui) = weak_cb.upgrade() else { return };
        let prof = ui.global::<Prof>();
        let Some(session) = pkce_cb.lock().unwrap().clone() else {
            prof.set_spotify_status("Сначала нажмите «Войти через Spotify».".into());
            return;
        };
        let code = match spotify::parse_callback_code(&raw_url, Some(&session.state)) {
            Ok(c) => c,
            Err(e) => { prof.set_spotify_status(e.into()); return; }
        };
        prof.set_spotify_status("Получаем токен Spotify…".into());
        let (weak_u, tok_u) = (weak_cb.clone(), tok_cb.clone());
        std::thread::spawn(move || {
            let res = spotify::exchange_pkce_code(&session, &code);
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = weak_u.upgrade() else { return };
                let prof = ui.global::<Prof>();
                match res {
                    Ok(token) => {
                        *tok_u.lock().unwrap() = Some(token);
                        prof.set_spotify_auth_waiting(false);
                        prof.set_spotify_logged_in(true);
                        prof.set_spotify_status("Spotify подключён! Нажмите «Сканировать и перенести всё».".into());
                    }
                    Err(e) => prof.set_spotify_status(e.into()),
                }
            });
        });
    });
    let (weak_sync, p_sync, tok_sync) = (ui.as_weak(), player.clone(), spotify_token);
    prof.on_spotify_sync_account(move || {
        let Some(ui) = weak_sync.upgrade() else { return };
        let prof = ui.global::<Prof>();
        if prof.get_spotify_busy() { return; }
        let Some(token) = tok_sync.lock().unwrap().clone() else {
            prof.set_spotify_status("Сначала войдите в аккаунт Spotify.".into());
            return;
        };
        let Some(api) = now::api() else {
            prof.set_spotify_status("Сначала войдите в аккаунт Яндекс Музыки.".into());
            return;
        };
        let uid = p_sync.state().uid;
        if uid.trim().is_empty() {
            prof.set_spotify_status("Сначала войдите в аккаунт Яндекс Музыки.".into());
            return;
        }
        prof.set_spotify_busy(true);
        prof.set_spotify_percent(5);
        prof.set_spotify_status("Начинаем сканирование Spotify…".into());
        let weak_bg = weak_sync.clone();
        std::thread::spawn(move || {
            let weak_prog = weak_bg.clone();
            let res = spotify::sync_spotify_account(&api, &uid, &token, move |pct, msg| {
                let text = msg.to_string();
                let weak_p = weak_prog.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = weak_p.upgrade() {
                        let prof = ui.global::<Prof>();
                        prof.set_spotify_percent(pct);
                        prof.set_spotify_status(text.into());
                    }
                });
            });
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = weak_bg.upgrade() else { return };
                let prof = ui.global::<Prof>();
                prof.set_spotify_busy(false);
                match res {
                    Ok(sum) => {
                        now::reload_playlists();
                        prof.set_spotify_percent(100);
                        prof.set_spotify_status(format!(
                            "Готово! В лайки добавлено: {}, создано плейлистов: {}, треков перенесено: {}.",
                            sum.liked_added, sum.playlists_created, sum.tracks_added
                        ).into());
                    }
                    Err(e) => {
                        prof.set_spotify_percent(-1);
                        prof.set_spotify_status(format!("Ошибка синхронизации: {e}").into());
                    }
                }
            });
        });
    });
    let spotify_last: Arc<std::sync::Mutex<Option<(String, api::Playlist)>>> = Default::default();
    let (weak_sp, p_sp, last_sp) = (ui.as_weak(), player.clone(), spotify_last.clone());
    prof.on_spotify_import(move |raw_input, raw_title| {
        let Some(ui) = weak_sp.upgrade() else { return };
        let prof = ui.global::<Prof>();
        if prof.get_spotify_busy() { return; }
        let input = raw_input.trim().to_string();
        if input.is_empty() {
            prof.set_spotify_status("Вставьте ссылку Spotify или список треков.".into());
            return;
        }
        let Some(api) = now::api() else {
            prof.set_spotify_status("Сначала войдите в аккаунт Яндекс Музыки.".into());
            return;
        };
        let uid = p_sp.state().uid;
        if uid.trim().is_empty() {
            prof.set_spotify_status("Сначала войдите в аккаунт Яндекс Музыки.".into());
            return;
        }
        let title_override = raw_title.trim().to_string();
        prof.set_spotify_busy(true);
        prof.set_spotify_can_play(false);
        prof.set_spotify_percent(0);
        prof.set_spotify_status("Читаем список треков…".into());
        let (weak_bg, last_bg) = (weak_sp.clone(), last_sp.clone());
        let uid_bg = uid.clone();
        std::thread::spawn(move || {
            let loaded = if let Some((kind, id)) = spotify::parse_spotify_target(&input) {
                spotify::fetch_spotify_embed(&kind, &id)
            } else {
                let entries = spotify::parse_text_tracks(&input);
                if entries.is_empty() {
                    Err("Не удалось распознать ссылку Spotify или треки.".into())
                } else {
                    Ok(("Импорт из Spotify".to_string(), entries))
                }
            };
            let (found_name, entries) = match loaded {
                Ok(v) => v,
                Err(e) => {
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = weak_bg.upgrade() {
                            let prof = ui.global::<Prof>();
                            prof.set_spotify_busy(false);
                            prof.set_spotify_percent(-1);
                            prof.set_spotify_status(e.into());
                        }
                    });
                    return;
                }
            };
            let final_title = if title_override.is_empty() { found_name } else { title_override };
            let weak_prog = weak_bg.clone();
            let res = spotify::import_to_yandex(&api, &uid_bg, &final_title, &entries, move |done, total, query| {
                let pct = ((done as f32 / total.max(1) as f32) * 100.0).round() as i32;
                let msg = format!("Поиск {done}/{total}: {query}");
                let weak_u = weak_prog.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = weak_u.upgrade() {
                        let prof = ui.global::<Prof>();
                        prof.set_spotify_percent(pct);
                        prof.set_spotify_status(msg.into());
                    }
                });
            });
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = weak_bg.upgrade() else { return };
                let prof = ui.global::<Prof>();
                prof.set_spotify_busy(false);
                match res {
                    Ok(done) => {
                        now::reload_playlists();
                        let name = done.playlist.title.clone();
                        let summary = if done.missed.is_empty() {
                            format!("Готово! Перенесено {} из {} треков в «{}».", done.matched, done.total, name)
                        } else {
                            format!("Готово! Перенесено {} из {} треков в «{}». Не найдено: {}.", done.matched, done.total, name, done.missed.len())
                        };
                        prof.set_spotify_percent(100);
                        prof.set_spotify_status(summary.into());
                        prof.set_spotify_result_name(name.into());
                        prof.set_spotify_can_play(true);
                        *last_bg.lock().unwrap() = Some((uid_bg, done.playlist));
                    }
                    Err(e) => {
                        prof.set_spotify_percent(-1);
                        prof.set_spotify_status(format!("Ошибка импорта: {e}").into());
                    }
                }
            });
        });
    });
    let (weak_play, p_play, last_play) = (ui.as_weak(), player.clone(), spotify_last);
    prof.on_spotify_play_result(move || {
        let Some((uid, pl)) = last_play.lock().unwrap().clone() else { return };
        let Some(api) = now::api() else { return };
        let (weak_u, p_u) = (weak_play.clone(), p_play.clone());
        let (kind, title) = (pl.kind.clone(), pl.title.clone());
        std::thread::spawn(move || {
            match api.playlist(&uid, &kind) {
                Ok((_, tracks)) if !tracks.is_empty() => {
                    let source = yamusic_core::player::Source::List {
                        kind: yamusic_core::player::ListKind::Playlist,
                        id: format!("{uid}:{kind}"),
                        title,
                    };
                    p_u.send(Cmd::PlayList {
                        source,
                        tracks,
                        start: 0,
                        after: yamusic_core::player::After::Loop,
                    });
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = weak_u.upgrade() {
                            ui.global::<Prof>().set_screen(0);
                        }
                    });
                }
                Ok(_) => toast("Плейлист пока пуст"),
                Err(e) => toast(format!("Не удалось открыть плейлист: {e}")),
            }
        });
    });
    let now = ui.global::<Now>();
    let p_claim = player.clone();
    now.on_claim_remote(move || {
        p_claim.send(Cmd::TransferDevice(None, Box::new(|res| {
            if let Err(e) = res {
                toast(format!("Не удалось перенести воспроизведение: {e}"));
            }
        })));
    });
    let weak = ui.as_weak();
    now.on_seek_lyric(move |index, revision| {
        let Some(ui) = weak.upgrade() else { return };
        let now = ui.global::<Now>();
        let duration = now.get_duration_ms() as f32 / 1000.0;
        if duration > 0.0 && index >= 0 {
            if let Some(position) = now::lyric_position(index as usize) {
                now.invoke_seek_current((position / duration).clamp(0.0, 1.0), revision);
            }
        }
    });
    let p = player.clone();
    now.on_play_pause(move || p.send(Cmd::PlayPause));
    let p = player.clone();
    now.on_next(move || { PREVIOUS_REQUEST.store(false, Ordering::Relaxed); p.send(Cmd::Next); });
    let p = player.clone();
    now.on_prev(move || { PREVIOUS_REQUEST.store(true, Ordering::Relaxed); p.send(Cmd::Prev); });
    let p = player.clone();
    now.on_like(move || {
        if let Some(t) = p.state().track {
            p.send(Cmd::LikeTrack(t, None));
        }
    });
    let p = player.clone();
    now.on_dislike(move || p.send(Cmd::Dislike(None)));
    let (p, weak) = (player.clone(), ui.as_weak());
    now.on_seek(move |f| {
        if let Some(ui) = weak.upgrade() {
            let revision = ui.global::<Now>().get_track_revision();
            commit_seek_fraction(&ui, &p, f, revision.as_str());
        }
    });
    let (p, weak) = (player.clone(), ui.as_weak());
    now.on_seek_current(move |f, revision| {
        if let Some(ui) = weak.upgrade() { commit_seek_fraction(&ui, &p, f, revision.as_str()); }
    });
    let p = player.clone();
    now.on_toggle_repeat(move || {
        let next = match p.state().repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        p.send(Cmd::Repeat(next));
    });
    let p = player.clone();
    now.on_toggle_shuffle(move || p.send(Cmd::Shuffle(!p.state().shuffle)));
    let p = player.clone();
    now.on_track_wave(move || {
        let Some(t) = p.state().track else { return };
        p.send(Cmd::Wave(Source::Seed { station: format!("track:{}", t.id), header: "Моя волна по треку".into(), title: t.title }));
        p.send(Cmd::Resume);
    });
    let p = player.clone();
    now.on_share(move || {
        if let Some(t) = p.state().track {
            sys::share(&track_link(&t));
        }
    });
    let p = player.clone();
    now.on_trailer(move || {
        let (Some(t), Some(api)) = (p.state().track, now::api()) else { return };
        let Some(album) = t.album_id else { return };
        let p = p.clone();
        std::thread::spawn(move || match api.trailer(&format!("albums/{album}")) {
            Ok((title, tracks)) => {
                p.send(Cmd::PlayList { source: Source::List { kind: ListKind::Album, id: album, title }, tracks, start: 0, after: After::Wave(Source::Wave) });
                p.send(Cmd::Resume);
            }
            Err(e) => log(format!("трейлер: {e}")),
        });
    });
    let p = player.clone();
    now.on_play_similar(move |i| {
        let tracks = now::similar();
        if (i as usize) < tracks.len() {
            p.send(Cmd::PlayList {
                source: Source::List { kind: ListKind::Tracks, id: String::new(), title: "Похожие треки".into() },
                tracks,
                start: i as usize,
                after: After::Wave(Source::Wave),
            });
            p.send(Cmd::Resume);
        }
    });
    let p = player.clone();
    now.on_add_to_playlist(move |i| {
        let (Some(t), Some((uid, list)), Some(api)) = (p.state().track, now::playlist(i as usize), now::api()) else { return };
        std::thread::spawn(move || match api.add_to_playlist(&uid, &list.kind, &[t]) {
            Ok(()) => {
                toast(format!("Добавлено в «{}»", list.title));
                let _ = slint::invoke_from_event_loop(now::reload_playlists);
            }
            Err(e) => log(format!("добавить в плейлист: {e}")),
        });
    });
    now.on_like_artist(|i| now::toggle_artist_like(i as usize));
    let p = player.clone();
    now.on_open_artist(move |i| {
        if i < 0 {
            pages::open_artists(&p.state().track.map(|t| t.artist_list).unwrap_or_default());
        } else if let Some(id) = now::artist_id(i) {
            pages::open(&format!("artist:{id}"));
        }
    });
    let p = player.clone();
    now.on_open_album(move || {
        if let Some(a) = p.state().track.and_then(|t| t.album_id) {
            pages::open(&format!("album:{a}"));
        }
    });
    let p = player.clone();
    now.on_open_source(move || {
        let Source::List { kind, id, .. } = p.state().source else { return };
        match kind {
            ListKind::Album => pages::open(&format!("album:{id}")),
            ListKind::Playlist => pages::open(&format!("playlist:{id}")),
            ListKind::Artist => pages::open(&format!("artist:{id}")),
            ListKind::Likes => pages::open("likes:"),
            ListKind::Tracks => {}
        }
    });
    let p = player.clone();
    now.on_back_to_wave(move || {
        p.send(Cmd::Wave(Source::Wave));
        p.send(Cmd::Resume);
    });
    let p = player.clone();
    now.on_jump(move |i| p.send(Cmd::Jump(i as usize)));
    let weak = ui.as_weak();
    now.on_set_quality(move |i| {
        let q = [3, 0, 1, 2][i.clamp(0, 3) as usize];
        api::QUALITY.store(q, std::sync::atomic::Ordering::Relaxed);
        let mut c = Config::load();
        c.quality = q;
        c.save();
        if let Some(ui) = weak.upgrade() {
            ui.global::<Now>().set_quality(i);
        }
    });
    let (s, p) = (sleep.clone(), player.clone());
    now.on_start_timer(move |minutes, end_of_track| {
        *s.borrow_mut() = if end_of_track {
            SleepTimer { at: None, after_track: p.state().track.map(|t| t.id) }
        } else {
            SleepTimer { at: Some(Instant::now() + Duration::from_secs(minutes.max(1) as u64 * 60)), after_track: None }
        };
    });
    let s = sleep.clone();
    now.on_stop_timer(move || *s.borrow_mut() = SleepTimer::default());
    now.on_load_devices(now::load_devices);
    let p = player.clone();
    now.on_select_device(move |i| {
        if i < 0 {
            p.send(Cmd::TransferDevice(
                None,
                Box::new(|res| match res {
                    Ok(()) => {
                        let _ = slint::invoke_from_event_loop(|| now::mark_active_device(None));
                    }
                    Err(e) => toast(format!("Не удалось переключить: {e}")),
                }),
            ));
            return;
        }
        let Some(dev) = now::device(i as usize) else { return };
        let (id, title) = (dev.id, dev.title);
        p.send(Cmd::TransferDevice(
            Some(id.clone()),
            Box::new(move |res| match res {
                Ok(()) => {
                    toast(format!("Воспроизведение переведено на «{title}»"));
                    let _ = slint::invoke_from_event_loop(move || now::mark_active_device(Some(&id)));
                }
                Err(e) => toast(format!("Не удалось переключить: {e}")),
            }),
        ));
    });
}

/// Качество из настроек → пункт шторки. «Автоматическое» хранится как 3, на десктопе его нет.
fn quality_index(q: u8) -> i32 {
    match q {
        3 => 0,
        0 => 1,
        1 => 2,
        _ => 3,
    }
}

pub(crate) fn track_link(t: &Track) -> String {
    match &t.album_id {
        Some(a) => format!("https://music.yandex.ru/album/{a}/track/{}", t.id),
        None => format!("https://music.yandex.ru/track/{}", t.id),
    }
}

fn tick_sleep(ui: &App, player: &Player, sleep: &Rc<RefCell<SleepTimer>>, s: &yamusic_core::player::Shared) {
    let mut t = sleep.borrow_mut();
    let now = ui.global::<Now>();
    let left = match (&t.at, &t.after_track) {
        (Some(at), _) => at.saturating_duration_since(Instant::now()).as_secs_f32(),
        (None, Some(id)) if s.track.as_ref().is_some_and(|t| &t.id == id) => (s.duration - s.position).max(0.1),
        // Заиграл следующий трек: тот, на котором ставили таймер, доиграл.
        (None, Some(_)) => 0.0,
        (None, None) => {
            now.set_timer_on(false);
            return;
        }
    };
    if left <= 0.0 {
        if s.playing {
            player.send(Cmd::PlayPause);
        }
        *t = SleepTimer::default();
    }
    now.set_timer_on(left > 0.0);
    now.set_timer_left(timer_text(left.ceil()).into());
}

fn timer_text(sec: f32) -> String {
    let s = sec.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// Состояние плеера → свойства окна и сцена волны.
fn sync(ui: &App, player: &Player, wave: &Rc<RefCell<Option<wave_gl::Wave>>>, queue: &Rc<RefCell<Vec<String>>>, s: &yamusic_core::player::Shared) {
    if !ui.get_logged_in() { update_awake_playback(false); return; }
    let audible = s.playing && !s.paused && s.track.is_some();
    update_awake_playback(audible);
    now::set_uid(&s.uid);
    now::track_changed(s.track.as_ref());
    pages::source_changed(&s);
    let now = ui.global::<Now>();
    if s.volume.is_finite() { now.set_volume(s.volume.clamp(0.0, 1.0)); }
    if let Some((message, at)) = &s.error {
        if message == yamusic_core::player::SEEK_FAILED_MESSAGE && at.elapsed() < Duration::from_secs(5) {
            let new_error = LAST_SEEK_ERROR.with(|seen| {
                let mut seen = seen.borrow_mut();
                if *seen == Some(*at) { false } else { *seen = Some(*at); true }
            });
            if new_error { toast(message.clone()); }
        }
    }
    if now.get_track_id().as_str() != s.track.as_ref().map(|t| t.id.as_str()).unwrap_or("") {
        now.set_reverse_track(PREVIOUS_REQUEST.swap(false, Ordering::Relaxed));
    }
    now.set_track_id(s.track.as_ref().map(|t| t.id.as_str()).unwrap_or("").into());
    now.set_track_revision(s.track.as_ref().map(|_| s.track_generation().to_string().into()).unwrap_or_default());
    now.set_playing(audible);
    now.set_loading(s.loading);
    if s.playing {

        warn_no_plus(&s);
    }
    now.set_liked(s.track.as_ref().is_some_and(|t| player.is_liked(&t.id)));
    let duration = if s.track.is_some() && s.duration.is_finite() { s.duration.max(0.0) } else { 0.0 };
    let position = if s.position.is_finite() { s.position.clamp(0.0,duration) } else { 0.0 };
    now.set_progress(if duration > 0.0 { position / duration } else { 0.0 });
    now.set_position_text(now::time(position).into());
    now.set_duration_ms((duration * 1000.0).round() as i32);
    now.set_duration_text(now::time(duration).into());
    now.set_lyric(now::lyric_at(s.position));
    now.set_shuffle(s.shuffle);
    now.set_repeat(match s.repeat {
        Repeat::Off => 0,
        Repeat::All => 1,
        Repeat::One => 2,
    });
    let source = match &s.source {
        Source::Wave => "Моя волна",
        Source::Seed { header, .. } => header.as_str(),
        Source::List { title, .. } => title.as_str(),
    };
    now.set_source(source.into());
    let pill = match &s.source {
        Source::Wave => "",
        Source::Seed { title, .. } if !title.is_empty() => title.as_str(),
        Source::Seed { header, .. } => header.as_str(),
        Source::List { title, .. } => title.as_str(),
    };
    now.set_pill(pill.into());
    let status = match &s.status {
        Status::LoggedOut => "",
        Status::Connecting => "Подключаемся…",
        Status::Ready if s.track.is_none() => "Загружаем волну…",
        Status::Ready => "",
        Status::Failed(e) => e.as_str(),
    };
    let status = s.error.as_ref().map(|(e, _)| e.as_str()).unwrap_or(status);
    now.set_status(status.into());

    if !queue.borrow().iter().eq(s.upcoming.iter().map(|t| &t.id)) {
        set_queue(ui, &s.upcoming);
        *queue.borrow_mut() = s.upcoming.iter().map(|t| t.id.clone()).collect();
    }
    if wave.borrow_mut().as_mut().is_some_and(|w| w.set_mood(s.track.as_ref().and_then(|t| t.mood))) {
        ui.window().request_redraw();
    }
}

fn set_queue(ui: &App, tracks: &[Track]) {
    let model = Rc::new(VecModel::from(tracks.iter().map(now::track_row).collect::<Vec<_>>()));
    let px = (52.0 * ui.window().scale_factor()).round() as u32;
    IMAGES.with(|images| {
        // Warm the exact thumbnail key used by now::track_changed, before queue artwork.
        if let Some(uri) = tracks.first().and_then(|t| t.cover.as_ref()) {
            let thumb = (96.0 * ui.window().scale_factor()).round() as u32;
            images.get(&api::pic(uri, thumb), thumb, |_| {});
        }
        for (i, t) in tracks.iter().enumerate() {
            let Some(uri) = &t.cover else { continue };
            let m = model.clone();
            images.get(&api::pic(uri, px), px, move |img| {
                if let Some(mut row) = m.row_data(i) {
                    row.cover = img.clone();
                    m.set_row_data(i, row);
                }
            });
        }
    });
    ui.global::<Now>().set_queue(ModelRc::from(model));
}

fn set_icons(ui: &App, icons: Icons) {
    ui.set_icons(icons.clone());
    ui.global::<Now>().set_icons(icons);
}

/// Шейдер волны рисуется перед интерфейсом в каждом кадре, пока окно на экране.
fn install_wave(ui: &App, fragment: String, wave: Rc<RefCell<Option<wave_gl::Wave>>>) {
    let weak = ui.as_weak();
    let redraw_ui = ui.as_weak();
    ui.on_redraw_background(move || {
        if let Some(ui) = redraw_ui.upgrade() { ui.window().request_redraw(); }
    });
    let res = ui.window().set_rendering_notifier(move |state, api| match state {
        slint::RenderingState::RenderingSetup => {
            let slint::GraphicsAPI::NativeOpenGL { get_proc_address } = api else {
                log("фон: рендерер не на OpenGL");
                return;
            };
            // SAFETY: Slint invokes the notifier with the window GL context current.
            let gl = unsafe { glow::Context::from_loader_function_cstr(|name| get_proc_address(name)) };
            match unsafe { wave_gl::Wave::new(gl, &fragment) } {
                Ok(w) => {
                    *wave.borrow_mut() = Some(w);
                    if let Some(ui) = weak.upgrade() { ui.set_shader_ready(true); }
                }
                Err(e) => log(format!("фон: {e}")),
            }
        }
        slint::RenderingState::BeforeRendering => {
            let Some(ui) = weak.upgrade() else { return };
            if !ui.get_logged_in() || !ui.get_theme_background() || ui.get_sphere_theme(){return;}
            if let Some(w) = wave.borrow_mut().as_mut() {
                let size = ui.window().size();
                let motion = if ui.get_wave_moving() { wave_gl::Motion::Moving } else { wave_gl::Motion::Still };
                unsafe { w.draw(size.width, size.height, motion, ui.get_expressive_theme(), ui.get_shader_surface(), ui.get_shader_ink(), ui.get_shader_fg(), ui.get_shader_level()) };
            }
        }
        slint::RenderingState::RenderingTeardown => {
            *wave.borrow_mut() = None;
            if let Some(ui) = weak.upgrade() { ui.set_shader_ready(false); }
        }
        _ => {}
    });
    if let Err(e) = res {
        log(format!("фон: {e:?}"));
    }
}
