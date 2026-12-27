// Render the same page offline, without requesting an account or media.
use slint::{ComponentHandle, ModelRc};
#[path="../../android/src/local_identity.rs"]
mod local_identity;
slint::include_modules!();
fn main() {
    let ui = App::new().unwrap();
    ui.set_logged_in(true);
    let mode=std::env::args().nth(1).unwrap_or_default();
    let (w,h) = match mode.as_str() {
        "desktop" | "volume" => (1040.,720.), "compact" => (720.,400.), "large" => (1440.,900.),
        _ => (390.,740.)
    };
    ui.window().set_size(slint::LogicalSize::new(w,h));
    ui.set_icons(local_identity::icons());
    ui.global::<Now>().set_icons(local_identity::icons());
    ui.set_expressive_theme(if mode=="home" {7} else {14});
    ui.set_particle_background(true);
    ui.set_tab(3);
    ui.global::<Prof>().set_pc(true);
    ui.global::<Pages>().set_page(PPage {
        title: "Мне нравится".into(),
        blocks: ModelRc::from([PBlock {
            kind: 18, subtitle: "24 трека · 1 ч 22 мин 03 с".into(), ..Default::default()
        }]),
        ..Default::default()
    });
    if matches!(mode.as_str(), "home" | "queue" | "desktop" | "volume" | "compact" | "large" | "settings") {
        ui.set_tab(0);
        let now=ui.global::<Now>();
        now.set_has_track(true);
        now.set_volume(0.65);
        now.set_queue(ModelRc::from(std::rc::Rc::new(slint::VecModel::from((1..=16).map(|i|Row {title:format!("Трек {i}").into(),subtitle:"Исполнитель".into(),..Default::default()}).collect::<Vec<_>>()))));
        let click=|ms,x,y| {
            let weak=ui.as_weak();
            slint::Timer::single_shot(std::time::Duration::from_millis(ms),move || {
                use slint::platform::{WindowEvent,PointerEventButton};
                let app=weak.unwrap();
                let position=slint::LogicalPosition::new(x,y);
                let button=PointerEventButton::Left;
                app.window().dispatch_event(WindowEvent::PointerPressed{position,button});
                app.window().dispatch_event(WindowEvent::PointerReleased{position,button});
            });
        };
        if mode=="queue" {
            click(300,190.,320.);
            click(950,335.,640.);
            let weak=ui.as_weak();
            slint::Timer::single_shot(std::time::Duration::from_millis(1450),move || {
                weak.unwrap().window().dispatch_event(slint::platform::WindowEvent::PointerScrolled{position:slint::LogicalPosition::new(162.,424.),delta_x:0.,delta_y:-235.});
            });
        }
        if mode=="settings" { click(300,34.,36.); }
        if w>=680. { click(300,w/2.,h*0.42); }
        if mode=="volume" {
            let weak=ui.as_weak();
            now.on_volume_adjust(move |value,commit| {
                weak.unwrap().global::<Now>().set_volume(value);
                if commit { println!("Volume committed: {}",value); }
            });
            click(950,685.,493.);
        }
        now.set_position_text("0:24".into());
        now.set_duration_text("4:15".into());
        now.set_progress(0.094);
        now.set_playing(true);
        now.set_title("Новая песня".into());
        now.set_artists("Исполнитель".into());
        now.set_cover(slint::Image::load_from_path(std::path::Path::new("Volna-Monet/icons/app.svg")).unwrap());
    } else {
        if mode=="search" {
            ui.global::<Pages>().set_page(PPage {search:true,root:true,..Default::default()});
        }
        ui.global::<Pages>().set_shown(true);
    }
    if mode=="update" || mode=="progress" {
        let p=ui.global::<Prof>();
        p.set_update_open(true);
        p.set_update("1.2.26".into());
        p.set_update_notes("Что добавлено\n• Проверка обновлений при запуске.\n• Пропуск отдельных версий.\n\nЧто изменено\n• Во время загрузки видны проценты и размер файла.".into());
        p.set_update_status("Обновление доступно для этого устройства.".into());
        if mode=="progress" {
            p.set_update_busy(true);
            p.set_update_status("Загрузка · 8,4 из 12,5 МБ".into());
            p.set_update_percent(67);
        }
    }
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(if mode=="volume" {1300} else if mode=="queue" {1950} else {850}), move || {
        if mode=="search" {assert!(weak.unwrap().get_wave_moving());}
        if mode=="volume" {
            let actual=weak.unwrap().global::<Now>().get_volume();
            assert!((actual-0.25).abs()<0.03,"volume was {actual}");
        }
        let shot = weak.unwrap().window().take_snapshot().unwrap();
        image::save_buffer("likes.png", shot.as_bytes(), shot.width(), shot.height(), image::ColorType::Rgba8).unwrap();
        slint::quit_event_loop().unwrap();
    });
    ui.run().unwrap();
}
