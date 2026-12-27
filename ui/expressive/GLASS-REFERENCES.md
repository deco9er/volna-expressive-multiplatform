# Glass theme: design references and native implementation

Reviewed the user-provided topic:
https://github.com/topics/liquid-glass-ui?o=desc&s=stars

Design references:
- LiquidGlass-Cpp, https://github.com/SilentEaves/LiquidGlass-Cpp (Apache-2.0): capsules, tabs, switches, dialogs and sliders.
- liquidglass, https://github.com/shayann07/liquidglass : examples of directional highlights and touch response, cross-platform renderer.
- GlassStroke, https://github.com/npwitk/GlassStroke : the visual concept of specular rims and optical thickness.

The Slint components are independently authored. No third-party implementation,
shaders, source code, generated imagery, or Apple trademarks/assets are copied.
The theme composes a static app-wide tonal field, translucent native fills,
a thin cool-colored outline, an asymmetric 2px upper specular highlight, a
secondary lower reflection, and a brighter focus/press state. Everything is
rendered by existing Slint primitives. This is intentionally a *glass-inspired
visual material*, not system Liquid Glass, actual backdrop blur, displacement,
or physical refraction. Text/icons are rendered separately at high contrast.
Only the Glass theme enables the extra layers; no continuous motion is added.

## Revision: OpenGlass UI material hierarchy (MIT)

Read and compared the exact project supplied by the user:
https://github.com/moekoelueker/open-glass-ui (commit c5e04fcdd9f3964696ba2ab09f41f10224929006),
its live showcase https://moelueker.com/liquid-glass, and these primary sources:
- docs/THEMING.md and docs/COMPONENTS.md (tonal roles, pill controls)
- docs/ACCESSIBILITY.md and docs/LIMITATIONS.md (reduced motion/transparency and optical scope)
- packages/core/src/materials.ts (clear 0.04, regular 0.24, frosted 0.66)
- packages/recipes/src/liquid.source.css (single directed specular edge rather than a border
  everywhere, e.g. dark edge alpha 0.14; dock, segment and slider recipes).

This revision uses independently implemented Slint primitives and locally
preblurred crops of a bundled CC0 photograph. A regular/frosted lens samples
the same cached owned photo pixels aligned to window geometry; a clear lens
over track artwork uses a transparent coating, not a sampled arbitrary
framebuffer. No third-party source code or shaders are incorporated.
No claim of true physical refraction; no runtime blur or external dependency.
