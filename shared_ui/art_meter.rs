//! Android and desktop Slint bridge. Cached small cover and private post-mix tap only.
use slint::{Color, Image};
use std::cell::RefCell;
use std::rc::Rc;
use yamusic_core::audio::output::TAP;
use yamusic_core::data::visual::{cover_tint, LevelMeter};
use super::ArtworkMeter;

#[derive(Default)]
struct UiMeter { active: bool, meter: LevelMeter, pulse: yamusic_core::data::visual::CoverPulse }
impl Drop for UiMeter {
    fn drop(&mut self) { TAP.listen_art(false); }
}

pub(super) fn bind(api: ArtworkMeter<'_>) {
    let state: Rc<RefCell<UiMeter>> = Default::default();
    let sub = state.clone();
    api.on_listen(move |active| {
        let mut s = sub.borrow_mut();
        if s.active == active { return; }
        s.pulse = Default::default();
        if !active {
            // Do not read PCM while entering pause, reduced motion or background.
            s.active = false;
            TAP.listen_art(false);
            s.meter.reset(0);
            return;
        }
        // Forget the previous load's envelope and tail before accepting new frames.
        let (writes, _, _) = TAP.snapshot();
        s.meter.reset(writes);
        s.active = true;
        TAP.listen_art(true);
    });
    let beat = state.clone();
    api.on_read_pulse(move || {
        let mut s = beat.borrow_mut();
        if !s.active { return 0.0; }
        let (bass, wide) = TAP.take_peaks();
        s.pulse.sample(bass, wide)
    });
    api.on_read_level(move || {
        let mut s = state.borrow_mut();
        if !s.active { return 0.0; }
        let (writes, samples, _) = TAP.snapshot();
        s.meter.poll(writes, &samples)
    });
    api.on_read_tint(|img: Image| {
        // App.cover / Now.cover are cached RGBA thumbnails, never the large fullscreen image.
        let tint = img.to_rgba8().and_then(|b| cover_tint(b.as_bytes(),b.width(),b.height()));
        tint.map(|[r,g,b]| Color::from_rgb_u8(r,g,b)).unwrap_or_default()
    });
}
