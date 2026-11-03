// Compute passes that fill the atmosphere LUTs. Prepended with atmosphere.wgsl.

struct Sky {
    // Local east-north-up frame: x east, y north, z up. w of sun is the sun illuminance scale.
    sun: vec4f,
    // x: eye height above BOTTOM in km, y: exposure, z: frame index, w unused.
    eye: vec4f,
}

@group(0) @binding(0) var<uniform> sky: Sky;
@group(0) @binding(1) var lut_sampler: sampler;
@group(0) @binding(2) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(3) var multiscattering_lut: texture_2d<f32>;

@group(1) @binding(0) var output: texture_storage_2d<rgba16float, write>;

const TRANSMITTANCE_STEPS: i32 = 40;
const MULTISCATTERING_STEPS: i32 = 20;
const MULTISCATTERING_DIRECTIONS: i32 = 8;
const SKY_VIEW_STEPS: i32 = 32;

fn sample_transmittance(r: f32, mu: f32) -> vec3f {
    return textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(r, mu), 0.0).rgb;
}

fn sample_multiscattering(r: f32, mu_sun: f32) -> vec3f {
    return textureSampleLevel(multiscattering_lut, lut_sampler, multiscattering_uv(r, mu_sun), 0.0).rgb;
}

/// Distance to where the ray leaves the atmosphere or meets the ground, and whether it met the ground.
fn ray_extent(origin: vec3f, direction: vec3f) -> vec2f {
    let ground = ray_sphere(origin, direction, BOTTOM);
    if (ground > 0.0) {
        return vec2f(ground, 1.0);
    }
    return vec2f(max(ray_sphere(origin, direction, TOP), 0.0), 0.0);
}

@compute @workgroup_size(8, 8)
fn transmittance(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(output);
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
    let r_mu = transmittance_r_mu(uv);
    let origin = vec3f(0.0, 0.0, r_mu.x);
    let direction = vec3f(sqrt(max(0.0, 1.0 - r_mu.y * r_mu.y)), 0.0, r_mu.y);
    let to_top = max(ray_sphere(origin, direction, TOP), 0.0);
    let dt = to_top / f32(TRANSMITTANCE_STEPS);
    var depth = vec3f(0.0);
    for (var i = 0; i < TRANSMITTANCE_STEPS; i++) {
        let p = origin + direction * ((f32(i) + 0.5) * dt);
        depth += medium(length(p) - BOTTOM).extinction * dt;
    }
    textureStore(output, id.xy, vec4f(exp(-depth), 1.0));
}

/// Second-order scattering with an isotropic phase, summed over the sphere, then extended to all
/// orders as the geometric series L2 / (1 - f_ms) from Hillaire section 5.5.
@compute @workgroup_size(8, 8)
fn multiscattering(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(output);
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
    let mu_sun = uv.x * 2.0 - 1.0;
    let r = BOTTOM + uv.y * (TOP - BOTTOM);
    let origin = vec3f(0.0, 0.0, r);
    let sun = vec3f(sqrt(max(0.0, 1.0 - mu_sun * mu_sun)), 0.0, mu_sun);
    let isotropic = 1.0 / (4.0 * PI);

    var second_order = vec3f(0.0);
    var transfer = vec3f(0.0);
    for (var row = 0; row < MULTISCATTERING_DIRECTIONS; row++) {
        for (var column = 0; column < MULTISCATTERING_DIRECTIONS; column++) {
            // Stratified directions with equal solid angle.
            let u = (f32(column) + 0.5) / f32(MULTISCATTERING_DIRECTIONS);
            let v = (f32(row) + 0.5) / f32(MULTISCATTERING_DIRECTIONS);
            let cos_theta = 1.0 - 2.0 * v;
            let sin_theta = sqrt(max(0.0, 1.0 - cos_theta * cos_theta));
            let phi = 2.0 * PI * u;
            let direction = vec3f(sin_theta * cos(phi), sin_theta * sin(phi), cos_theta);

            let extent = ray_extent(origin, direction);
            let dt = extent.x / f32(MULTISCATTERING_STEPS);
            var throughput = vec3f(1.0);
            var luminance = vec3f(0.0);
            var scattered = vec3f(0.0);
            for (var i = 0; i < MULTISCATTERING_STEPS; i++) {
                let p = origin + direction * ((f32(i) + 0.5) * dt);
                let height = length(p);
                let m = medium(height - BOTTOM);
                let scattering = m.rayleigh + m.mie;
                let step_transmittance = exp(-m.extinction * dt);
                let up = p / height;
                let to_sun = sample_transmittance(height, dot(sun, up));
                let shadow = select(1.0, 0.0, ray_sphere(p, sun, BOTTOM) > 0.0);
                let source = shadow * to_sun * scattering * isotropic;
                let safe_extinction = max(m.extinction, vec3f(1e-9));
                luminance += throughput * (source - source * step_transmittance) / safe_extinction;
                scattered += throughput * (scattering - scattering * step_transmittance) / safe_extinction;
                throughput *= step_transmittance;
            }
            if (extent.y > 0.5) {
                let p = origin + direction * extent.x;
                let up = normalize(p);
                let to_sun = sample_transmittance(length(p), dot(sun, up));
                luminance += throughput * to_sun * max(dot(up, sun), 0.0) * GROUND_ALBEDO / PI;
            }
            second_order += luminance;
            transfer += scattered;
        }
    }
    let count = f32(MULTISCATTERING_DIRECTIONS * MULTISCATTERING_DIRECTIONS);
    let l2 = second_order / count;
    // Both sums carry the 4 pi / N solid angle weight and the 1 / (4 pi) phase, which cancel to 1 / N.
    let f_ms = transfer / count;
    textureStore(output, id.xy, vec4f(l2 / (1.0 - min(f_ms, vec3f(0.999))), 1.0));
}

