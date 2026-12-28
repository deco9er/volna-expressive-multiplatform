//! Offline snapshots of the M3 Expressive screens: no account, network or media.
//! cargo run --example expressive -- <output dir> [folder with 1.jpg..6.jpg covers]
use slint::{ComponentHandle, Image};
use std::{path::{Path, PathBuf}, time::Duration};
#[path = "../../android/src/local_identity.rs"]
mod local_identity;
slint::include_modules!();

// name, theme, width, height, has track, playing, liked, player open
type Shot = (&'static str, i32, f32, f32, bool, bool, bool, bool);
const SHOTS: [Shot; 17] = [
    ("start", 2, 390., 844., false, false, false, false),
    ("home-playing", 2, 390., 844., true, true, true, false),
    ("home-paused", 3, 390., 844., true, false, false, false),
    ("home-light", 7, 390., 844., true, true, false, false),
    ("desktop", 14, 1040., 720., true, true, true, false),
    ("start-desktop", 9, 1040., 720., false, false, false, false),
    ("compact", 4, 720., 400., true, true, false, false),
    ("home-small", 6, 320., 600., true, true, false, false),
    ("home-glass", 8, 390., 844., true, true, true, false),
    // The player stays open from here on.
    ("player-playing", 2, 390., 844., true, true, true, true),
    ("player-light", 7, 390., 844., true, false, false, true),
    ("queue", 7, 390., 844., true, true, false, true),
    ("lyrics-full", 7, 390., 844., true, true, false, true),
    ("actions", 7, 390., 844., true, true, false, true),
    ("lyrics-inline", 7, 390., 844., true, true, false, true),
    ("player-small", 5, 320., 640., true, true, false, true),
    ("player-desktop", 14, 1040., 720., true, true, false, true),
];

// Taps that lead to a screen, the way a listener gets there.
fn taps(name: &str) -> &'static [(f32, f32)] {
    const BACK: (f32, f32) = (28., 76.);
    match name {
        "player-playing" => &[(150., 200.)],
        "queue" => &[(358., 798.)],
        "lyrics-full" => &[BACK, (308., 798.)],
        "actions" => &[BACK, (362., 76.)],
        "lyrics-inline" => &[BACK],
        _ => &[],
    }
}

fn apply(ui: &App, shot: &Shot, covers: &[Image]) {
    let &(name, theme, w, h, track, playing, liked, _) = shot;
    ui.window().set_size(slint::LogicalSize::new(w, h));
    ui.set_expressive_theme(theme);
    let now = ui.global::<Now>();
    now.set_has_track(track);
    let (i, title, artist) = match theme { 7 => (1, "Длинная дорога домой", "Маяк"), 3 | 5 => (2, "Полный вперёд", "Сборная двора"), 14 | 9 => (3, "Внутренний двор", "Лида Орлова"), _ => (0, "Огни моста", "Кварталы") };
    now.set_cover(covers[i].clone());
    now.set_cover_big(covers[i].clone());
    now.set_title(title.into());
    now.set_artists(artist.into());
    now.set_track_revision(title.into());
    now.set_lyrics_mode(name == "lyrics-inline");
    now.set_playing(playing);
    now.set_liked(liked);
}

fn step(ui: slint::Weak<App>, out: PathBuf, covers: Vec<Image>, i: usize) {
    let Some(shot) = SHOTS.get(i) else { slint::quit_event_loop().unwrap(); return };
    apply(&ui.unwrap(), shot, &covers);
    for (n, &(x, y)) in taps(shot.0).iter().enumerate() {
        let ui = ui.clone();
        slint::Timer::single_shot(Duration::from_millis(400 + 450 * n as u64), move || {
            use slint::platform::{PointerEventButton::Left, WindowEvent};
            let (ui, position) = (ui.unwrap(), slint::LogicalPosition::new(x, y));
            ui.window().dispatch_event(WindowEvent::PointerPressed { position, button: Left });
            ui.window().dispatch_event(WindowEvent::PointerReleased { position, button: Left });
        });
    }
    slint::Timer::single_shot(Duration::from_millis(1500), move || {
        let shot = ui.unwrap().window().take_snapshot().unwrap();
        image::save_buffer(out.join(format!("{}.png", SHOTS[i].0)), shot.as_bytes(), shot.width(), shot.height(), image::ColorType::Rgba8).unwrap();
        step(ui, out, covers, i + 1);
    });
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    std::fs::create_dir_all(&out).unwrap();
    let ui = App::new().unwrap();
    ui.set_logged_in(true);
    ui.set_auth_open(false);
    ui.set_icons(local_identity::icons());
    ui.set_particle_background(true);
    ui.set_tab(0);
    ui.global::<Prof>().set_pc(true);
    let now = ui.global::<Now>();
    now.set_icons(local_identity::icons());
    let photos = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/expressive/photos");
    let covers: Vec<Image> = match std::env::args().nth(2) {
        Some(dir) => (1..=6).map(|i| Image::load_from_path(&Path::new(&dir).join(format!("{i}.jpg"))).unwrap()).collect(),
        None => ["evening", "calm", "energy", "discover", "calm", "evening"].iter().map(|n| Image::load_from_path(&photos.join(format!("{n}.jpg"))).unwrap()).collect(),
    };
    // The app requests thumbnails at display size, so the preview does the same.
    let thumb = |i: usize, px: u32| {
        let full = covers[i].to_rgba8().unwrap();
        let full = image::RgbaImage::from_raw(full.width(), full.height(), full.as_bytes().to_vec()).unwrap();
        let small = image::imageops::resize(&full, px, px, image::imageops::FilterType::Lanczos3);
        Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(small.as_raw(), px, px))
    };
    now.set_queue(slint::ModelRc::new(slint::VecModel::from([("Северный ветер", "Кварталы", 4), ("Тише", "Маяк", 5), ("Полный вперёд", "Сборная двора", 2), ("Внутренний двор", "Лида Орлова", 3)].iter().map(|&(t, a, i)| Row { title: t.into(), subtitle: a.into(), cover: thumb(i, 104), explicit: false }).collect::<Vec<_>>())));
    let station = |name: &str, i: usize| WheelCard { name: name.into(), cover: thumb(i, 208), ..Default::default() };
    ui.set_wheel(slint::ModelRc::new(slint::VecModel::from(vec![station("Ночной город", 0), station("Для работы", 3), station("В дорогу", 1), station("Спокойное", 5), station("Бодрое", 2)])));
        now.set_duration_ms(214_000);
    now.set_position_text("1:31".into());
    now.set_duration_text("3:34".into());
    now.set_progress(0.43);
    now.set_volume(0.72);
    now.set_has_lyrics(true);
    now.set_lyrics(slint::ModelRc::new(slint::VecModel::from(["Город гасит этажи", "Мы идём по краю дня", "Мост рисует на воде", "Два рассыпанных огня", "Не спеши меня домой", "Там и так горит окно"].map(slint::SharedString::from).to_vec())));
    now.set_lyric(2);
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(300), move || step(weak, out, covers, 0));
    ui.run().unwrap();
}
