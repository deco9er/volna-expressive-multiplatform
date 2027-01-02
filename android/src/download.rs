//! Скачивание треков в «Музыку» или «Загрузки» устройства с выбором формата (MP3 / FLAC).

use crate::{sys, toast};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use yamusic_core::api::{Api, Track};
use yamusic_core::config::{log, Config};
use yamusic_core::data::save::{save_track, saved_already, Naming};
#[cfg(target_os = "android")]
use yamusic_core::data::save::{file_name_max, track_file_stem};

static BUSY: AtomicBool = AtomicBool::new(false);

/// `folder` пустой — файлы ложатся в корень выбранной папки («Музыка/Яндекс Музыка» или «Загрузки/Volna»).
pub fn start(api: Arc<Api>, folder: &Path, naming: Naming, tracks: Vec<Track>) {
    if tracks.is_empty() {
        return;
    }
    if !sys::storage_permission() {
        toast("Разрешите доступ к файлам и нажмите ещё раз");
        return;
    }
    let cfg = Config::load();
    let use_downloads = cfg.download_dir == "downloads";
    let (base_opt, sub_root, label) = if use_downloads {
        (sys::downloads_dir(), "Volna", "Загрузки/Volna")
    } else {
        (sys::music_dir(), "Яндекс Музыка", "Музыка/Яндекс Музыка")
    };
    let Some(base) = base_opt else {
        toast(if use_downloads { "Не нашлась папка «Загрузки»" } else { "Не нашлась папка «Музыка»" });
        return;
    };
    if BUSY.swap(true, Ordering::SeqCst) {
        toast("Скачивание уже идёт");
        return;
    }
    let folder = folder.to_path_buf();
    let dir = base.join(sub_root).join(&folder);
    // Формат файла задаётся в настройках «Скачивание» (по умолчанию — всегда MP3).
    let flac = cfg.download_flac;
    let total = tracks.len();
    toast(if total == 1 {
        if flac { "Скачиваем трек…".into() } else { "Скачиваем MP3…".into() }
    } else {
        format!("Скачиваем {}", crate::pages::tracks_word(total as u64))
    });
    std::thread::spawn(move || {
        let tmp = sys::cache_base().join("downloads");
        let (mut ok, mut skipped, mut failed) = (0, 0, 0);
        for t in &tracks {
            if is_already_saved(&dir, &folder, t, naming, use_downloads) {
                ok += 1;
                skipped += 1;
                continue;
            }
            match save_track(&api, &tmp, t, naming, flac, concat!("yamusic-rs ", env!("CARGO_PKG_VERSION")), &AtomicBool::new(false))
                .and_then(|file| publish_file(&file, &dir, &folder, t, use_downloads))
            {
                Ok(Some(path)) => {
                    sys::scan_file(&path);
                    ok += 1;
                }
                Ok(None) => {
                    ok += 1;
                }
                Err(e) => {
                    failed += 1;
                    log(format!("скачивание {}: {e}", t.id));
                }
            }
        }
        BUSY.store(false, Ordering::SeqCst);
        toast(match (total, skipped, failed) {
            (1, 1, 0) => format!("Трек уже сохранён в {label}"),
            (1, _, 0) => format!("Сохранено в {label}"),
            (1, _, _) => "Не удалось скачать трек".into(),
            (_, _, 0) => format!("Скачано {ok} из {total}"),
            _ => format!("Скачано {ok} из {total}, не удалось {failed}"),
        });
    });
}

fn is_already_saved(dir: &Path, _folder: &Path, t: &Track, naming: Naming, _use_downloads: bool) -> bool {
    if saved_already(dir, t, naming) {
        return true;
    }
    #[cfg(target_os = "android")]
    {
        let old = file_name_max(&format!("{} — {}", t.artists, t.title), 120);
        let stem = track_file_stem(t, naming);
        let mut candidates = Vec::with_capacity(8);
        for s in [stem, old] {
            for ext in ["mp3", "m4a", "aac", "flac"] {
                candidates.push(format!("{s}.{ext}"));
            }
        }
        return sys::audio_exists_mediastore(_folder, &candidates, _use_downloads);
    }
    #[cfg(not(target_os = "android"))]
    false
}

/// На Android 10+ сохраняет через MediaStore, на старых Android и десктопе — в `dir`.
/// Возвращает `Ok(None)`, если файл уже опубликован через MediaStore (scan_file не нужен).
fn publish_file(file: &Path, dir: &Path, _folder: &Path, _t: &Track, _use_downloads: bool) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "android")]
    {
        match sys::save_audio_mediastore(file, _folder, &_t.title, &_t.artists, &_t.album_title, _use_downloads) {
            Ok(Some(_)) => {
                let _ = std::fs::remove_file(file);
                return Ok(None);
            }
            Ok(None) => {}
            Err(e) => {
                log(format!("MediaStore {}: {e}", _t.id));
                return move_to(file, dir).map(Some).map_err(|_| e);
            }
        }
    }
    move_to(file, dir).map(Some)
}

/// Перенести готовый трек из кэша в папку назначения: создать там .part Android 11+ не даёт.
fn move_to(file: &Path, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let dst = dir.join(file.file_name().ok_or("пустое имя файла")?);
    if std::fs::rename(file, &dst).is_err() {
        std::fs::copy(file, &dst).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(file);
    }
    Ok(dst)
}
