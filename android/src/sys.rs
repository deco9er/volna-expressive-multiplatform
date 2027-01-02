//! То, что на Android даёт система: папки приложения, модель телефона, браузер и путь
//! к установленным приложениям. Всё, кроме папок, идёт через JNI.

use jni::objects::{JClass, JObject, JString, JValue};
use jni::JNIEnv;
use slint::android::AndroidApp;
use std::path::PathBuf;
use std::sync::OnceLock;

static APP: OnceLock<AndroidApp> = OnceLock::new();

pub fn init(app: &AndroidApp) {
    let _ = APP.set(app.clone());
}

fn files_dir() -> PathBuf {
    APP.get().and_then(|a| a.internal_data_path()).unwrap_or_else(|| PathBuf::from("/data/local/tmp"))
}

/// Папка настроек: личная папка приложения, другим приложениям её не прочесть.
pub fn config_base() -> PathBuf {
    files_dir()
}

/// `files` и `cache` лежат рядом в папке приложения; cache система чистит сама, когда мало места.
pub fn cache_base() -> PathBuf {
    let files = files_dir();
    files.parent().map(|p| p.join("cache")).unwrap_or(files)
}

/// Частота, на которой микширует выход телефона (`PROPERTY_OUTPUT_SAMPLE_RATE`).
/// На большинстве аппаратов это 48 кГц, не 44,1.
pub fn output_sample_rate() -> Option<u32> {
    let text = with_env(|env, activity| {
        let service = env.new_string("audio")?;
        let manager = env
            .call_method(activity, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&service)])?
            .l()?;
        let key = env.new_string("android.media.property.OUTPUT_SAMPLE_RATE")?;
        let value = env
            .call_method(&manager, "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&key)])?
            .l()?;
        if value.as_raw().is_null() {
            return Ok(String::new());
        }
        java_string(env, value)
    })?;
    let rate = text.trim().parse::<u32>().ok()?;
    (8_000..=384_000).contains(&rate).then_some(rate)
}

/// Открыть адрес в браузере.
pub fn open_url(url: &str) {
    let Some(url) = yamusic_core::api::client::browser_url(url) else { return };
    let ok = with_env(|env, activity| {
        let text = env.new_string(&url)?;
        let uri = env
            .call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&text)])?
            .l()?;
        let action = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;Landroid/net/Uri;)V",
            &[JValue::Object(&action), JValue::Object(&uri)],
        )?;
        const FLAG_ACTIVITY_NEW_TASK: i32 = 0x1000_0000;
        env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(FLAG_ACTIVITY_NEW_TASK)])?;
        env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?;
        Ok(())
    });
    if ok.is_none() {
        yamusic_core::config::log("не удалось открыть браузер");
    }
}

/// Explicit user-code copy. No clipboard contents are read.
pub fn copy_device_code(code:&str)->bool{
    if code.is_empty() || code.len()>64 || !code.is_ascii(){return false;}
    with_env(|env,activity|{
        env.with_local_frame(12,|env|{
            let service=env.new_string("clipboard")?;
            let manager=env.call_method(activity,"getSystemService","(Ljava/lang/String;)Ljava/lang/Object;",&[JValue::Object(&service)])?.l()?;
            let label=env.new_string("Волна: код устройства")?;
            let text=env.new_string(code)?;
            let clip=env.call_static_method("android/content/ClipData","newPlainText",
                "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                &[JValue::Object(&label),JValue::Object(&text)])?.l()?;
            env.call_method(&manager,"setPrimaryClip","(Landroid/content/ClipData;)V",&[JValue::Object(&clip)])?;
            Ok(())
        })
    }).is_some()
}

/// Verify package metadata and signing identity, then let Android display its installer.
pub fn open_update_installer(path:&std::path::Path, version:&str, sha256:&str, size:u64, abi:&str)->String {
    with_env(|env, activity| {
        env.with_local_frame(16, |env| {
            let loader=env.call_method(activity,"getClassLoader","()Ljava/lang/ClassLoader;",&[])?.l()?;
            let name=env.new_string("io.github.spolzermod.yamusicrs.UpdateInstaller")?;
            let cls=env.call_method(&loader,"loadClass","(Ljava/lang/String;)Ljava/lang/Class;",&[JValue::Object(&name)])?.l()?;
            let path=env.new_string(path.to_string_lossy().as_ref())?;
            let version=env.new_string(version)?;let sha=env.new_string(sha256)?;let abi=env.new_string(abi)?;
            let result=env.call_static_method(JClass::from(cls),"open",
                "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;JLjava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(activity),JValue::Object(&path),JValue::Object(&version),JValue::Object(&sha),
                JValue::Long(size as i64),JValue::Object(&abi)])?.l()?;
            java_string(env,result)
        })
    }).unwrap_or_else(||"unavailable".into())
}

