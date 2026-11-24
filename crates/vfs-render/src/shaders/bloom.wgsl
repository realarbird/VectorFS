// Bloom after Jimenez, "Next generation post processing in Call of Duty: Advanced Warfare": a
// 13-tap downsample chain, then a tent-filtered upsample added back up the chain. The first
// downsample weights each tap by 1 / (1 + luma) so single bright pixels cannot flicker.

// exposure.wgsl's settings: limits.w is the frame's pre-exposure (view.wgsl's eye.y).
struct Settings {
    range: vec4f,
    limits: vec4f,
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var<uniform> settings: Settings;

struct Varyings {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Varyings {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.position = vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2f(uv.x, 1.0 - uv.y);
    return out;
}

fn tap(uv: vec2f) -> vec3f {
    return textureSampleLevel(source, linear, uv, 0.0).rgb;
}

/// The firefly weight of `c`, as written pre-exposed: by its luma in the frame's own units.
fn karis(c: vec3f) -> f32 {
    return 1.0 / (1.0 + dot(c, vec3f(0.2126, 0.7152, 0.0722)) / settings.limits.w);
}

fn downsample(uv: vec2f, karis_average: bool) -> vec3f {
    let t = 1.0 / vec2f(textureDimensions(source));
    let a = tap(uv + t * vec2f(-2.0, -2.0));
    let b = tap(uv + t * vec2f(0.0, -2.0));
    let c = tap(uv + t * vec2f(2.0, -2.0));
    let d = tap(uv + t * vec2f(-2.0, 0.0));
    let e = tap(uv);
    let f = tap(uv + t * vec2f(2.0, 0.0));
    let g = tap(uv + t * vec2f(-2.0, 2.0));
    let h = tap(uv + t * vec2f(0.0, 2.0));
    let i = tap(uv + t * vec2f(2.0, 2.0));
    let j = tap(uv + t * vec2f(-1.0, -1.0));
    let k = tap(uv + t * vec2f(1.0, -1.0));
    let l = tap(uv + t * vec2f(-1.0, 1.0));
    let m = tap(uv + t * vec2f(1.0, 1.0));
    if (karis_average) {
        // Five overlapping 2x2 boxes, each weighted against fireflies.
        let g0 = (a + b + d + e) * 0.25;
        let g1 = (b + c + e + f) * 0.25;
        let g2 = (d + e + g + h) * 0.25;
        let g3 = (e + f + h + i) * 0.25;
        let g4 = (j + k + l + m) * 0.25;
        let w0 = karis(g0) * 0.125;
        let w1 = karis(g1) * 0.125;
        let w2 = karis(g2) * 0.125;
        let w3 = karis(g3) * 0.125;
        let w4 = karis(g4) * 0.5;
        return (g0 * w0 + g1 * w1 + g2 * w2 + g3 * w3 + g4 * w4) / (w0 + w1 + w2 + w3 + w4);
    }
    return e * 0.125 + (a + c + g + i) * 0.03125 + (b + d + f + h) * 0.0625 + (j + k + l + m) * 0.125;
}

@fragment
fn fs_first(in: Varyings) -> @location(0) vec4f {
    return vec4f(downsample(in.uv, true), 1.0);
}

@fragment
fn fs_down(in: Varyings) -> @location(0) vec4f {
    return vec4f(downsample(in.uv, false), 1.0);
}

/// Weight of each smaller, wider mip as it is added up the chain. Below 1 keeps the glow close to
/// bright sources, as a clean lens does, instead of a wide haze around the sun.
const RADIUS_FALLOFF: f32 = 0.55;

/// 3x3 tent filter over the smaller mip, added onto the larger one by blending.
@fragment
fn fs_up(in: Varyings) -> @location(0) vec4f {
    let t = 1.0 / vec2f(textureDimensions(source));
    var sum = tap(in.uv) * 4.0;
    sum += (tap(in.uv + vec2f(-t.x, 0.0)) + tap(in.uv + vec2f(t.x, 0.0))
        + tap(in.uv + vec2f(0.0, -t.y)) + tap(in.uv + vec2f(0.0, t.y))) * 2.0;
    sum += tap(in.uv + vec2f(-t.x, -t.y)) + tap(in.uv + vec2f(t.x, -t.y))
        + tap(in.uv + vec2f(-t.x, t.y)) + tap(in.uv + vec2f(t.x, t.y));
    return vec4f(sum / 16.0 * RADIUS_FALLOFF, 1.0);
}
