// Averages the occlusion pass over the 4×4 block its rotation pattern repeats in, skipping
// neighbours at a different depth so occlusion doesn't bleed across silhouettes.

@group(0) @binding(0) var raw_tex: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
// x: near plane in metres.
@group(0) @binding(2) var<uniform> near: vec4f;

struct Varyings {
    @builtin(position) position: vec4f,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Varyings {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.position = vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

/// Distance along the view axis from reversed, infinite-far depth.
fn linear_depth(depth: f32) -> f32 {
    return near.x / max(depth, 1e-12);
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4f {
    let coord = vec2i(in.position.xy);
    let depth = textureLoad(depth_tex, coord, 0);
    if (depth <= 0.0) {
        return vec4f(1.0);
    }
    let z = linear_depth(depth);
    let size = vec2i(textureDimensions(depth_tex));
    var sum = 0.0;
    var total = 0.0;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let at = clamp(coord + vec2i(x, y), vec2i(0), size - 1);
            let sample_depth = textureLoad(depth_tex, at, 0);
            if (sample_depth <= 0.0) {
                continue;
            }
            let weight = max(1.0 - abs(linear_depth(sample_depth) - z) / (0.05 * z), 0.0);
            sum += textureLoad(raw_tex, at, 0).r * weight;
            total += weight;
        }
    }
    return vec4f(clamp(sum / max(total, 1e-6), 0.0, 1.0));
}
