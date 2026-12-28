use crate::{App,Prof};
use slint::{ComponentHandle,Image};
use std::path::PathBuf;
use yamusic_core::config::dir;

fn choose() -> Option<PathBuf> {
    let output = std::process::Command::new("zenity").args([
        "--file-selection", "--title=Выберите обои", "--file-filter=Изображения | *.png *.jpg *.jpeg *.webp",
    ]).output().ok()?;
    if !output.status.success() { return None; }
    let path=String::from_utf8(output.stdout).ok()?;
    Some(PathBuf::from(path.trim_end_matches('\n')))
}
fn load(ui:&App) {
    let p=ui.global::<Prof>();
    let path=dir().join("wallpaper.jpg");
    let image=if path.is_file() {Image::load_from_path(&path).ok()} else {None};
    p.set_wallpaper_present(image.is_some());
    p.set_wallpaper_image(image.unwrap_or_default());
}
pub fn foreground(_:bool) {}
pub fn bind(ui:&App) {
    load(ui);
    let weak=ui.as_weak();
    ui.global::<Prof>().on_pick_wallpaper(move || {
        let Some(path)=choose() else { return };
        let Some(ui)=weak.upgrade() else {return};
        ui.global::<Prof>().set_wallpaper_busy(true);
        let weak=ui.as_weak();
        std::thread::spawn(move || {
            let result=(||->Option<()>{
                if path.metadata().ok()?.len()>32*1024*1024 {return None;}
                let mut reader=image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
                let mut limits=image::Limits::default();
                limits.max_alloc=Some(192*1024*1024);
                limits.max_image_width=Some(10000); limits.max_image_height=Some(10000);
                reader.limits(limits);
                let image=reader.decode().ok()?.thumbnail(1920,1920).to_rgb8();
                std::fs::create_dir_all(dir()).ok()?;
                let temp=dir().join("wallpaper-new.jpg");
                image.save(&temp).ok()?;
                std::fs::rename(temp,dir().join("wallpaper.jpg")).ok()
            })();
            let _=slint::invoke_from_event_loop(move||{
                let Some(ui)=weak.upgrade() else {return};
                ui.global::<Prof>().set_wallpaper_busy(false);
                if result.is_some(){load(&ui)}else{crate::toast("Не удалось открыть изображение")}
            });
        });
    });
    let weak=ui.as_weak();
    ui.global::<Prof>().on_reset_wallpaper(move || {
        let _=std::fs::remove_file(dir().join("wallpaper.jpg"));
        if let Some(ui)=weak.upgrade(){load(&ui)}
    });
}
