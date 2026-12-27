# Native preview directions from awesome-android-ui
Reviewed layout, navigation, list/pager, image, seek/progress, menu,
animation/parallax and effect categories:
https://github.com/wasabeef/awesome-android-ui

A — Monochrome Dark (Ink): near black #101012, white #F5F5F5, neutral grays.
Native adaptation of documented expanding-stroke ripple pattern:
https://github.com/skyfishjy/android-ripple-background (MIT,
rb_type=strokeRipple, rb_rippleAmount=4, start/stop animation).
Slower eased phase for a music surface; no fake waveform or analysis.

B — Monochrome Light (Paper): paper #F6F6F4, near-black #171717.
Native version of restrained pan and slight zoom with pause/resume:
https://github.com/flavioarfaria/KenBurnsView (Apache-2.0).
One cached actual cover/CC0 photo, no renderer copied.

Both use a stable three-tab navigation and one moving selected indicator
inspired by https://github.com/Droppers/AnimatedBottomBar (MIT),
and clear seek-bar interaction inspired by
https://github.com/AnderWeb/discreteSeekBar (Apache-2.0).
All motion is gated by actual playback, foreground and user's motion switch.
Existing Lucide open SVG icons and real CC0 photos, grayscale conversions
only for bundled preview photographs. Actual streamed artwork is not altered.
No Android/Kotlin widgets or source copied; no generated decorative art.

## Full-screen home revision
The ripple surface now spans the entire first mobile viewport rather than a
hero card; its animated rings use the documented stroked ripple pattern. The
Paper mode pans the existing licensed cover (or bundled CC0 fallback) as a
continuous full-viewport backdrop with a neutral white legibility veil. Only
the My Wave action, account access and persistent player/navigation remain
in the initial viewport. The recommendation shelf, trends, discovery and
history are retained below the first viewport. Scrolling away freezes the
background while leaving the player and data untouched.
