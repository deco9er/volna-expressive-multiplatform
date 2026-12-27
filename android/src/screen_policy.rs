//! Foreground/playback gate for FLAG_KEEP_SCREEN_ON, independent of platform bridges.
#[derive(Default)]
pub struct ScreenPolicy {
    pub foreground: bool,
    pub playing: bool,
    applied: Option<bool>,
}

impl ScreenPolicy {
    /// Retry after a bridge failure; avoid redundant Java calls every frame.
    pub fn update(&mut self, apply: impl FnOnce(bool) -> bool) {
        let desired = self.foreground && self.playing;
        if self.applied != Some(desired) && apply(desired) {
            self.applied = Some(desired);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn play_pause_stop_and_background() {
        let mut s = ScreenPolicy::default();
        let mut applied = Vec::new();
        macro_rules! apply { () => { s.update(|x| {applied.push(x); true}) }; }
        apply!();
        s.foreground = true; apply!(); // foreground while stopped
        s.playing = true; apply!();
        apply!(); // no duplicates
        s.foreground = false; apply!();
        s.playing = false; apply!();
        s.playing = true; apply!(); // play while background: remains off
        s.foreground = true; apply!();
        s.playing = false; apply!(); // pause in foreground
        assert_eq!(applied, [false,true,false,true,false]);
    }
    #[test]
    fn retries_bridge_failures() {
        let mut s = ScreenPolicy { foreground:true, playing:true, ..Default::default() };
        s.update(|x| {assert!(x); false});
        s.update(|x| {assert!(x); true});
        s.update(|_| panic!("duplicate after successful bridge"));
    }
}