/// Отдать ссылку системному «Поделиться».
pub fn share(text: &str) {
    let ok = with_env(|env, activity| {
        let action = env.new_string("android.intent.action.SEND")?;
        let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&action)])?;
        let mime = env.new_string("text/plain")?;
        env.call_method(&intent, "setType", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&mime)])?;
        let key = env.new_string("android.intent.extra.TEXT")?;
        let value = env.new_string(text)?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&key), JValue::Object(&value)],
        )?;
        let chooser = env
            .call_static_method(
                "android/content/Intent",
                "createChooser",
                "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                &[JValue::Object(&intent), JValue::Object(&JObject::null())],
            )?
            .l()?;
        env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&chooser)])?;
        Ok(())
    });
    if ok.is_none() {
        yamusic_core::config::log("не удалось открыть «Поделиться»");
    }
}

/// Общая папка «Музыка» во внешней памяти.
pub fn music_dir() -> Option<PathBuf> {
    with_env(|env, _| {
        let kind = env.get_static_field("android/os/Environment", "DIRECTORY_MUSIC", "Ljava/lang/String;")?.l()?;
        let dir = env
            .call_static_method(
                "android/os/Environment",
                "getExternalStoragePublicDirectory",
                "(Ljava/lang/String;)Ljava/io/File;",
                &[JValue::Object(&kind)],
            )?
            .l()?;
        let path = env.call_method(&dir, "getAbsolutePath", "()Ljava/lang/String;", &[])?.l()?;
        java_string(env, path)
    })
    .map(PathBuf::from)
}

/// Общая папка «Загрузки» во внешней памяти.
pub fn downloads_dir() -> Option<PathBuf> {
    with_env(|env, _| {
        let kind = env.get_static_field("android/os/Environment", "DIRECTORY_DOWNLOADS", "Ljava/lang/String;")?.l()?;
        let dir = env
            .call_static_method(
                "android/os/Environment",
                "getExternalStoragePublicDirectory",
                "(Ljava/lang/String;)Ljava/io/File;",
                &[JValue::Object(&kind)],
            )?
            .l()?;
        let path = env.call_method(&dir, "getAbsolutePath", "()Ljava/lang/String;", &[])?.l()?;
        java_string(env, path)
    })
    .map(PathBuf::from)
}

/// Показать файл в медиатеке, чтобы его сразу видели другие плееры.
pub fn scan_file(path: &std::path::Path) {
    with_env(|env, activity| {
        let path = env.new_string(path.to_string_lossy())?;
        let paths = env.new_object_array(1, "java/lang/String", &path)?;
        let null = JObject::null();
        env.call_static_method(
            "android/media/MediaScannerConnection",
            "scanFile",
            "(Landroid/content/Context;[Ljava/lang/String;[Ljava/lang/String;Landroid/media/MediaScannerConnection$OnScanCompletedListener;)V",
            &[JValue::Object(activity), JValue::Object(&paths), JValue::Object(&null), JValue::Object(&null)],
        )?;
        Ok(())
    });
}

/// Можно ли писать в «Музыку». На Android 10+ MediaStore работает без разрешения; до Android 9 спрашиваем.
pub fn storage_permission() -> bool {
    with_env(|env, activity| {
        let sdk = env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()?;
        if sdk >= 29 {
            return Ok(true);
        }
        let perm = env.new_string("android.permission.WRITE_EXTERNAL_STORAGE")?;
        let granted = env.call_method(activity, "checkSelfPermission", "(Ljava/lang/String;)I", &[JValue::Object(&perm)])?.i()? == 0;
        if !granted {
            let perms = env.new_object_array(1, "java/lang/String", &perm)?;
            env.call_method(activity, "requestPermissions", "([Ljava/lang/String;I)V", &[JValue::Object(&perms), JValue::Int(1)])?;
        }
        Ok(granted)
    })
    .unwrap_or(false)
}

