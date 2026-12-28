//! Application frame rate preference shared by native window backends.
use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;

static LIMIT: AtomicU32 = AtomicU32::new(240);

pub fn set_limit(fps: u32) {
    LIMIT.store(fps.clamp(15, 240), Ordering::Relaxed);
}

pub fn interval(display_millihertz: Option<u32>) -> Duration {
    let target = LIMIT.load(Ordering::Relaxed) * 1000;
    let rate = display_millihertz.filter(|rate| *rate > 0).map_or(target, |rate| rate.min(target));
    Duration::from_nanos(1_000_000_000_000_u64.div_ceil(u64::from(rate)))
}
