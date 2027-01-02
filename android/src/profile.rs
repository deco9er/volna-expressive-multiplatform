//! Профиль и настройки.

use crate::{sys, App, Prof};
#[cfg_attr(windows, path = "../../windows/wallpaper.rs")]
#[cfg_attr(target_os = "android", path = "wallpaper.rs")]
#[cfg_attr(target_os = "linux", path = "../../linux/wallpaper.rs")]
mod wallpaper;
#[cfg(windows)]
#[path = "../../windows/upgrade.rs"]
mod upgrade;
fn skipped_path()->std::path::PathBuf {yamusic_core::config::dir().join("skipped-version")}
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use yamusic_core::api::{self, Api};
use yamusic_core::audio::eq;
use yamusic_core::config::{log, Config};
use yamusic_core::player::{Cmd, Player};
const SUPPORT_CHAT: &str =
    "https://yandex.ru/chat?context=%7B%22entrypoint%22%3A%22web_desktop%22%7D#/user/ee219503-b69b-9484-405b-6877a510e13c";

thread_local! {
    static API: RefCell<Option<Arc<Api>>> = const { RefCell::new(None) };
    static VOLNA_RELEASE: RefCell<Option<yamusic_core::update::Release>> = const { RefCell::new(None) };
    static VOLNA_READY: RefCell<Option<ReadyUpdate>> = const { RefCell::new(None) };
}

#[derive(Clone)]
struct ReadyUpdate { path: std::path::PathBuf, version:String, asset:yamusic_core::update::Asset }
impl ReadyUpdate {
    fn matches(&self, version:&str, asset:&yamusic_core::update::Asset)->bool {
        self.version == version && self.asset.sha256() == asset.sha256() && self.asset.size() == asset.size()
            && self.asset.name()==asset.name() && self.path.is_file()
    }
}
const UPDATE_APP: yamusic_core::update::AppInfo<'static> = yamusic_core::update::AppInfo {
    name: "volna-expressive", version: env!("CARGO_PKG_VERSION"), repository: yamusic_core::update::REPOSITORY,
};
static UPDATE_FOREGROUND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn update_foreground(active: bool) {
    UPDATE_FOREGROUND.store(active, Relaxed);
    wallpaper::foreground(active);
}

fn run_update_check(weak: &slint::Weak<App>, ticket: yamusic_core::update::Ticket<'static>) {
    if !ticket.valid() { return; }
    let result = yamusic_core::update::check(UPDATE_APP);
    let weak = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if !ticket.valid() { return; }
        let Some(ui) = weak.upgrade() else { return; };
        let p = ui.global::<Prof>();
        if p.get_update_busy() {return;}
        match result {
            Ok(Some(release)) => {
                let skipped=std::fs::read_to_string(skipped_path()).ok().as_deref()==Some(&release.version);
                let show=ticket.manual() || (!skipped && p.get_update().as_str()!=release.version);
                p.set_update_notes(release.notes.clone().into());
                let status = if release.asset.is_some() { "Пакет для этой платформы опубликован (есть SHA-256)" }
                    else { "Нет пакета с SHA-256 для этой платформы" };
                p.set_update_status(status.into());
                p.set_update(release.version.clone().into());
                p.set_update_can_download(release.asset.is_some());
                let ready = release.asset.as_ref().is_some_and(|a| VOLNA_READY.with(|r|
                    r.borrow().as_ref().is_some_and(|r| r.matches(&release.version,a))));
                p.set_update_ready(ready);
                if show && release.asset.is_some() {
                    p.set_update_percent(if ready {100} else {-1});
                    p.set_update_open(true);
                }
                VOLNA_RELEASE.with(|r| *r.borrow_mut() = Some(release));
            }
            Ok(None) => {
                p.set_update_open(false);
                p.set_update("".into());
                p.set_update_can_download(false); p.set_update_ready(false);
                p.set_update_status("Новых стабильных версий нет".into());
                VOLNA_RELEASE.with(|r| *r.borrow_mut() = None);
            }
            Err(e) => p.set_update_status(format!("Не удалось проверить: {e}").into()),
        }
    });
}

