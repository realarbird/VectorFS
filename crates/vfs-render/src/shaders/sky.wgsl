// Full-screen sky: the sky-view LUT plus the sun disk. Prepended with atmosphere.wgsl.

struct View {
    // Clip space to local east-north-up direction, rotation only (eye at the origin).
    clip_to_local: mat4x4f,
    // xyz: sun direction in east-north-up, w: sun illuminance scale.
    sun: vec4f,
    // x: eye height above BOTTOM in km, y: exposure, zw unused.
    eye: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var lut_sampler: sampler;
@group(0) @binding(2) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(3) var sky_view_lut: texture_2d<f32>;
/// Wraps in u, so azimuth is continuous through north.
@group(0) @binding(4) var sky_view_sampler: sampler;

/// The sun subtends 0.53 degrees.
const SUN_COS_RADIUS: f32 = 0.99998918;
/// Sun disk radiance relative to the illuminance scale, chosen so the disk blooms rather than clips.
const SUN_DISK_RADIANCE: f32 = 2.0e4;

struct Varyings {
    @builtin(position) position: vec4f,
    @location(0) clip: vec2f,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Varyings {
    // One triangle that covers the screen.
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.clip = uv * 2.0 - 1.0;
    out.position = vec4f(out.clip, 0.0, 1.0);
    return out;
}

fn sky_view_uv(direction: vec3f, height: f32) -> vec2f {
    let horizon_cos = sqrt(max(0.0, height * height - BOTTOM * BOTTOM)) / height;
    let beta = acos(clamp(horizon_cos, -1.0, 1.0));
    let horizon_zenith = PI - beta;
    let zenith = acos(clamp(direction.z, -1.0, 1.0));
    var v: f32;
    if (zenith < horizon_zenith) {
        let c = sqrt(clamp(1.0 - zenith / horizon_zenith, 0.0, 1.0));
        v = 0.5 * (1.0 - c);
    } else {
        let c = sqrt(clamp((zenith - horizon_zenith) / beta, 0.0, 1.0));
        v = 0.5 * (1.0 + c);
    }
    var azimuth = atan2(direction.x, direction.y);
    if (azimuth < 0.0) {
        azimuth += 2.0 * PI;
    }
    return vec2f(azimuth / (2.0 * PI), v);
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4f {
    // Reversed-Z with an infinite far plane: depth 1 is the near plane, so unproject that.
    let near = view.clip_to_local * vec4f(in.clip, 1.0, 1.0);
    let direction = normalize(near.xyz / near.w);
    let height = BOTTOM + max(view.eye.x, 0.001);
    var colour = textureSampleLevel(sky_view_lut, sky_view_sampler, sky_view_uv(direction, height), 0.0).rgb;

    let sun = normalize(view.sun.xyz);
    let cos_sun = dot(direction, sun);
    let origin = vec3f(0.0, 0.0, height);
    if (cos_sun > SUN_COS_RADIUS && ray_sphere(origin, direction, BOTTOM) < 0.0) {
        // Limb darkening, Neckel and Labs with u = 0.6.
        let edge = clamp((cos_sun - SUN_COS_RADIUS) / (1.0 - SUN_COS_RADIUS), 0.0, 1.0);
        let mu = sqrt(edge);
        let darkening = 1.0 - 0.6 * (1.0 - mu);
        let to_space = textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(height, direction.z), 0.0).rgb;
        colour += to_space * SUN_DISK_RADIANCE * darkening * view.sun.w;
    }
    return vec4f(colour, 1.0);
}
