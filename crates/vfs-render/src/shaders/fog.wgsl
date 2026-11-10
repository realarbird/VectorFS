// Low visibility: haze or fog in a layer below a top height, past what the clear atmosphere
// already scatters, with the extinction Koschmieder's law gives the reported visibility
// (3.912 / visibility). Shared by every pass that draws into the frame; it needs `view` declared.
// The layer's light (`fog_light` in lighting.wgsl) fills in what the haze takes away.

const FOG_EARTH_RADIUS_M: f32 = 6371000.0;

/// Height above the ellipsoid of the eye-relative point `p`, metres.
fn fog_height(p: vec3f) -> f32 {
    let up = vec3f(view.ecef_to_local[0].z, view.ecef_to_local[1].z, view.ecef_to_local[2].z);
    return view.fog.z + dot(p, up) + dot(p, p) / (2.0 * FOG_EARTH_RADIUS_M);
}

/// Metres of the hazy layer along the straight path from the eye to the eye-relative point `p`.
fn fog_path(p: vec3f) -> f32 {
    let d = length(p);
    let top = view.fog.y;
    let there = fog_height(p);
    let low = min(view.fog.z, there);
    let high = max(view.fog.z, there);
    if (low >= top) {
        return 0.0;
    }
    if (high <= top) {
        return d;
    }
    return d * (top - low) / (high - low);
}

/// How much of the light leaving the eye-relative point `p` reaches the eye through the haze.
/// A direction to the sky is a point far along it.
fn fog_through(p: vec3f) -> f32 {
    if (view.fog.x <= 0.0) {
        return 1.0;
    }
    return exp(-view.fog.x * fog_path(p));
}
