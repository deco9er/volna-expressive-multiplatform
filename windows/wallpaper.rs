use crate::{App,Prof};
use slint::{ComponentHandle,Image};
use std::path::PathBuf;
use std::os::windows::ffi::OsStringExt;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use yamusic_core::config::dir;

fn choose() -> Option<PathBuf> {
    let mut file=[0u16;32768];
    let filters:Vec<u16>="Изображения\0*.png;*.jpg;*.jpeg;*.webp\0\0".encode_utf16().collect();
    let mut ofn=OPENFILENAMEW::default();
    ofn.lStructSize=std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter=filters.as_ptr();
    ofn.lpstrFile=file.as_mut_ptr();
    ofn.nMaxFile=file.len() as u32;
    ofn.Flags=OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
    unsafe {
        ofn.hwndOwner=windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow();
        if GetOpenFileNameW(&mut ofn)==0 {return None;}
    }
    Some(std::ffi::OsString::from_wide(&file[..file.iter().position(|u|*u==0)?]).into())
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
