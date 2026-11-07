// Temporal anti-aliasing: blends this frame's jittered resolve into a reprojected history.
// Prepended with view.wgsl.
//
// The history is reprojected along the motion of the nearest surface in each 3x3 block, or for the
// sky along the camera's own rotation. It is then clipped to this frame's neighbourhood in YCoCg,
// so it can't carry colours the current frame doesn't support. Both run in a range-compressed
// space (exposed colour over one plus its luma), so one bright pixel can't dominate the blend.

struct Taa {
    // This frame's jitter minus last frame's, NDC; G-buffer motion includes it.
    jitter_delta: vec2f,
    // The current frame's share of the result.
    alpha: f32,
    // 1 when the history is unusable: the first frame, a resize, a camera jump.
    reset: f32,
}

struct Exposure {
    value: f32,
    ev: f32,
    initialised: f32,
    pad: f32,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> taa: Taa;
@group(0) @binding(2) var current_tex: texture_2d<f32>;
@group(0) @binding(3) var history_tex: texture_2d<f32>;
@group(0) @binding(4) var motion_tex: texture_2d<f32>;
@group(0) @binding(5) var depth_tex: texture_depth_2d;
@group(0) @binding(6) var linear_sampler: sampler;
@group(0) @binding(7) var<storage, read> exposure: Exposure;

struct Varyings {
    @builtin(position) position: vec4f,
    @location(0) clip: vec2f,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Varyings {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.clip = uv * 2.0 - 1.0;
    out.position = vec4f(out.clip, 0.0, 1.0);
    return out;
}

const LUMA = vec3f(0.2126, 0.7152, 0.0722);

/// The exposure the post chain last settled on; 1 before it has run.
fn scale() -> f32 {
    return select(1.0, max(exposure.value, 1e-6), exposure.initialised > 0.5);
}

fn compress(c: vec3f) -> vec3f {
    let e = max(c, vec3f(0.0)) * scale();
    return e / (1.0 + dot(e, LUMA));
}

fn expand(t: vec3f) -> vec3f {
    return t / (max(1.0 - dot(t, LUMA), 1e-4) * scale());
}

fn to_ycocg(c: vec3f) -> vec3f {
    return vec3f(
        0.25 * c.r + 0.5 * c.g + 0.25 * c.b,
        0.5 * c.r - 0.5 * c.b,
        -0.25 * c.r + 0.5 * c.g - 0.25 * c.b,
    );
}

fn from_ycocg(c: vec3f) -> vec3f {
    return vec3f(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

/// Pulls `history` towards the centre of the box until it lies inside it.
fn clip_to_box(history: vec3f, centre: vec3f, extent: vec3f) -> vec3f {
    let offset = history - centre;
    let units = abs(offset / max(extent, vec3f(1e-5)));
    let largest = max(units.x, max(units.y, units.z));
    return select(history, centre + offset / largest, largest > 1.0);
}

/// The history at `uv`, Catmull-Rom filtered from nine bilinear taps. Bilinear alone blurs a
/// moving history a little more every frame; the cubic keeps it sharp.
fn sample_history(uv: vec2f) -> vec3f {
    let size = vec2f(textureDimensions(history_tex));
    let position = uv * size;
    let centre = floor(position - 0.5) + 0.5;
    let f = position - centre;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let p0 = (centre - 1.0) / size;
    let p12 = (centre + w2 / w12) / size;
    let p3 = (centre + 2.0) / size;
    var sum = vec3f(0.0);
    sum += textureSampleLevel(history_tex, linear_sampler, vec2f(p0.x, p0.y), 0.0).rgb * w0.x * w0.y;
    sum += textureSampleLevel(history_tex, linear_sampler, vec2f(p12.x, p0.y), 0.0).rgb * w12.x * w0.y;
    sum += textureSampleLevel(history_tex, linear_sampler, vec2f(p3.x, p0.y), 0.0).rgb * w3.x * w0.y;
    sum += textureSampleLevel(history_tex, linear_sampler, vec2f(p0.x, p12.y), 0.0).rgb * w0.x * w12.y;
    sum += textureSampleLevel(history_tex, linear_sampler, vec2f(p12.x, p12.y), 0.0).rgb * w12.x * w12.y;
    sum += textureSampleLevel(history_tex, linear_sampler, vec2f(p3.x, p12.y), 0.0).rgb * w3.x * w12.y;
    sum += textureSampleLevel(history_tex, linear_sampler, vec2f(p0.x, p3.y), 0.0).rgb * w0.x * w3.y;
    sum += textureSampleLevel(history_tex, linear_sampler, vec2f(p12.x, p3.y), 0.0).rgb * w12.x * w3.y;
    sum += textureSampleLevel(history_tex, linear_sampler, vec2f(p3.x, p3.y), 0.0).rgb * w3.x * w3.y;
    // The cubic's lobes can ring below zero at a hard edge.
    return max(sum, vec3f(0.0));
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4f {
    let size = vec2i(textureDimensions(current_tex));
    let coord = vec2i(in.position.xy);
    let current = textureLoad(current_tex, coord, 0).rgb;
    if (taa.reset > 0.5 || any(current != current)) {
        return vec4f(select(current, vec3f(0.0), current != current), 1.0);
    }

    // Neighbourhood moments and the nearest surface (reversed Z: larger is nearer).
    var m1 = vec3f(0.0);
    var m2 = vec3f(0.0);
    var nearest = 0.0;
    var nearest_at = coord;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let p = clamp(coord + vec2i(x, y), vec2i(0), size - 1);
            let c = to_ycocg(compress(textureLoad(current_tex, p, 0).rgb));
            m1 += c;
            m2 += c * c;
            let d = textureLoad(depth_tex, p, 0);
            if (d > nearest) {
                nearest = d;
                nearest_at = p;
            }
        }
    }
    let mean = m1 / 9.0;
    let sigma = sqrt(max(m2 / 9.0 - mean * mean, vec3f(0.0)));

    // Where this pixel was last frame. The sky moves only with the camera's rotation.
    var motion: vec2f;
    if (nearest <= 0.0) {
        let near = view.inv_view_proj * vec4f(in.clip, 1.0, 1.0);
        let before = view.prev_view_proj * vec4f(near.xyz / near.w, 0.0);
        motion = in.clip - before.xy / before.w;
    } else {
        motion = textureLoad(motion_tex, nearest_at, 0).xy;
    }
    motion -= taa.jitter_delta;
    let uv = (vec2f(coord) + 0.5) / vec2f(size);
    let previous_uv = uv - motion * vec2f(0.5, -0.5);
    if (any(previous_uv < vec2f(0.0)) || any(previous_uv > vec2f(1.0)) || any(motion != motion)) {
        return vec4f(current, 1.0);
    }

    let history = to_ycocg(compress(sample_history(previous_uv)));
    let clipped = clip_to_box(history, mean, 1.25 * sigma + vec3f(1e-4));
    let blended = mix(clipped, to_ycocg(compress(current)), taa.alpha);
    let result = expand(max(from_ycocg(blended), vec3f(0.0)));
    return vec4f(select(result, current, any(result != result)), 1.0);
}
