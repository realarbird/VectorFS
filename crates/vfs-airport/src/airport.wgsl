// Runways: the asphalt and its paint into the G-buffer, and their lights over the lit frame.
// Prepended with view.wgsl, fog.wgsl, forward.wgsl, the constants lib.rs writes in and
// vfs-render's lamp_pools.wgsl.

struct Airport {
    // xyz: the airport's anchor relative to the eye, metres; w: radians per pixel vertically.
    offset: vec4f,
    // xyz: the ellipsoid's normal at the anchor, the way the floodlight masts stand.
    up: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> airport: Airport;

struct SurfaceIn {
    @location(0) position: vec3f,
    @location(1) paint: f32,
    @location(2) normal: vec3f,
    // On a runway, metres past its nearer threshold (-1 elsewhere), and right of its centreline.
    @location(3) touchdown: f32,
    @location(4) across: f32,
}

struct SurfaceOut {
    @builtin(position) clip: vec4f,
    @location(0) local: vec3f,
    @location(1) paint: f32,
    @location(2) normal: vec3f,
    @location(3) current: vec4f,
    @location(4) previous: vec4f,
    @location(5) touchdown: f32,
    @location(6) across: f32,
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
    out.touchdown = v.touchdown;
    out.across = v.across;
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

// Rubber the tyres of landing aircraft leave in a runway's touchdown zones: from about 150 m past
// each threshold, heaviest by 300 m, gone by 1 000 m; along the main gear's tracks, about 3.8 m
// either side of the centreline for an airliner, and fainter along the nose gear's; in streaks
// along the runway. It darkens asphalt towards black and paint by half as much. Estimates.
const RUBBER_DARKENING: f32 = 0.65;
const RUBBER_TRACK_M: f32 = 3.8;

// Smooth value noise on a line, 0 to 1, over about one unit of `x`.
fn line_noise(x: f32, seed: f32) -> f32 {
    let i = floor(x);
    let f = x - i;
    let u = f * f * (3.0 - 2.0 * f);
    return mix(hash(vec2f(i, seed)), hash(vec2f(i + 1.0, seed)), u);
}

// How much rubber lies at `touchdown` metres past the nearer threshold and `across` metres from
// the centreline, 0 to 1; none off a runway (`touchdown` < 0).
fn rubber(touchdown: f32, across: f32) -> f32 {
    if (touchdown < 0.0) {
        return 0.0;
    }
    let zone = smoothstep(150.0, 300.0, touchdown) * (1.0 - smoothstep(650.0, 1000.0, touchdown));
    let x = abs(across);
    let main = exp(-pow((x - RUBBER_TRACK_M) / 1.6, 2.0));
    let nose = 0.45 * exp(-pow(x / 1.0, 2.0));
    // Streaks: fine across the runway, drawn out along it, and patchier along its length.
    let streaks = 0.45 + 0.55 * line_noise(across * 3.0, 11.0) * (0.6 + 0.4 * line_noise(touchdown / 40.0, 29.0));
    return clamp(zone * (main + nose) * streaks, 0.0, 1.0);
}

// Asphalt's texture: mottling over metres where wear, sealant and patches differ, down to the
// aggregate's centimetres, as smooth value noise in GRAIN_OCTAVES octaves from GRAIN_LONGEST_M,
// each a third the last, GRAIN_CONTRAST each. An octave shows only where pixels are fine enough,
// fading in from 1.5 to 3 pixels a wavelength, so a far runway doesn't shimmer. On the plane of
// the anchor-relative position, so it stays put as the eye moves; an integer hash, as a sine's
// loses its digits kilometres from the anchor. Estimates.
const GRAIN_LONGEST_M: f32 = 6.0;
const GRAIN_OCTAVES: i32 = 5;
const GRAIN_CONTRAST: f32 = 0.09;

fn grain_lattice(c: vec2i, octave: i32) -> f32 {
    var h = (u32(c.x) * 0x8da6b343u) ^ (u32(c.y) * 0xd8163841u) ^ (u32(octave) * 0x9e3779b9u);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 16777216.0 - 0.5;
}

fn grain_noise(p: vec2f, octave: i32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec2i(i);
    let a = mix(grain_lattice(c, octave), grain_lattice(c + vec2i(1, 0), octave), u.x);
    let b = mix(grain_lattice(c + vec2i(0, 1), octave), grain_lattice(c + vec2i(1, 1), octave), u.x);
    return mix(a, b, u.y);
}

// The asphalt's texture at `p` (metres on the plane) where a pixel covers `footprint` metres:
// about -0.5 to 0.5 at the most.
fn asphalt_grain(p: vec2f, footprint: f32) -> f32 {
    var sum = 0.0;
    var wavelength = GRAIN_LONGEST_M;
    for (var octave = 0; octave < GRAIN_OCTAVES; octave++) {
        let shown = smoothstep(1.5, 3.0, wavelength / footprint);
        if (shown > 0.0) {
            sum += shown * grain_noise(p / wavelength, octave);
        }
        wavelength /= 3.0;
    }
    return sum;
}

// Weathered concrete, which reflects about a third of the light: paler and warmer than asphalt, in
// slabs, each a little lighter or darker than the next, with dark sealed joints between. Estimates,
// set beside Denver's photographed taxiways.
const CONCRETE: vec3f = vec3f(0.36, 0.34, 0.275);
const SLAB_M: vec2f = vec2f(7.5, 5.7);
const JOINT_M: f32 = 0.02;

// How a slab at `at` (metres along and across the runway) differs from plain concrete, its joints
// included, where a pixel covers `footprint` metres.
fn slabs(at: vec2f, footprint: f32) -> f32 {
    let p = at / SLAB_M;
    let shown = smoothstep(1.5, 4.0, SLAB_M.y / footprint);
    let tone = 1.0 + 0.1 * shown * grain_lattice(vec2i(floor(p)), 23);
    let to_joint = (0.5 - abs(fract(p) - 0.5)) * SLAB_M;
    // The share of the pixel the nearest joints cover.
    let joints = clamp(JOINT_M / footprint, 0.0, 1.0) * (1.0 - smoothstep(vec2f(0.0), vec2f(max(footprint, JOINT_M)), to_joint));
    return tone * (1.0 - 0.6 * shown * max(joints.x, joints.y));
}

@fragment
fn fs_surface(in: SurfaceOut) -> GBuffer {
    // Taken first, in uniform control flow.
    let footprint = max(max(length(dpdx(in.local.xy)), length(dpdy(in.local.xy))), 1e-4);
    let grain = asphalt_grain(in.local.xy, footprint);
    // `paint` past 2 is bare concrete: 3, or 4 where no rubber lies.
    let concrete = in.paint > 2.5;
    var asphalt = vec3f(0.095, 0.095, 0.1) * (1.0 + 2.0 * GRAIN_CONTRAST * grain);
    if (concrete) {
        asphalt = CONCRETE * (1.0 + GRAIN_CONTRAST * grain) * slabs(vec2f(in.touchdown, in.across), footprint);
    }
    // `paint` is 0 for bare asphalt, 1 for white runway paint and 2 for yellow taxiway paint.
    // Yellow is an estimate of FAA taxiway yellow's reflectance, not a measured value.
    let white = vec3f(0.78, 0.78, 0.76);
    let yellow = vec3f(0.72, 0.52, 0.07);
    let paint = select(white, yellow, in.paint > 1.5) * (1.0 + 0.5 * GRAIN_CONTRAST * grain);
    let painted = select(min(in.paint, 1.0), 0.0, concrete);
    // Wet pavement: water darkens porous asphalt more than sealed paint, fills the texture so the
    // surface turns smooth, and mirrors the sky and sun (`detail.y`; 0 when dry, which leaves
    // every value as it was).
    let wet = clamp(view.detail.y, 0.0, 1.0);
    let darkened = mix(1.0, mix(WET_ASPHALT_DARKENING, WET_PAINT_DARKENING, painted), wet);
    let landed = select(in.touchdown, -1.0, in.paint > 3.5);
    let rubbed = 1.0 - RUBBER_DARKENING * mix(1.0, 0.5, painted) * rubber(landed, in.across);
    var out: GBuffer;
    out.albedo = vec4f(mix(asphalt, paint, painted) * darkened * rubbed, 1.0);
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
    // How high it stands over the surface where a runway's wet pavement mirrors it, metres.
    @location(4) ground: f32,
    // That runway's centreline start, relative to the anchor; and its half width, metres,
    // negative where no runway mirrors the lamp.
    @location(5) strip_start: vec3f,
    @location(6) strip_half: f32,
    @location(7) strip_end: vec3f,
}

// SPRITE_PROFILE, the integral of the sprite profile `(1 - smoothstep(0, 1, r))^2` over its square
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
    let position = world + (side * corner.x + up * corner.y) * half;
    out.clip = view.view_proj * vec4f(position, 1.0);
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
    let core = 1.0 - smoothstep(0.0, 1.0, r);
    // Additive: light, and nothing taken from behind. Pre-exposed, as the frame (view.eye.y).
    return vec4f(in.colour * core * core * view.eye.y, 0.0);
}

// Wet pavement as a rough water mirror for the lamps standing on it: its slopes spread as the
// resolve's wet specular does (WET_ROUGHNESS squared), and water reflects 2% at normal incidence,
// most of the light at a grazing one.
const WET_SLOPE: f32 = WET_ROUGHNESS * WET_ROUGHNESS;
const WATER_F0: f32 = 0.02;
// The reflection's quad reaches as far as a slope of this many spreads would send the lamp's
// light to the eye: exp(-16) of the peak, below one level of the darkest night's exposure. The
// last part of the way it fades to nothing, so no lamp's reflection ends at an edge.
const REFLECTION_REACH: f32 = 4.0;
const REFLECTION_FADE: f32 = 0.6;
// REFLECTION_PIECES, written in from lib.rs: the quads along the reflection's length, each
// following the Earth's curve, as the pavement a kilometre or two off falls away from a plane
// through the lamp's foot by more than the depth test can spare.
const REFLECTION_EARTH_RADIUS: f32 = 6371000.0;

struct ReflectionOut {
    @builtin(position) clip: vec4f,
    // Where on the pavement: metres from the lamp's foot towards the eye, and to the side.
    @location(0) at: vec2f,
    // x: the eye's level distance from the foot, y: its height over the pavement there, z: the
    // lamp's height over it, w: its lens diameter.
    @location(1) @interpolate(flat) geometry: vec4f,
    @location(2) @interpolate(flat) colour: vec3f,
    // The runway's pavement in the same frame as `at`: its centre and its direction along, then
    // its half length and half width.
    @location(3) @interpolate(flat) strip: vec4f,
    @location(4) @interpolate(flat) extent: vec2f,
}

/// How far the pavement's normal must lean, along the line from the lamp's foot to the eye's, to
/// send the lamp's light to the eye from `x` metres along it: the tangent of the half vector's
/// angle from the vertical.
fn mirror_tilt(x: f32, lift: f32, reach: f32, height: f32) -> f32 {
    let l = normalize(vec2f(-x, lift));
    let e = normalize(vec2f(reach - x, height));
    return abs(l.x + e.x) / max(l.y + e.y, 1e-6);
}

/// Where between `level` and `tilted` the tilt reaches REFLECTION_REACH spreads; it rises
/// monotonically from the mirror point, where it is nought, either way.
fn reflection_end(level: f32, tilted: f32, lift: f32, reach: f32, height: f32) -> f32 {
    var under = level;
    var over = tilted;
    for (var i = 0; i < 24; i++) {
        let middle = 0.5 * (under + over);
        if (mirror_tilt(middle, lift, reach, height) > REFLECTION_REACH * WET_SLOPE) {
            over = middle;
        } else {
            under = middle;
        }
    }
    return 0.5 * (under + over);
}

/// The sideways offset per unit of sideways lean at `x` along the line to the eye: the lamp's and
/// the eye's heights, each weighted by the other's distance.
fn sideways(x: f32, lift: f32, reach: f32, height: f32) -> f32 {
    let to_lamp = length(vec2f(x, lift));
    let to_eye = length(vec2f(reach - x, height));
    return (lift * to_eye + height * to_lamp) / max(to_lamp + to_eye, 1e-3);
}

/// The lamp's reflection in wet pavement: a quad lying on the pavement around the point that
/// mirrors the lamp to the eye. Along the line to the eye it reaches either way to where the
/// pavement would have to lean REFLECTION_REACH spreads to send the lamp's light there, a long way
/// at an approach's grazing angles and a short one close by or from above. Across, a point off
/// the line leans the half vector sideways by its offset times the sum of the inverse distances to
/// lamp and eye, over the sum of their elevations' sines; the quad is as wide as REFLECTION_REACH
/// spreads of that at the wider end, and a little more. When the pavement is dry, or the lamp
/// isn't on it, its corners meet and nothing is drawn.
@vertex
fn vs_reflection(@builtin(vertex_index) index: u32, light: LightIn) -> ReflectionOut {
    var out: ReflectionOut;
    out.clip = vec4f(0.0, 0.0, 0.0, 1.0);
    out.at = vec2f(0.0);
    out.geometry = vec4f(1.0);
    out.colour = vec3f(0.0);
    out.strip = vec4f(0.0, 0.0, 1.0, 0.0);
    out.extent = vec2f(0.0);
    let wet = clamp(view.detail.y, 0.0, 1.0);
    if (wet <= 0.0 || light.strip_half <= 0.0) {
        return out;
    }
    let up = vec3f(view.ecef_to_local[0].z, view.ecef_to_local[1].z, view.ecef_to_local[2].z);
    let foot = light.centre + airport.offset.xyz - up * light.ground;
    let height = -dot(foot, up);
    let level = -foot - up * height;
    let reach = length(level);
    if (height <= 0.0 || reach < 1.0) {
        return out;
    }
    let towards = level / reach;
    let side = cross(up, towards);
    let lift = light.ground;
    let mirror = reach * lift / (lift + height);
    let near = reflection_end(mirror, reach, lift, reach, height);
    let far = reflection_end(mirror, -(reach + height + 1.0), lift, reach, height);
    // That weighting moves monotonically along the line, so the widest is at one end.
    let spread = REFLECTION_REACH * WET_SLOPE;
    let wide = max(sideways(far, lift, reach, height), sideways(near, lift, reach, height));
    let across = spread * wide * 1.2 + light.size;
    let behind = light.size - far;
    let ahead = near + light.size;
    let corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index % 6u];
    let piece = f32(min(index / 6u, REFLECTION_PIECES - 1u)) + 0.5 + 0.5 * corner.x;
    let along = mix(-behind, ahead, piece / f32(REFLECTION_PIECES));
    let aside = corner.y * across;
    // On the asphalt, as far below the plane through the foot as the Earth curves away there.
    let level_squared = (reach - along) * (reach - along) + aside * aside;
    let fall = (reach * reach - level_squared) / (2.0 * REFLECTION_EARTH_RADIUS);
    let position = foot + towards * along + side * aside + up * (fall + 0.02);
    // Drawn where it lies, but tested for depth a little nearer along its own line of sight, as
    // much nearer as 10 cm of lift would make it at a grazing angle: the pavement's depth bias
    // over the terrain would hide it otherwise.
    let nearer = 1.0 - min(0.1 / height, 0.1);
    out.clip = view.view_proj * vec4f(position * nearer, 1.0);
    out.at = vec2f(along, aside);
    out.geometry = vec4f(reach, height, light.ground, light.size);
    // The runway in the quad's frame, so only the pavement mirrors the lamp: edge lights stand
    // beside it and their light reaches it sideways; a threshold bar faces the approach, and from
    // there its reflection would lie on the grass before the runway.
    let start = light.strip_start + airport.offset.xyz - foot;
    let end = light.strip_end + airport.offset.xyz - foot;
    let a = vec2f(dot(start, towards), dot(start, side));
    let b = vec2f(dot(end, towards), dot(end, side));
    let span = max(length(b - a), 1e-3);
    out.strip = vec4f(0.5 * (a + b), (b - a) / span);
    out.extent = vec2f(0.5 * span, light.strip_half);
    // Behind whatever low-visibility haze lies between.
    out.colour = light.colour * light.intensity * wet * fog_through(foot);
    return out;
}

