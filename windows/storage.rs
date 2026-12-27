use std::fs;
use yamusic_core::config::dir;

fn save(name: &str, value: &str) -> bool {
    fs::create_dir_all(dir()).is_ok() && fs::write(dir().join(name), value).is_ok()
}
pub fn get_theme() -> i32 {
    fs::read_to_string(dir().join("theme")).ok().and_then(|v| v.parse().ok())
        .filter(|v| (0..=14).contains(v)).unwrap_or(14)
}
pub fn set_theme(value: i32) -> bool {
    (0..=14).contains(&value) && save("theme", &value.to_string())
}
pub fn get_particle_background() -> bool {
    fs::read_to_string(dir().join("motion")).as_deref().map_or(true, |v| v != "0")
}
pub fn set_particle_background(value: bool) -> bool {
    save("motion", if value { "1" } else { "0" })
}

pub fn get_volume() -> f32 {
    fs::read_to_string(dir().join("volume")).ok().and_then(|v| v.parse::<f32>().ok())
        .filter(|v| (0.0..=1.0).contains(v)).unwrap_or(1.0)
}
pub fn set_volume(value: f32) {
    save("volume", &value.to_string());
}
