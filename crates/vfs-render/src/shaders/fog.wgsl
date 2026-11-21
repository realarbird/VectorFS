// Low visibility: haze or fog in a layer below a top height, past what the clear atmosphere
// already scatters, with the extinction Koschmieder's law gives the reported visibility
// (3.912 / visibility). Shared by every pass that draws into the frame; it needs `view` declared.
// The layer's light (`fog_light` in lighting.wgsl) fills in what the haze takes away.

const FOG_EARTH_RADIUS_M: f32 = 6371000.0;

/// Metres inside the layer between the eye and p. At distance s along the ray the
/// height above the layer top is (s² + 2*b*s + c) / (2*R).
fn fog_path(p: vec3f) -> f32 {
    let distance = length(p);
    if (distance == 0.0) {
        return 0.0;
    }
    let up = vec3f(view.ecef_to_local[0].z, view.ecef_to_local[1].z, view.ecef_to_local[2].z);
    let b = FOG_EARTH_RADIUS_M * dot(p / distance, up);
    let c = 2.0 * FOG_EARTH_RADIUS_M * (view.fog.z - view.fog.y);
    let discriminant = fma(b, b, -c);
    if (discriminant <= 0.0) {
        return 0.0;
    }
    // Form the root of larger magnitude by addition. The product of the two roots
    // is c, so the near crossing stays accurate even for steep rays near the top.
    let half_chord = sqrt(discriminant);
    let q = -b + select(half_chord, -half_chord, b >= 0.0);
    let other = c / q;
    let entry = max(0.0, min(q, other));
    let exit = min(distance, max(q, other));
    return max(0.0, exit - entry);
}

/// How much of the light leaving the eye-relative point `p` reaches the eye through the haze.
/// A direction to the sky is a point far along it.
fn fog_through(p: vec3f) -> f32 {
    if (view.fog.x <= 0.0) {
        return 1.0;
    }
    return exp(-view.fog.x * fog_path(p));
}
