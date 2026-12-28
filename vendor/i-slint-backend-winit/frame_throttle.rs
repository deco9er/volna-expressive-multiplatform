// Copyright © SixtyFPS GmbH <info@slint.dev>
// SPDX-License-Identifier: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0

use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::Instant;

use i_slint_core::timers::{Timer, TimerMode};

#[cfg(target_vendor = "apple")]
mod apple_display_link;

use crate::winitwindowadapter::{WindowVisibility, WinitWindowAdapter};

pub fn create_frame_throttle(
    window_adapter: Weak<WinitWindowAdapter>,
    _winit_window: &winit::window::Window,
    _is_wayland: bool,
) -> Box<dyn FrameThrottle> {
    // The browser schedules its own redraws through requestAnimationFrame.
    if cfg!(target_arch = "wasm32") {
        WinitBasedFrameThrottle::create()
    } else {
        #[cfg(target_vendor = "apple")]
        if let Some(throttle) =
            apple_display_link::try_create(window_adapter.clone(), _winit_window)
        {
            return throttle;
        }
        TimerBasedFrameThrottle::create(window_adapter)
    }
}

pub trait FrameThrottle {
    fn request_throttled_redraw(&self, winit_window: &winit::window::Window);
}

struct TimerBasedFrameThrottle {
    window_adapter: Weak<WinitWindowAdapter>,
    timer: Timer,
    last_request: Rc<Cell<Option<Instant>>>,
}

impl TimerBasedFrameThrottle {
    fn create(window_adapter: Weak<WinitWindowAdapter>) -> Box<dyn FrameThrottle> {
        Box::new(Self { window_adapter, timer: Timer::default(), last_request: Default::default() })
    }
}

impl FrameThrottle for TimerBasedFrameThrottle {
    fn request_throttled_redraw(&self, winit_window: &winit::window::Window) {
        if self.timer.running() {
            return;
        }
        let refresh = winit_window.current_monitor().and_then(|monitor| monitor.refresh_rate_millihertz());
        let interval = i_slint_core::frame_rate::interval(refresh);
        let now = Instant::now();
        let wait = self.last_request.get().map_or(std::time::Duration::ZERO, |last| interval.saturating_sub(now - last));
        if wait.is_zero() {
            self.last_request.set(Some(now));
            winit_window.request_redraw();
            return;
        }
        let window_adapter = self.window_adapter.clone();
        let last_request = self.last_request.clone();
        self.timer.start(TimerMode::SingleShot, wait, move || {
            let Some(adapter) = window_adapter.upgrade() else { return };
            if adapter.pending_redraw()
                && adapter.visibility() != WindowVisibility::Hidden
                && !adapter.is_minimized_on_screen()
                && let Some(window) = adapter.winit_window()
            {
                last_request.set(Some(Instant::now()));
                window.request_redraw();
            } else {
                adapter.cancel_pending_redraw();
            }
        });
    }
}

struct WinitBasedFrameThrottle;

impl WinitBasedFrameThrottle {
    fn create() -> Box<dyn FrameThrottle> {
        Box::new(Self)
    }
}

impl FrameThrottle for WinitBasedFrameThrottle {
    fn request_throttled_redraw(&self, winit_window: &winit::window::Window) {
        winit_window.request_redraw();
    }
}
