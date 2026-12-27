# Paper Shaders, native GLES integration

Upstream: https://github.com/paper-design/shaders
Commit: 6a745ab08e96aadab785e52923bab84d41a5f9fe
License: Apache-2.0 (LICENSE, NOTICE copied verbatim)

Original files in this directory (byte-for-byte as fetched):
- packages/shaders/src/shaders/dot-orbit.ts
- packages/shaders/src/shaders/mesh-gradient.ts
- packages/shaders/src/shaders/spiral.ts
- packages/shaders/src/shaders/waves.ts
- packages/shaders/src/shader-utils.ts

The actual GLSL is extracted and compiled into native OpenGL ES3 without
a WebView, by tools/generate_theme_shader.py. Android's wave.frag adds the
native shared uniform header, theme dispatch, UV/spherical placement, and
renames upstream main functions for the single program. Original geometry,
color weighting, orbit, wave and spiral calculations remain in the GLSL.
The host supplies theme-local colors (not anyone else's music palette),
style-specific uniforms, bounded texture size, a 100x100 nearest-filtered
randomizer texture and the optional smoothed in-app RMS envelope.