fn check_update_now(ui: &App) {
    let Some(ticket) = yamusic_core::update::CHECKS.begin(true) else { return; };
    ui.global::<Prof>().set_update_status("Проверяем GitHub…".into());
    let weak = ui.as_weak();
    std::thread::spawn(move || run_update_check(&weak, ticket));
}

fn download_or_install_update(ui:&App) {
    let p=ui.global::<Prof>();
    if p.get_update_busy() {return;}
    let Some(release) = VOLNA_RELEASE.with(|r|r.borrow().clone()) else{return;};
    #[cfg(target_os = "linux")]
    { sys::open_url(&release.page); return; }
    #[cfg(not(target_os = "linux"))]
    let Some(asset) = release.asset else{sys::open_url(&release.page);return;};
    #[cfg(not(target_os = "linux"))]
    {
    let ready=VOLNA_READY.with(|r|r.borrow().as_ref().filter(|r|r.matches(&release.version,&asset)).cloned());
    p.set_update_open(true);
    p.set_update_busy(true);
    let weak=ui.as_weak();
    if let Some(ready)=ready{
        p.set_update_status("Проверяем подпись и устанавливаем…".into());
        #[cfg(windows)]
        std::thread::spawn(move || {
            let result=if UPDATE_FOREGROUND.load(Relaxed) {
                upgrade::install(&ready.path,&ready.version,ready.asset.sha256(),&release.signature)
            } else {Err("Вернитесь в приложение для установки".into())};
            let _=slint::invoke_from_event_loop(move || {
                let Some(ui)=weak.upgrade() else{return};
                let p=ui.global::<Prof>(); p.set_update_busy(false);
                match result {
                    Ok(())=>{let _=slint::quit_event_loop();}
                    Err(e)=>{p.set_update_status(e.into());p.set_update_ready(false);p.set_update_percent(-1);
                        VOLNA_READY.with(|r|*r.borrow_mut()=None);}
                }
            });
        });
        #[cfg(target_os = "android")]
        std::thread::spawn(move||{
            let abi=if cfg!(target_arch="aarch64"){"arm64-v8a"}else{"x86_64"};
            // Only continue a user-initiated download while the app is visible.
            let code=if UPDATE_FOREGROUND.load(Relaxed){
                sys::open_update_installer(&ready.path,&ready.version,ready.asset.sha256(),ready.asset.size(),abi)
            }else{"background".into()};
            let _=slint::invoke_from_event_loop(move||{
                let Some(ui)=weak.upgrade() else{return;};let p=ui.global::<Prof>(); p.set_update_busy(false);
                let message=match code.as_str(){
                    "installer"=>"Подтвердите обновление в системном установщике Android.",
                    "permission"=>"Разрешите установку из Волны и нажмите «Установить» ещё раз.",
                    "wrong-lineage" | "signature"=>"APK подписан другой линией. Обновление запрещено.",
                    "hash"=>"SHA-256 или путь APK не совпадает. Скачайте его заново.",
                    "version"=>"Имя пакета или версия APK не подходят для обновления.",
                    "abi"=>"APK не подходит для архитектуры устройства.",
                    "background"=>"Вернитесь в приложение и подтвердите установку ещё раз.",
                    _=>"Не удалось открыть системный установщик; ничего не установлено.",
                };
                if code=="hash"{
                    VOLNA_READY.with(|r|*r.borrow_mut()=None);p.set_update_ready(false);
                }
                p.set_update_status(message.into());
            });
        });
    }else{
        p.set_update_percent(0);
        p.set_update_status("Подключаемся к GitHub…".into());
        std::thread::spawn(move||{
            let mut last=0;
            let total=asset.size();
            let result=yamusic_core::update::download_progress(&asset,&yamusic_core::config::cache_dir().join("updates"),|bytes|{
                let percent=((bytes*100/total).min(99)) as i32;
                if percent<=last {return;}
                last=percent;
                let weak=weak.clone();
                let _=slint::invoke_from_event_loop(move || {
                    if let Some(ui)=weak.upgrade(){
                        let p=ui.global::<Prof>();
                        p.set_update_percent(percent);
                        p.set_update_status(format!("Загрузка · {:.1} из {:.1} МБ",bytes as f64/1048576.,total as f64/1048576.).into());
                    }
                });
            });
            let _=slint::invoke_from_event_loop(move||{
                let Some(ui)=weak.upgrade()else{return;};let p=ui.global::<Prof>();p.set_update_busy(false);
                match result{
                    Ok(path)=>{
                        let ready=ReadyUpdate{path,version:release.version,asset};
                        let current=VOLNA_RELEASE.with(|r|r.borrow().as_ref().is_some_and(|r|r.asset.as_ref().is_some_and(|a|ready.matches(&r.version,a))));
                        VOLNA_READY.with(|r|*r.borrow_mut()=if current { Some(ready) } else { None });
                        p.set_update_ready(current);
                        p.set_update_percent(100);
                        p.set_update_status("Загрузка завершена. Файл проверен.".into());
                        if current && p.get_update_open() && UPDATE_FOREGROUND.load(Relaxed) {
                            download_or_install_update(&ui);
                        }
                    }
                    Err(e)=>{p.set_update_percent(-1);p.set_update_status(format!("Загрузка не удалась: {e}").into());}
                }
            });
        });
    }
}
}
fn start_updates(ui: &App) {
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        use std::time::Duration;
        std::thread::sleep(Duration::from_secs(2));
        loop {
            if !UPDATE_FOREGROUND.load(Relaxed) {
                std::thread::sleep(Duration::from_secs(30));
                continue;
            }
            let Some(ticket) = yamusic_core::update::CHECKS.begin(false) else {
                std::thread::sleep(Duration::from_secs(60));
                continue;
            };
            run_update_check(&weak, ticket);
            std::thread::sleep(yamusic_core::update::next_check());
        }
    });
}

