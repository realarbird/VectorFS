// Per-frame view shared by every pass, at group 0 binding 0. World space is ECEF axes translated so
// the eye is at the origin, in metres. Matches `ViewUniform` in frame.rs.

struct View {
    view_proj: mat4x4f,
    inv_view_proj: mat4x4f,
    // Last frame's view-projection, rebased to this frame's eye, for motion vectors.
    prev_view_proj: mat4x4f,
    // Rotation from ECEF axes to east-north-up at the eye.
    ecef_to_local: mat4x4f,
    // xyz: unit vector toward the sun in ECEF axes, w: sun illuminance scale.
    sun_ecef: vec4f,
    // xyz: the same direction in east-north-up.
    sun_local: vec4f,
    // width, height, 1 / width, 1 / height of the render target.
    viewport: vec4f,
    // x: eye height above the atmosphere's ground sphere in km; y: the pre-exposure, which every
    // pass writing the HDR frame multiplies its radiance by, so a night's dim light stays inside
    // half floats (1 by day, more after dusk; renderer.rs's pre_exposure); z: frame index;
    // w: seconds since the last frame.
    eye: vec4f,
    // Eye-relative world position to the aircraft shadow map's clip space.
    shadow: mat4x4f,
    // x: 1 when the shadow map holds this frame's casters, y: world metres per shadow texel.
    shadow_params: vec4f,
    // Eye-relative world position to each terrain cascade's clip space, nearest first.
    cascades: array<mat4x4f, 3>,
    // xyz: where each cascade ends, metres from the eye; w: 1 when they hold this frame's terrain.
    cascade_splits: vec4f,
    // xyz: each cascade's texel size, metres.
    cascade_texels: vec4f,
    // x: mip bias for surface textures, log2 of the render scale: negative when the scene renders
    // smaller than the output and is upscaled, so textures keep the output's detail; 0 otherwise.
    // y: how wet paved surfaces are, 0 (dry) to 1 (standing water), for passes that show it.
    // z: how hard it rains, 0 (dry) to 1 (heavy rain), for passes that show rain on surfaces.
    // w: how much snow lies on the ground, 0 (none) to 1, for passes that hold snow.
    detail: vec4f,
    // xyz: the surface wind's velocity in ECEF axes, m/s, towards where it blows. w: the
    // animation clock in seconds, wrapping every CLOCK_WRAP_S: anything it animates should repeat
    // a whole number of times a cycle, so the wrap doesn't show.
    environment: vec4f,
    // xyz: towards the moon's centre from the eye, east-north-up; w: its angular radius, radians,
    // 0 when there is no moon to draw.
    moon: vec4f,
    // x: the low-visibility haze's extinction per metre past the clear atmosphere's, 0 for none;
    // y: its layer's top, metres above the ellipsoid; z: the eye's height above the ellipsoid.
    fog: vec4f,
}

// The animation clock's cycle, seconds. Matches `CLOCK_WRAP_S` in renderer.rs.
const CLOCK_WRAP_S: f32 = 600.0;

// Snow lying on surfaces (`detail.w`), for the passes that hold it (the terrain, roofs, trees):
// fresh snow's albedo, under the photos' ceiling, and its roughness. Estimates.
const SNOW_ALBEDO: vec3f = vec3f(0.78, 0.8, 0.84);
const SNOW_ROUGHNESS: f32 = 0.75;

// How much of the snow a surface holds by its slope, from `up_cos`, its normal's cosine with up:
// none steeper than 55 degrees from level, all of it from 30, so cliffs and walls stay bare.
fn snow_holds(up_cos: f32) -> f32 {
    return smoothstep(0.57, 0.87, up_cos);
}

// Whether snow lies at a point whose `patches`, a noise from 0 to 1 over some tens of metres, are
// where they are, under a `cover` from 0 to 1: at full cover everywhere, at half cover about half
// the points, in patches; at none, nowhere. Its threshold falls from past the patches' highest to
// under their lowest, with an edge 0.15 wide.
fn snow_lying(cover: f32, patches: f32) -> f32 {
    let threshold = 1.2 - 1.4 * cover;
    return smoothstep(threshold - 0.15, threshold + 0.15, patches);
}
