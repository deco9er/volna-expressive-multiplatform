//! App-private image import, no broad media permission, no URI/path supplied by the UI.
use crate::{sys, App, Prof};
use jni::objects::{JClass, JObject, JString, JValue};
use jni::JNIEnv;
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::path::PathBuf;
#[path = "wallpaper_image.rs"]
mod wallpaper_image;
use wallpaper_image::{decode,revision,Revision};

fn call<T>(f: impl FnOnce(&mut JNIEnv, JClass, &JObject) -> jni::errors::Result<T>) -> Option<T> {
    sys::with_env(|env, activity| {
        env.with_local_frame(12, |env| {
            let loader=env.call_method(activity,"getClassLoader","()Ljava/lang/ClassLoader;",&[])?.l()?;
            let name=env.new_string("io.github.spolzermod.yamusicrs.WallpaperPicker")?;
            let cls=env.call_method(&loader,"loadClass","(Ljava/lang/String;)Ljava/lang/Class;",&[JValue::Object(&name)])?.l()?;
            f(env,JClass::from(cls),activity)
        })
    })
}
fn launch() -> bool {
    call(|env,c,a| env.call_static_method(c,"launch","(Landroid/app/Activity;)Z",&[a.into()])?.z()).unwrap_or(false)
}
fn reset() -> bool {
    call(|env,c,a| env.call_static_method(c,"reset","(Landroid/content/Context;)Z",&[a.into()])?.z()).unwrap_or(false)
}
/// Recovery and canonical path resolution are performed by Java's AtomicFile.
fn path() -> Option<Option<PathBuf>> {
    let value = call(|env,c,a| {
        let result=env.call_static_method(c,"path","(Landroid/content/Context;)Ljava/lang/String;",&[a.into()])?.l()?;
        let text:String=env.get_string(&JString::from(result))?.into();
        Ok(text)
    })?;
    if value.is_empty() { return Some(None); }
    let p=PathBuf::from(value);
    // Only the private canonical wallpaper location is expected from the bridge.
    if !p.is_absolute() || p.file_name().and_then(|x|x.to_str()) != Some("wallpaper.jpg") { return None; }
    Some(Some(p))
}

#[derive(Default)]
struct State {
    ui: Option<slint::Weak<App>>,
    revision: Option<Revision>,
    generation: u64,
}
thread_local! { static STATE: RefCell<State> = RefCell::new(State::default()); }

pub fn bind(ui:&App) {
    STATE.with(|s|s.borrow_mut().ui=Some(ui.as_weak()));
    let p=ui.global::<Prof>();
    p.on_pick_wallpaper(|| {
        if !launch() { crate::toast("Не удалось открыть выбор обоев"); }
    });
    p.on_reset_wallpaper(|| {
        if reset() { refresh(); }
        else { crate::toast("Не удалось удалить обои"); }
    });
    refresh();
}

/// NativeActivity resumes only after the private chooser has atomically committed
/// the file or canceled; no polling or decoding on unchanged foreground events.
pub fn foreground(active:bool) {
    if active { refresh(); }
}
fn refresh() {
    let Some(selected)=path() else { return };
    let current=selected.and_then(|p|revision(&p).map(|rev|(p,rev)));
    let task=STATE.with(|s| {
        let mut s=s.borrow_mut();
        let ui=s.ui.as_ref()?.upgrade()?;
        let p=ui.global::<Prof>();
        let current_rev=current.as_ref().map(|(_,rev)|*rev);
        if s.revision==current_rev { return None; }
        s.revision=current_rev;
        s.generation=s.generation.wrapping_add(1);
        let generation=s.generation;
        if let Some((path,rev))=current {
            p.set_wallpaper_busy(true);
            Some((ui.as_weak(),path,rev,generation))
        } else {
            p.set_wallpaper_image(Image::default());
            p.set_wallpaper_present(false);
            p.set_wallpaper_busy(false);
            None
        }
    });
    let Some((weak,path,rev,generation))=task else {return;};
    std::thread::spawn(move || {
        let decoded=decode(&path,rev);
        let _=slint::invoke_from_event_loop(move|| {
            if !STATE.with(|s|s.borrow().generation==generation) {return;}
            let Some(ui)=weak.upgrade() else {return;};
            let p=ui.global::<Prof>();
            p.set_wallpaper_busy(false);
            if let Some((pixels,w,h))=decoded {
                let pixels=SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&pixels,w,h);
                p.set_wallpaper_image(Image::from_rgba8(pixels));
                p.set_wallpaper_present(true);
            } else {
                p.set_wallpaper_image(Image::default());
                p.set_wallpaper_present(false);
                crate::toast("Не удалось прочитать обои. Выберите другое изображение.");
            }
        });
    });
}