/// Настройки из config.json в интерфейс и плеер, кнопки экранов настроек.
pub fn bind(ui: &App, player: &Player) {
    wallpaper::bind(ui);
    let c = Config::load();
    let p = ui.global::<Prof>();
    p.set_kids(!c.allow_explicit);
    p.set_to_end(c.add_to_end);
    p.set_wave_motion(c.android_motion);
    let fps = c.frame_rate_limit.unwrap_or(60).clamp(15, 240);
    p.set_frame_rate_limit(fps);
    i_slint_core::frame_rate::set_limit(fps as u32);
    p.set_cover_motion(c.android_cover_motion);
    p.set_background_response(c.android_background_response.min(100) as i32);
    p.set_crossfade(c.crossfade_secs > 0);
    p.set_download_to_downloads(c.download_dir == "downloads");
    p.set_download_flac(c.download_flac);
    p.set_updates(c.volna_updates_enabled.unwrap_or(true));
    yamusic_core::update::CHECKS.set_enabled(p.get_updates());
    start_updates(ui);
    p.set_eq_on(c.eq_on);
    p.set_eq_preset(c.eq_preset.min(eq::PRESETS.len() - 1) as i32);
    p.set_eq_gains(gains_model(&c.eq_gains));
    let names: Vec<SharedString> = eq::PRESETS.iter().map(|(n, _)| (*n).into()).collect();
    p.set_eq_presets(ModelRc::from(Rc::new(VecModel::from(names))));
    p.set_version(env!("CARGO_PKG_VERSION").into());
    api::ALLOW_EXPLICIT.store(c.allow_explicit, Relaxed);
    api::ADD_TO_END.store(c.add_to_end, Relaxed);
    player.send(Cmd::AllowExplicit(c.allow_explicit));
    player.send(Cmd::Crossfade(c.crossfade()));
    player.eq.set(c.eq_on, c.eq_preamp, &c.eq_gains);

    let weak = ui.as_weak();
    let pl = player.clone();
    p.on_changed(move || {
        let Some(ui) = weak.upgrade() else { return };
        let p = ui.global::<Prof>();
        let mut c = Config::load();
        let allow = !p.get_kids();
        if allow != c.allow_explicit {
            api::ALLOW_EXPLICIT.store(allow, Relaxed);
            pl.send(Cmd::AllowExplicit(allow));
        }
        c.allow_explicit = allow;
        c.download_dir = if p.get_download_to_downloads() { "downloads".into() } else { String::new() };
        c.download_flac = p.get_download_flac();
        c.add_to_end = p.get_to_end();
        c.android_motion = p.get_wave_motion();
        let fps = p.get_frame_rate_limit().clamp(15, 240);
        c.frame_rate_limit = Some(fps);
        i_slint_core::frame_rate::set_limit(fps as u32);
        c.android_cover_motion = p.get_cover_motion();
        c.android_background_response = p.get_background_response().clamp(0,100) as u8;
        let crossfade = if p.get_crossfade() { c.crossfade_len() } else { 0 };
        if crossfade != c.crossfade_secs {
            c.crossfade_secs = crossfade;
            pl.send(Cmd::Crossfade(c.crossfade()));
        }
        api::ADD_TO_END.store(c.add_to_end, Relaxed);
        let enabled = p.get_updates();
        yamusic_core::update::CHECKS.set_enabled(enabled);
        c.volna_updates_enabled = Some(enabled);
        c.save();
        if !enabled {
            p.set_update("".into());
            p.set_update_can_download(false); p.set_update_ready(false);
            p.set_update_status("Автоматическая проверка выключена".into());
            VOLNA_RELEASE.with(|r| *r.borrow_mut() = None);
        }
    });

    let weak = ui.as_weak();
    p.on_less_ai_changed(move || {
        let Some(ui) = weak.upgrade() else { return };
        let on = ui.global::<Prof>().get_less_ai();
        api::LESS_AI.store(on, Relaxed);
        let Some(api) = API.with(|a| a.borrow().clone()) else { return };
        std::thread::spawn(move || {
            if let Err(e) = api.set_account_setting("aiContentReductionEnabled", if on { "true" } else { "false" }) {
                log(format!("меньше ИИ: {e}"));
            }
        });
    });

    let (weak, pl) = (ui.as_weak(), player.clone());
    p.on_eq_changed(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut c = Config::load();
        c.eq_on = ui.global::<Prof>().get_eq_on();
        pl.eq.set(c.eq_on, c.eq_preamp, &c.eq_gains);
        c.save();
    });

    let (weak, pl) = (ui.as_weak(), player.clone());
    p.on_eq_band(move |i, v| {
        let Some(ui) = weak.upgrade() else { return };
        let mut c = Config::load();
        let Some(g) = c.eq_gains.get_mut(i.max(0) as usize) else { return };
        *g = (v * 2.0).round() / 2.0;
        c.eq_preset = 0;
        let p = ui.global::<Prof>();
        p.get_eq_gains().set_row_data(i as usize, *g);
        p.set_eq_preset(0);
        pl.eq.set(c.eq_on, c.eq_preamp, &c.eq_gains);
        c.save();
    });

    let (weak, pl) = (ui.as_weak(), player.clone());
    p.on_eq_pick(move |i| {
        let Some(ui) = weak.upgrade() else { return };
        let i = (i.max(0) as usize).min(eq::PRESETS.len() - 1);
        let mut c = Config::load();
        c.eq_preset = i;
        // «Своя настройка» оставляет то, что накручено руками.
        if i > 0 {
            c.eq_gains = eq::PRESETS[i].1;
        }
        let p = ui.global::<Prof>();
        p.set_eq_preset(i as i32);
        p.set_eq_gains(gains_model(&c.eq_gains));
        pl.eq.set(c.eq_on, c.eq_preamp, &c.eq_gains);
        c.save();
    });

    let weak = ui.as_weak();
    p.on_link(move |id| {
        if id=="skip-update" {
            if let Some(ui)=weak.upgrade(){
                let p=ui.global::<Prof>();
                if p.get_update_busy(){return;}
                let file=skipped_path();
                let _=std::fs::create_dir_all(yamusic_core::config::dir());
                if std::fs::write(file,p.get_update().as_str()).is_ok(){
                    p.set_update_open(false);
                    p.set_update_status("Версия пропущена. Можно установить вручную.".into());
                }else{p.set_update_percent(-1);p.set_update_status("Не удалось сохранить выбор".into());}
            }
            return;
        }
        if id == "download-update" {
            if let Some(ui)=weak.upgrade() { download_or_install_update(&ui); }
            return;
        }
        if id == "check-update" {
            if let Some(ui) = weak.upgrade() { check_update_now(&ui); }
            return;
        }
        let url = match id.as_str() {
            "oauth-help" => "https://www.yandex.ru/dev/id/doc/ru/register-client".into(),
            "music-support" => "https://yandex.ru/support/music/ru/write-to-support".into(),
            "plus" => "https://plus.yandex.ru/my".to_string(),
            "support" => SUPPORT_CHAT.into(),
            "account" => "https://id.yandex.ru/personal".into(),
            "help" => "https://yandex.ru/support/music-app-android/".into(),
            "donate" => "https://pay.cloudtips.ru/p/befb620d".into(),
            "terms" => "https://yandex.ru/legal/music_mobile_agreement/".into(),
            "privacy" => "https://yandex.ru/legal/confidential/".into(),
            "recommendations" => "https://music.yandex.ru/legal/recommendations/ru/#music".into(),
            "components" => env!("CARGO_PKG_REPOSITORY").into(),
            "all-releases" => yamusic_core::update::RELEASES.into(),
            "update" => VOLNA_RELEASE.with(|r| r.borrow().as_ref().map(|r|r.page.clone()))
                .unwrap_or_else(|| yamusic_core::update::RELEASES.into()),
            _ => return,
        };
        if !url.is_empty() {
            sys::open_url(&url);
        }
    });
}