/// Maps a sky-view LUT row to a view zenith angle, packing rows densely near the horizon where
/// the sky changes fastest.
fn sky_view_zenith(v: f32, height: f32) -> f32 {
    let horizon_cos = sqrt(max(0.0, height * height - BOTTOM * BOTTOM)) / height;
    let beta = acos(clamp(horizon_cos, -1.0, 1.0));
    let horizon_zenith = PI - beta;
    if (v < 0.5) {
        let c = 1.0 - 2.0 * v;
        return horizon_zenith * (1.0 - c * c);
    }
    let c = 2.0 * v - 1.0;
    return horizon_zenith + beta * c * c;
}

@compute @workgroup_size(8, 8)
fn sky_view(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(output);
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size);
    let height = BOTTOM + max(sky.eye.x, 0.001);
    let origin = vec3f(0.0, 0.0, height);
    let zenith = sky_view_zenith(uv.y, height);
    let azimuth = uv.x * 2.0 * PI;
    let direction = vec3f(sin(zenith) * sin(azimuth), sin(zenith) * cos(azimuth), cos(zenith));
    let sun = normalize(sky.sun.xyz);
    let cos_sun = dot(direction, sun);
    let rayleigh_p = rayleigh_phase(cos_sun);
    let mie_p = mie_phase(cos_sun);

    let extent = ray_extent(origin, direction);
    var t_max = extent.x;
    if (t_max <= 0.0) {
        textureStore(output, id.xy, vec4f(0.0, 0.0, 0.0, 1.0));
        return;
    }
    var throughput = vec3f(1.0);
    var luminance = vec3f(0.0);
    var t = 0.0;
    for (var i = 0; i < SKY_VIEW_STEPS; i++) {
        // Quadratic spacing puts more samples near the eye, where density is highest.
        let t_next = t_max * pow((f32(i) + 1.0) / f32(SKY_VIEW_STEPS), 2.0);
        let dt = t_next - t;
        let p = origin + direction * (t + 0.3 * dt);
        t = t_next;
        let r = length(p);
        let up = p / r;
        let mu_sun = dot(sun, up);
        let m = medium(r - BOTTOM);
        let step_transmittance = exp(-m.extinction * dt);
        let to_sun = sample_transmittance(r, mu_sun);
        let shadow = select(1.0, 0.0, ray_sphere(p, sun, BOTTOM) > 0.0);
        let single = shadow * to_sun * (m.rayleigh * rayleigh_p + m.mie * mie_p);
        let multiple = sample_multiscattering(r, mu_sun) * (m.rayleigh + m.mie);
        let source = (single + multiple) * sky.sun.w;
        let safe_extinction = max(m.extinction, vec3f(1e-9));
        luminance += throughput * (source - source * step_transmittance) / safe_extinction;
        throughput *= step_transmittance;
    }
    textureStore(output, id.xy, vec4f(luminance, 1.0));
}
