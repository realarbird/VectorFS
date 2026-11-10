// Runways: the asphalt and its paint into the G-buffer, and their lights over the lit frame.
// Prepended with view.wgsl and forward.wgsl.

struct Airport {
    // xyz: the airport's anchor relative to the eye, metres; w: radians per pixel vertically.
    offset: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> airport: Airport;

struct SurfaceIn {
    @location(0) position: vec3f,
    @location(1) paint: f32,
    @location(2) normal: vec3f,
}

struct SurfaceOut {
    @builtin(position) clip: vec4f,
    @location(0) local: vec3f,
    @location(1) paint: f32,
    @location(2) normal: vec3f,
    @location(3) current: vec4f,
    @location(4) previous: vec4f,
}

struct GBuffer {
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}

@vertex
fn vs_surface(v: SurfaceIn) -> SurfaceOut {
    let world = v.position + airport.offset.xyz;
    var out: SurfaceOut;
    out.clip = view.view_proj * vec4f(world, 1.0);
    out.local = v.position;
    out.paint = v.paint;
    out.normal = v.normal;
    out.current = out.clip;
    out.previous = view.prev_view_proj * vec4f(world, 1.0);
    return out;
}

// Wet asphalt reflects roughly half the light it does dry, since water filling its pores sends
// more light into it; sealed paint darkens less. Water also fills the grain, leaving the surface
// smooth but not a mirror, as rain keeps rippling it. Estimates of the right order, not measured.
const WET_ASPHALT_DARKENING: f32 = 0.55;
const WET_PAINT_DARKENING: f32 = 0.85;
const WET_ROUGHNESS: f32 = 0.2;

fn hash(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

@fragment
fn fs_surface(in: SurfaceOut) -> GBuffer {
    // Asphalt grain from the anchor-relative position, so it stays put as the eye moves.
    let cell = floor(in.local.xy * 3.0 + in.local.z * 1.7);
    let grain = hash(cell) - 0.5;
    let asphalt = vec3f(0.095, 0.095, 0.1) * (1.0 + 0.25 * grain);
    // `paint` is 0 for bare asphalt, 1 for white runway paint and 2 for yellow taxiway paint.
    // Yellow is an estimate of FAA taxiway yellow's reflectance, not a measured value.
    let white = vec3f(0.78, 0.78, 0.76);
    let yellow = vec3f(0.72, 0.52, 0.07);
    let paint = select(white, yellow, in.paint > 1.5) * (1.0 + 0.06 * grain);
    let painted = min(in.paint, 1.0);
    // Wet pavement: water darkens porous asphalt more than sealed paint, fills the texture so the
    // surface turns smooth, and mirrors the sky and sun (`detail.y`; 0 when dry, which leaves
    // every value as it was).
    let wet = clamp(view.detail.y, 0.0, 1.0);
    let darkened = mix(1.0, mix(WET_ASPHALT_DARKENING, WET_PAINT_DARKENING, painted), wet);
    var out: GBuffer;
    out.albedo = vec4f(mix(asphalt, paint, painted) * darkened, 1.0);
    out.normal = vec4f(normalize(in.normal), mix(mix(0.85, 0.6, painted), WET_ROUGHNESS, wet));
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    out.emissive = vec4f(0.0, 0.0, 0.0, wet);
    return out;
}

struct LightIn {
    @location(0) centre: vec3f,
    // The lens diameter, metres.
    @location(1) size: f32,
    // The colour filter.
    @location(2) colour: vec3f,
    // The lamp's intensity, frame units (candela over NITS_PER_UNIT).
    @location(3) intensity: f32,
    // How far it is pulled towards the eye, in pixel footprints on the ground (ASPHALT_PULL in
    // lib.rs for a light on the runway asphalt, else 0).
    @location(4) pull: f32,
}

// SPRITE_PROFILE, the integral of the sprite profile `smoothstep(1, 0, r)^2` over its square
// (6 pi / 35), is written in ahead of this file from lib.rs.

struct LightOut {
    @builtin(position) clip: vec4f,
    @location(0) corner: vec2f,
    @location(1) colour: vec3f,
}

/// One fixture as a sprite facing the eye, never smaller than 2 pixels nor larger than 34, that
/// gives off the lamp's intensity: below 2 pixels its light spreads over the larger sprite. `sprite`
/// in lib.rs computes the same.
@vertex
fn vs_light(@builtin(vertex_index) index: u32, light: LightIn) -> LightOut {
    let corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index % 6u];
    let world = light.centre + airport.offset.xyz;
    let distance = max(length(world), 1.0);
    let pixels = light.size / (distance * airport.offset.w);
    let shown = clamp(pixels, 2.0, 34.0);
    let half = 0.5 * shown * distance * airport.offset.w;
    let towards = world / distance;
    let side = normalize(cross(towards, select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(towards.z) > 0.9)));
    let up = cross(side, towards);
    var out: LightOut;
    // Pulled towards the eye along its own ray, so it lands on the same pixels at the same size
    // but nearer in depth. The runway asphalt is drawn with a slope-scaled depth bias; at an
    // approach's grazing angles that is many metres, and it would hide inset centreline lights a
    // few centimetres up. A pixel's footprint on the ground grows as the angle grazes, so the pull
    // does too; the local up is the eye's, close enough across an airport.
    let ground_up = vec3f(view.ecef_to_local[0].z, view.ecef_to_local[1].z, view.ecef_to_local[2].z);
    let grazing = max(abs(dot(towards, ground_up)), 0.02);
    let pull = min(light.pull * distance * airport.offset.w / grazing, 0.5 * distance);
    let pulled = (world + (side * corner.x + up * corner.y) * half) * (1.0 - pull / distance);
    out.clip = view.view_proj * vec4f(pulled, 1.0);
    out.corner = corner;
    // The lamp's intensity over the sprite, or over the lens where the sprite is smaller than it.
    // Far lamps are faint points by day and stand out once the eye has adapted to the night.
    let spread = max(half, 0.5 * light.size);
    // Behind whatever low-visibility haze lies between.
    out.colour = light.colour * light.intensity * fog_through(world) / (SPRITE_PROFILE * spread * spread);
    return out;
}

@fragment
fn fs_light(in: LightOut) -> @location(0) vec4f {
    let r = length(in.corner);
    let core = smoothstep(1.0, 0.0, r);
    // Additive: light, and nothing taken from behind.
    return vec4f(in.colour * core * core, 0.0);
}