/// Имя, логин, аватар и «Меньше ИИ» вошедшего аккаунта.
pub fn start(ui: &App, api: Arc<Api>) {
    API.with(|a| *a.borrow_mut() = Some(api.clone()));
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let about = api.about();
        let login = api.account().map(|a| a.login).unwrap_or_default();
        let less_ai = api.account_settings().ok().and_then(|v| v.get("aiContentReductionEnabled").and_then(|b| b.as_bool()));
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            let p = ui.global::<Prof>();
            p.set_login(login.into());
            if let Some(on) = less_ai {
                api::LESS_AI.store(on, Relaxed);
                p.set_less_ai(on);
            }
            match about {
                Ok((name, avatar)) => {
                    p.set_name(name.into());
                    if let Some(url) = avatar {
                        let url = url.replace("islands-retina-50", "islands-200");
                        let weak = ui.as_weak();
                        crate::IMAGES.with(|i| {
                            i.get(&url, 160, move |img| {
                                if let Some(ui) = weak.upgrade() {
                                    ui.global::<Prof>().set_avatar(img.clone());
                                }
                            })
                        });
                    }
                }
                Err(e) => log(format!("профиль: {e}")),
            }
        });
    });
}

/// Забыть аккаунт: профиль пустой до следующего входа.
pub fn clear(ui: &App) {
    API.with(|a| *a.borrow_mut() = None);
    let p = ui.global::<Prof>();
    p.set_screen(0);
    p.set_name("".into());
    p.set_login("".into());
    p.set_avatar(Image::default());
}

fn gains_model(g: &[f32; 10]) -> ModelRc<f32> {
    ModelRc::from(Rc::new(VecModel::from(g.to_vec())))
}
