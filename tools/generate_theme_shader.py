#!/usr/bin/env python3
"""Build native GLES3 shader from vendored Paper Shaders' original GLSL.
Copyright 2026 Paper (Apache-2.0). Changes: native bindings/UV placement,
theme dispatch/presets, remove duplicate uniform declarations; GLSL bodies
and helper functions are used directly under their upstream license.
"""
from pathlib import Path
import re
root=Path(__file__).resolve().parents[1]
src=root/'vendor/paper-shaders'
utils=(src/'shader-utils.ts').read_text()
def util(n):
    return re.search(r'export const '+n+r' = `(.*?)`;',utils,re.S).group(1).strip()
def original(file, fn, uv):
    s=(src/file).read_text()
    s=re.search(r'FragmentShader: string = `(.*?)`;',s,re.S).group(1)
    s=re.sub(r'^\s*(#version[^\n]*|precision[^\n]*;|uniform[^\n]*;|in vec2[^\n]*;|out vec4[^\n]*;)\s*$', '',s,flags=re.M)
    # Template interpolation contains array count references after uniforms; loops use literal upstream bounds.
    s=re.sub(r'\$\{\s*(?:dotOrbitMeta|meshGradientMeta)\.maxColorCount\s*\}',"10",s)
    s=re.sub(r'\$\{\s*(declarePI|rotation2|textureRandomizerR|textureRandomizerGB|proceduralHash21|simplexNoise)\s*\}', '', s)
    s=re.sub(r'\$\{\s*colorBandingFix\s*\}',util('colorBandingFix'),s)
    s=s.replace('void main() {', f'vec4 {fn}(vec2 {uv}) {{').replace('fragColor = vec4(color, opacity);','return vec4(color, opacity);')
    assert '${' not in s and 'void main()' not in s and 'return vec4(color, opacity);' in s, file
    return s.strip()
header="""#version 300 es
// Paper Shaders, Copyright 2026 Paper. Licensed Apache-2.0.
// Generated from vendor/paper-shaders/ exact upstream sources. Changes:
// shared native uniform bindings, native UV placement and theme selection.
precision highp float;
uniform float u_time;
uniform float u_level;
uniform int u_style;
uniform vec2 u_resolution;
uniform float u_scale;
uniform float u_radius;
uniform float u_angle;
uniform sampler2D u_noiseTexture;
uniform vec4 u_colorBack;
uniform vec4 u_colorFront;
uniform vec4 u_colors[10];
uniform float u_colorsCount;
uniform float u_stepsPerColor;
uniform float u_size;
uniform float u_sizeRange;
uniform float u_spreading;
uniform float u_distortion;
uniform float u_swirl;
uniform float u_grainMixer;
uniform float u_grainOverlay;
uniform float u_density;
uniform float u_strokeWidth;
uniform float u_strokeCap;
uniform float u_strokeTaper;
uniform float u_noise;
uniform float u_noiseFrequency;
uniform float u_softness;
uniform float u_shape;
uniform float u_frequency;
uniform float u_amplitude;
uniform float u_spacing;
uniform float u_proportion;
out vec4 fragColor;
"""
helpers='\n\n'.join(util(n) for n in ('declarePI','rotation2','textureRandomizerR','textureRandomizerGB','proceduralHash21','simplexNoise'))
body='\n\n'.join(original(f,n,u) for f,n,u in (
    ('dot-orbit.ts','paperDotOrbit','v_patternUV'),
    ('mesh-gradient.ts','paperMeshGradient','v_objectUV'),
    ('spiral.ts','paperSpiral','v_patternUV'),
    ('waves.ts','paperWaves','v_patternUV'),
))
dispatcher="""
// Native theme placement: keep background neutral, no track-mood colors.
// Map dot-orbit to a spherical surface, with a soft silhouette and depth fade.
vec4 orb(vec2 p) {
    vec2 q = rotate(p, u_angle);
    float radius = max(.15, u_radius * (1. + .075*u_level));
    vec2 surface = q / radius;
    float rr = length(surface);
    vec2 sphereUV = asin(clamp(surface, vec2(-.997),vec2(.997))) * u_scale;
    sphereUV.x += .20 * sin(u_time * .11);
    vec4 dots = paperDotOrbit(sphereUV);
    float silhouette = 1. - smoothstep(.83,1.02,rr);
    float depth = .60 + .40 * sqrt(max(0.,1. - rr*rr));
    return mix(u_colorBack, dots, silhouette * depth);
}
void main() {
    vec2 uv = gl_FragCoord.xy / max(vec2(1.),u_resolution);
    vec2 ratio = u_resolution / max(1.,min(u_resolution.x,u_resolution.y));
    vec2 p = (uv-.5)*ratio*2.;
    vec2 pattern = rotate(p,u_angle);
    vec4 field = u_colorBack;
    if (u_style == 0) {
        field = orb(p);
    } else if (u_style == 1) {
        field = paperSpiral(pattern*u_scale);
    } else if (u_style == 2) {
        field = paperMeshGradient(pattern*.36*u_scale);
    } else if (u_style == 3) {
        vec2 shift = vec2(.15*sin(.3*u_time), .18*sin(.2*u_time));
        field = paperWaves(pattern*u_scale + shift);
    } else {
        field = mix(paperMeshGradient(pattern*.44),orb(p),.30);
    }
    // Fade softly at screen edges and keep controls readable even on light themes.
    float edge = 1. - .35*smoothstep(.35,1.05,max(abs(uv.x-.5)*2.,abs(uv.y-.5)*2.));
    fragColor = vec4(mix(u_colorBack.rgb,clamp(field.rgb,0.,1.),edge),1.);
}
"""
(root/'android/src/wave.frag').write_text(header+'\n'+helpers+'\n\n'+body+'\n\n'+dispatcher,encoding='utf-8')
