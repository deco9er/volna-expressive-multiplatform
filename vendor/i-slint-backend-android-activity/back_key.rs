// SPDX-License-Identifier: GPL-3.0-only
//! A legacy Android Back key is actionable only on matching release. No repeats.
use std::cell::Cell;

#[derive(Default)]
pub(crate) struct BackKeyGate(Cell<bool>);

impl BackKeyGate {
    pub(crate) fn down(&self, repeat_count: i32) {
        self.0.set(repeat_count == 0);
    }
    pub(crate) fn up(&self, repeat_count: i32) -> bool {
        self.0.replace(false) && repeat_count == 0
    }
    pub(crate) fn clear(&self) {
        self.0.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_action_for_each_pair() {
        let back = BackKeyGate::default();
        assert!(!back.up(0));
        back.down(0); assert!(back.up(0)); assert!(!back.up(0));
        back.down(0); assert!(back.up(0));
    }
    #[test]
    fn held_key_and_repeated_release_never_navigate() {
        let back = BackKeyGate::default();
        back.down(0); back.down(1); back.down(2); assert!(!back.up(0));
        back.down(0); assert!(!back.up(1)); assert!(!back.up(0));
    }
    #[test]
    fn focus_loss_invalidates_pending_press() {
        let back = BackKeyGate::default();
        back.down(0); back.clear(); assert!(!back.up(0));
        back.down(0); assert!(back.up(0));
    }
}