/// Smith's masking for Beckmann slopes of spread WET_SLOPE, seen at `cos_theta` from the normal
/// (Walter et al. 2007's rational fit).
fn beckmann_masking(cos_theta: f32) -> f32 {
    let c = clamp(cos_theta, 1e-4, 1.0);
    let a = c / (WET_SLOPE * sqrt(max(1.0 - c * c, 1e-8)));
    if (a >= 1.6) {
        return 1.0;
    }
    return (3.535 * a + 2.181 * a * a) / (1.0 + 2.276 * a + 2.577 * a * a);
}

/// The radiance the wet pavement sends the eye from this point: the lamp's light on it, I cos(i)
/// over the distance squared, through a rough mirror's BRDF, F D G / (4 cos(i) cos(o)).
@fragment
fn fs_reflection(in: ReflectionOut) -> @location(0) vec4f {
    let on = in.at - in.strip.xy;
    let along = dot(on, in.strip.zw);
    let across = dot(on, vec2f(-in.strip.w, in.strip.z));
    if (abs(along) > in.extent.x || abs(across) > in.extent.y) {
        discard;
    }
    let reach = in.geometry.x;
    let height = in.geometry.y;
    let lift = in.geometry.z;
    let lens = in.geometry.w;
    let to_lamp = vec3f(-in.at.x, -in.at.y, lift);
    let to_eye = vec3f(reach - in.at.x, -in.at.y, height);
    let d2 = max(dot(to_lamp, to_lamp), max(lens * lens, 1.0));
    let l = normalize(to_lamp);
    let e = normalize(to_eye);
    let h = normalize(l + e);
    let cos_h = max(h.z, 1e-4);
    let cos2 = cos_h * cos_h;
    let m2 = WET_SLOPE * WET_SLOPE;
    // The lean in spreads, squared, and the fade to nothing where the quad ends.
    let lean = (1.0 - cos2) / (cos2 * m2);
    let last = REFLECTION_REACH * REFLECTION_REACH;
    let fade = 1.0 - smoothstep(REFLECTION_FADE * last, last, lean);
    let slopes = fade * exp(-lean) / (3.14159265 * m2 * cos2 * cos2);
    let masking = beckmann_masking(l.z) * beckmann_masking(e.z);
    let fresnel = WATER_F0 + (1.0 - WATER_F0) * pow(1.0 - clamp(dot(l, h), 0.0, 1.0), 5.0);
    let radiance = fresnel * slopes * masking / (4.0 * max(e.z, 1e-3) * d2);
    // Additive, as the lamps are.
    return vec4f(in.colour * radiance * view.eye.y, 0.0);
}

// The apron floodlights (lib.rs), drawn by vfs-render's lamp_pools.wgsl: their light on the
// aprons and whatever stands there, in the lamp light pass, and the masts' heads. Their feet are
// relative to the anchor.
@vertex fn vs_flood_light(@builtin(vertex_index) index: u32, lamp: LampIn) -> LampLightOut {
    return lamp_light_volume(index, lamp, airport.offset.xyz + lamp.foot, airport.up.xyz);
}
@vertex fn vs_flood(@builtin(vertex_index) index: u32, lamp: LampIn) -> LampOut {
    return lamp_sprite(index, lamp, airport.offset.xyz + lamp.foot, airport.up.xyz, airport.offset.w);
}