/// Сохранить аудиофайл в Music/Яндекс Музыка или Download/Volna через MediaStore на Android 10+.
/// Ok(None) означает Android < 10 (используется файловый fallback + scan_file).
pub fn save_audio_mediastore(
    file: &std::path::Path,
    subdir: &std::path::Path,
    title: &str,
    artist: &str,
    album: &str,
    use_downloads: bool,
) -> Result<Option<String>, String> {
    let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
        return Err("пустое имя файла".into());
    };
    let subdir_str = subdir.to_string_lossy().replace('\\', "/");
    let res = with_env(|env, activity| {
        env.with_local_frame(16, |env| {
            let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let cls_name = env.new_string("io.github.spolzermod.yamusicrs.MediaSaver")?;
            let cls = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&cls_name)])?.l()?;
            let j_src = env.new_string(file.to_string_lossy().as_ref())?;
            let j_sub = env.new_string(&subdir_str)?;
            let j_name = env.new_string(name)?;
            let j_title = env.new_string(title)?;
            let j_artist = env.new_string(artist)?;
            let j_album = env.new_string(album)?;
            let out = env.call_static_method(
                JClass::from(cls),
                "saveAudio",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Z)Ljava/lang/String;",
                &[
                    JValue::Object(activity),
                    JValue::Object(&j_src),
                    JValue::Object(&j_sub),
                    JValue::Object(&j_name),
                    JValue::Object(&j_title),
                    JValue::Object(&j_artist),
                    JValue::Object(&j_album),
                    JValue::Bool(use_downloads as u8),
                ],
            )?.l()?;
            java_string(env, out)
        })
    }).ok_or_else(|| "JNI MediaSaver недоступен".to_string())?;
    if res == "legacy" {
        Ok(None)
    } else if let Some(dest) = res.strip_prefix("ok:") {
        Ok(Some(dest.to_string()))
    } else if let Some(err) = res.strip_prefix("err:") {
        Err(err.to_string())
    } else {
        Err(format!("неожиданный ответ MediaSaver: {res}"))
    }
}

/// Проверить через MediaStore, есть ли уже один из файлов в выбранной папке.
pub fn audio_exists_mediastore(subdir: &std::path::Path, candidates: &[String], use_downloads: bool) -> bool {
    if candidates.is_empty() {
        return false;
    }
    let subdir_str = subdir.to_string_lossy().replace('\\', "/");
    with_env(|env, activity| {
        let cap = 16i32.saturating_add(i32::try_from(candidates.len()).unwrap_or(16));
        env.with_local_frame(cap, |env| {
            let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let cls_name = env.new_string("io.github.spolzermod.yamusicrs.MediaSaver")?;
            let cls = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&cls_name)])?.l()?;
            let j_sub = env.new_string(&subdir_str)?;
            let arr = env.new_object_array(candidates.len() as i32, "java/lang/String", &JObject::null())?;
            for (i, c) in candidates.iter().enumerate() {
                let s = env.new_string(c)?;
                env.set_object_array_element(&arr, i as i32, s)?;
            }
            let exists = env.call_static_method(
                JClass::from(cls),
                "existsAudio",
                "(Landroid/content/Context;Ljava/lang/String;[Ljava/lang/String;Z)Z",
                &[
                    JValue::Object(activity),
                    JValue::Object(&j_sub),
                    JValue::Object(&arr),
                    JValue::Bool(use_downloads as u8),
                ],
            )?.z()?;
            Ok(exists)
        })
    }).unwrap_or(false)
}

/// Список файлов в Music/Яндекс Музыка через MediaStore (Android 10+).
pub fn list_saved_mediastore() -> Vec<String> {
    with_env(|env, activity| {
        env.with_local_frame(16, |env| {
            let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let cls_name = env.new_string("io.github.spolzermod.yamusicrs.MediaSaver")?;
            let cls = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&cls_name)])?.l()?;
            let obj = env.call_static_method(
                JClass::from(cls),
                "listSaved",
                "(Landroid/content/Context;)[Ljava/lang/String;",
                &[JValue::Object(activity)],
            )?.l()?;
            if obj.as_raw().is_null() {
                return Ok(Vec::new());
            }
            let arr = jni::objects::JObjectArray::from(obj);
            let len = env.get_array_length(&arr)?;
            let mut out = Vec::with_capacity(len.max(0) as usize);
            for i in 0..len {
                let elem = env.get_object_array_element(&arr, i)?;
                if !elem.as_raw().is_null() {
                    if let Ok(s) = java_string(env, elem) {
                        out.push(s);
                    }
                }
            }
            Ok(out)
        })
    }).unwrap_or_default()
}

