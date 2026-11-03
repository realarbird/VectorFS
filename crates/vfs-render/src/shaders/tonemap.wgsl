// HDR to display. AgX keeps bright saturated colours from skewing hue the way ACES does, which
// matters for sunsets. Fit after Wrensch's minimal AgX; the display target is an sRGB format, so
// the hardware applies the transfer function and this pass outputs linear values.

struct Tonemap {
    // x: bloom strength (fraction of the final colour taken from the bloom chain), yzw unused.
    settings: vec4f,
}

struct Exposure {
    value: f32,
    ev: f32,
    initialised: f32,
    pad: f32,
}

@group(0) @binding(0) var<uniform> tonemap: Tonemap;
@group(0) @binding(1) var hdr: texture_2d<f32>;
@group(0) @binding(2) var bloom: texture_2d<f32>;
@group(0) @binding(3) var linear: sampler;
@group(0) @binding(4) var<storage, read> exposure: Exposure;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn agx_contrast(x: vec3f) -> vec3f {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

/// AgX's look stage (ASC CDL power and saturation). Base AgX greys out a clear daytime sky;
/// these sit between the base look and the published "punchy" one (1.35, 1.4).
const LOOK_POWER: f32 = 1.2;
const LOOK_SATURATION: f32 = 1.25;

fn agx_look(v: vec3f) -> vec3f {
    let luma = dot(v, vec3f(0.2126, 0.7152, 0.0722));
    let graded = pow(max(v, vec3f(0.0)), vec3f(LOOK_POWER));
    return luma + LOOK_SATURATION * (graded - luma);
}

fn agx(colour: vec3f) -> vec3f {
    let inset = mat3x3f(
        0.842479062253094, 0.0423282422610123, 0.0423756549057051,
        0.0784335999999992, 0.878468636469772, 0.0784336,
        0.0792237451477643, 0.0791661274605434, 0.879142973793104,
    );
    let outset = mat3x3f(
        1.19687900512017, -0.0528968517574562, -0.0529716355144438,
        -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
        -0.0990297440797205, -0.0989611768448433, 1.15107367264116,
    );
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    var v = inset * max(colour, vec3f(1e-10));
    v = clamp(log2(v), vec3f(min_ev), vec3f(max_ev));
    v = (v - min_ev) / (max_ev - min_ev);
    v = agx_contrast(v);
    v = agx_look(v);
    v = outset * v;
    // The curve above outputs display-encoded values; return to linear for the sRGB target.
    return pow(max(v, vec3f(0.0)), vec3f(2.2));
}

/// Triangular noise of one 8-bit step, applied in display space, hides banding in sky gradients.
fn dither(linear_colour: vec3f, pixel: vec2f) -> vec3f {
    let a = fract(sin(dot(pixel, vec2f(12.9898, 78.233))) * 43758.5453);
    let b = fract(sin(dot(pixel, vec2f(39.3468, 11.135))) * 24634.6345);
    let display = pow(linear_colour, vec3f(1.0 / 2.2)) + (a - b) / 255.0;
    return pow(max(display, vec3f(0.0)), vec3f(2.2));
}

@fragment
fn fs_main(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let scene = textureLoad(hdr, vec2i(position.xy), 0).rgb;
    let uv = position.xy / vec2f(textureDimensions(hdr));
    let glow = textureSampleLevel(bloom, linear, uv, 0.0).rgb;
    let colour = mix(scene, glow, tonemap.settings.x) * exposure.value;
    return vec4f(dither(agx(colour), position.xy), 1.0);
}
