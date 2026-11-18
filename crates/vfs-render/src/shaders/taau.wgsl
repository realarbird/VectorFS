// Temporal upscaling: rebuilds the frame at output size from this frame's jittered resolve at a
// smaller render size and a reprojected history at output size. Prepended with view.wgsl and
// taa_common.wgsl; `current_tex`, `motion_tex` and `depth_tex` are at render size, `history_tex`
// and the target at output size.
//
// Each output pixel gathers the 3x3 render pixels around it, each weighted by how near its
// jittered sample fell to the pixel's centre. The nearest of them says how much this frame knows
// about the pixel: the history's alpha keeps the weight of the samples it has gathered, and a new
// one counts for its share of the total, capped so the history never outweighs `1 / alpha` close
// samples. Over the eight jitter positions every output pixel is sampled closely now and then.

/// Weight of a sample `d` render pixels from the output pixel's centre: a Gaussian close to a
/// Blackman-Harris window over one pixel each way.
fn nearness(d: vec2f) -> f32 {
    return exp(-2.29 * dot(d, d));
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4f {
    let render_size = vec2f(textureDimensions(current_tex));
    let last = vec2i(textureDimensions(current_tex)) - 1;
    let output_size = vec2f(textureDimensions(history_tex));
    let uv = in.position.xy / output_size;
    // This output pixel's centre in render pixels, and how far the jitter moved the image: the
    // sample in render pixel `q` shows the scene at `q + 0.5 - shift`.
    let at = uv * render_size;
    let shift = vec2f(taa.jitter.x, -taa.jitter.y) * 0.5 * render_size;
    let centre = vec2i(floor(at + shift));

    var sum = vec3f(0.0);
    var weights = 0.0;
    var closest = 0.0;
    var m1 = vec3f(0.0);
    var m2 = vec3f(0.0);
    var nearest = 0.0;
    var nearest_at = clamp(centre, vec2i(0), last);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(centre + vec2i(x, y), vec2i(0), last);
            let raw = textureLoad(current_tex, q, 0).rgb;
            let c = to_ycocg(compress(select(raw, vec3f(0.0), raw != raw)));
            let w = nearness((vec2f(centre + vec2i(x, y)) + 0.5 - shift - at) * output_size / render_size);
            sum += c * w;
            weights += w;
            closest = max(closest, w);
            m1 += c;
            m2 += c * c;
            let d = textureLoad(depth_tex, q, 0);
            if (d > nearest) {
                nearest = d;
                nearest_at = q;
            }
        }
    }
    let current = sum / max(weights, 1e-5);
    let spatial = expand(max(from_ycocg(current), vec3f(0.0)));
    if (taa.reset > 0.5) {
        return vec4f(spatial, closest);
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
    let previous_uv = uv - motion * vec2f(0.5, -0.5);
    if (any(previous_uv < vec2f(0.0)) || any(previous_uv > vec2f(1.0)) || any(motion != motion)) {
        return vec4f(spatial, closest);
    }

    let history = to_ycocg(compress(sample_history(previous_uv)));
    let clipped = clip_to_box(history, mean, 1.25 * sigma + vec3f(1e-4));
    let gathered = textureSampleLevel(history_tex, linear_sampler, previous_uv, 0.0).a;
    let total = min(gathered + closest, 1.0 / taa.alpha);
    let blended = mix(clipped, current, closest / max(total, 1e-4));
    let result = expand(max(from_ycocg(blended), vec3f(0.0)));
    if (any(result != result)) {
        return vec4f(spatial, closest);
    }
    return vec4f(result, total);
}
