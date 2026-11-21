// Temporal anti-aliasing: blends this frame's jittered resolve into a reprojected history of the
// same size. Prepended with view.wgsl and taa_common.wgsl.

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