/// Preserve the task (and playback) rather than destroying NativeActivity.
pub fn background_task() {
    let _ = with_env(|env, activity| {
        env.with_local_frame(8, |env| {
            let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let name = env.new_string("io.github.spolzermod.yamusicrs.SystemBars")?;
            let class = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
            env.call_static_method(JClass::from(class), "backgroundTask", "(Landroid/app/Activity;)V", &[JValue::Object(activity)])?;
            Ok(())
        })
    });
}

/// Request Activity-local screen-on state, without a partial wake lock.
pub fn set_keep_screen_on(keep: bool) -> bool {
    with_env(|env, activity| {
        env.with_local_frame(8, |env| {
            let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let name = env.new_string("io.github.spolzermod.yamusicrs.SystemBars")?;
            let class = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
            env.call_static_method(JClass::from(class), "keepScreenOn", "(Landroid/app/Activity;Z)V", &[JValue::Object(activity), JValue::Bool(keep.into())])?;
            Ok(())
        })
    }).is_some()
}

/// Тёмные значки статус-бара и навигации над светлым экраном (#254).
pub fn set_light_bars(light: bool) {
    with_env(|env, activity| {
        let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        let name = env.new_string("io.github.spolzermod.yamusicrs.SystemBars")?;
        let class = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
        env.call_static_method(JClass::from(class), "setLight", "(Landroid/app/Activity;Z)V", &[JValue::Object(activity), JValue::Bool(light.into())])?;
        Ok(())
    });
}

/// Высота статус-бара в dp.
pub fn status_bar_height() -> Option<f32> {
    with_env(|env, activity| {
        let res = env.call_method(activity, "getResources", "()Landroid/content/res/Resources;", &[])?.l()?;
        let name = env.new_string("status_bar_height")?;
        let kind = env.new_string("dimen")?;
        let package = env.new_string("android")?;
        let id = env
            .call_method(&res, "getIdentifier", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I", &[(&name).into(), (&kind).into(), (&package).into()])?
            .i()?;
        let px = env.call_method(&res, "getDimensionPixelSize", "(I)I", &[id.into()])?.i()?;
        let metrics = env.call_method(&res, "getDisplayMetrics", "()Landroid/util/DisplayMetrics;", &[])?.l()?;
        let density = env.get_field(&metrics, "density", "F")?.f()?;
        Ok(px as f32 / density)
    })
}

fn java_string(env: &mut JNIEnv, obj: JObject) -> jni::errors::Result<String> {
    Ok(env.get_string(&JString::from(obj))?.into())
}

/// Вызов Java из любого потока. Исключение Java гасится и превращается в None.
pub(crate) fn with_env<T>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>) -> Option<T> {
    let app = APP.get()?;
    // SAFETY: указатели на JavaVM и активити живут, пока жив процесс приложения.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }.ok()?;
    let mut env = vm.attach_current_thread_permanently().ok()?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let res = f(&mut env, &activity);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    res.ok()
}

/// Read Android's own Material You tonal roles. No wallpaper bytes, permissions,
/// or account data are used. Called at startup/resume, not per animation frame.
pub fn monet_palette(light:bool)->Option<[slint::Color;8]>{
    with_env(|env,activity|{
        env.with_local_frame(12,|env|{
            let loader=env.call_method(activity,"getClassLoader","()Ljava/lang/ClassLoader;",&[])?.l()?;
            let name=env.new_string("io.github.spolzermod.yamusicrs.SystemBars")?;
            let cls=env.call_method(&loader,"loadClass","(Ljava/lang/String;)Ljava/lang/Class;",&[JValue::Object(&name)])?.l()?;
            let array=env.call_static_method(JClass::from(cls),"monetPalette","(Landroid/app/Activity;Z)[I",&[JValue::Object(activity),JValue::Bool(light as u8)])?.l()?;
            if array.as_raw().is_null(){return Ok(None);}
            let array=jni::objects::JIntArray::from(array);
            if env.get_array_length(&array)? != 8 {return Ok(None);}
            let mut values=[0i32;8];env.get_int_array_region(&array,0,&mut values)?;
            Ok(Some(values.map(|v|slint::Color::from_rgb_u8((v>>16) as u8,(v>>8) as u8,v as u8))))
        })
    }).flatten()
}
