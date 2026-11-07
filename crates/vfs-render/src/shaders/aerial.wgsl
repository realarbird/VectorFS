// View-dependent atmosphere: the aerial perspective froxel volume and the sky's irradiance on a
// level surface. Prepended with atmosphere.wgsl and view.wgsl.

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var lut_sampler: sampler;
@group(0) @binding(2) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(3) var multiscattering_lut: texture_2d<f32>;
@group(0) @binding(4) var sky_view_lut: texture_2d<f32>;
@group(0) @binding(5) var sky_view_sampler: sampler;

@group(1) @binding(0) var aerial_out: texture_storage_3d<rgba16float, write>;
// [0]: the sky's irradiance on a level surface at the eye; [1]: sunlight reaching the eye.
@group(1) @binding(1) var<storage, read_write> irradiance_out: array<vec4f, 2>;

const AERIAL_STEPS: i32 = 32;
const IRRADIANCE_ZENITH_STEPS: i32 = 16;
const IRRADIANCE_AZIMUTH_STEPS: i32 = 32;

fn eye_height() -> f32 {
    return BOTTOM + max(view.eye.x, 0.001);
}

/// Each froxel holds the light scattered toward the eye along its ray up to its slice distance
/// (rgb) and the mean transmittance over that path (a).
@compute @workgroup_size(4, 4, 4)
fn aerial(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(aerial_out);
    if (any(id >= size)) {
        return;
    }
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size.xy);
    let clip = vec2f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let near = view.inv_view_proj * vec4f(clip, 1.0, 1.0);
    let direction_ecef = normalize(near.xyz / near.w);
    let direction = normalize((view.ecef_to_local * vec4f(direction_ecef, 0.0)).xyz);
    let origin = vec3f(0.0, 0.0, eye_height());
    let sun = normalize(view.sun_local.xyz);
    let cos_sun = dot(direction, sun);
    let rayleigh_p = rayleigh_phase(cos_sun);
    let mie_p = mie_phase(cos_sun);

    let distance = aerial_slice_distance((f32(id.z) + 0.5) / f32(size.z));
    let t_max = min(distance, ray_extent(origin, direction).x);
    var throughput = vec3f(1.0);
    var luminance = vec3f(0.0);
    var t = 0.0;
    for (var i = 0; i < AERIAL_STEPS; i++) {
        // Same quadratic spacing as the sky view, so the two agree where the ground meets the sky.
        let t_next = t_max * pow((f32(i) + 1.0) / f32(AERIAL_STEPS), 2.0);
        let dt = t_next - t;
        let p = origin + direction * (t + 0.3 * dt);
        t = t_next;
        let r = length(p);
        let up = p / r;
        let mu_sun = dot(sun, up);
        let m = medium(r - BOTTOM);
        let step_transmittance = exp(-m.extinction * dt);
        let to_sun = textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(r, mu_sun), 0.0).rgb;
        let shadow = select(1.0, 0.0, ray_sphere(p, sun, BOTTOM) > 0.0);
        let multiple =
            textureSampleLevel(multiscattering_lut, lut_sampler, multiscattering_uv(r, mu_sun), 0.0).rgb;
        let source = (shadow * to_sun * (m.rayleigh * rayleigh_p + m.mie * mie_p)
            + multiple * (m.rayleigh + m.mie)) * view.sun_ecef.w;
        let safe_extinction = max(m.extinction, vec3f(1e-9));
        luminance += throughput * (source - source * step_transmittance) / safe_extinction;
        throughput *= step_transmittance;
    }
    textureStore(aerial_out, id, vec4f(luminance, dot(throughput, vec3f(1.0 / 3.0))));
}

/// Cosine-weighted integral of the sky-view LUT over the upper hemisphere: the sky's irradiance on
/// a level surface at the eye. Lighting scales it for tilted normals.
@compute @workgroup_size(1)
fn irradiance() {
    let height = eye_height();
    var sum = vec3f(0.0);
    let d_zenith = 0.5 * PI / f32(IRRADIANCE_ZENITH_STEPS);
    let d_azimuth = 2.0 * PI / f32(IRRADIANCE_AZIMUTH_STEPS);
    for (var i = 0; i < IRRADIANCE_ZENITH_STEPS; i++) {
        let zenith = (f32(i) + 0.5) * d_zenith;
        let weight = cos(zenith) * sin(zenith) * d_zenith * d_azimuth;
        for (var j = 0; j < IRRADIANCE_AZIMUTH_STEPS; j++) {
            let azimuth = (f32(j) + 0.5) * d_azimuth;
            let direction = vec3f(sin(zenith) * sin(azimuth), sin(zenith) * cos(azimuth), cos(zenith));
            let radiance = textureSampleLevel(sky_view_lut, sky_view_sampler, sky_view_uv(direction, height), 0.0).rgb;
            sum += radiance * weight;
        }
    }
    irradiance_out[0] = vec4f(sum, 1.0);
    // Sunlight at the eye: through the air above it, or none once the planet is in the way.
    let sun = normalize(view.sun_local.xyz);
    let blocked = ray_sphere(vec3f(0.0, 0.0, height), sun, BOTTOM) > 0.0;
    let through = textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(height, sun.z), 0.0).rgb;
    irradiance_out[1] = vec4f(select(through, vec3f(0.0), blocked) * view.sun_ecef.w, 1.0);
}
