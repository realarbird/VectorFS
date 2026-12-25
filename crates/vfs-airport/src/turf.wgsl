// Unpaved runways over the ground the terrain drew (docs/design/m8-every-airport.md): the albedo
// alone, blended, so the ground's own normals, wetness and roughness stay and no edge is hard.
// Prepended with view.wgsl and vfs-render's snow_map.wgsl.

struct Airport {
    // xyz: the airport's anchor relative to the eye, metres; w: radians per pixel vertically.
    offset: vec4f,
    up: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> airport: Airport;

struct TurfIn {
    @location(0) position: vec3f,
    // 0 mown grass, 1 gravel, 2 bare earth, 3 snow.
    @location(1) material: f32,
    // Metres from the runway's end, and right of its centreline.
    @location(2) at: vec2f,
    // Its length and half its width, metres.
    @location(3) extent: vec2f,
}

struct TurfOut {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) @interpolate(flat) material: f32,
    @location(2) at: vec2f,
    @location(3) @interpolate(flat) extent: vec2f,
}

struct Blended {
    @location(0) albedo: vec4f,
    // The other targets' writes are masked off.
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}

@vertex
fn vs_turf(v: TurfIn) -> TurfOut {
    var out: TurfOut;
    out.world = v.position + airport.offset.xyz;
    out.clip = view.view_proj * vec4f(out.world, 1.0);
    out.material = v.material;
    out.at = v.at;
    out.extent = v.extent;
    return out;
}

// Value noise from 0 to 1 over cells of 1, by an integer hash, as the airport's grain is.
fn turf_lattice(c: vec2i, seed: u32) -> f32 {
    var h = (u32(c.x) * 0x8da6b343u) ^ (u32(c.y) * 0xd8163841u) ^ (seed * 0x9e3779b9u);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 16777216.0;
}

fn turf_noise(p: vec2f, seed: u32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec2i(i);
    let a = mix(turf_lattice(c, seed), turf_lattice(c + vec2i(1, 0), seed), u.x);
    let b = mix(turf_lattice(c + vec2i(0, 1), seed), turf_lattice(c + vec2i(1, 1), seed), u.x);
    return mix(a, b, u.y);
}

// That noise with `size` metres to a cell, fading to its mean where a pixel spans too much of a
// cell to show it, so a far runway doesn't shimmer.
fn seen_noise(p: vec2f, size: f32, footprint: f32, seed: u32) -> f32 {
    return mix(0.5, turf_noise(p / size, seed), smoothstep(1.5, 3.0, size / footprint));
}

// How far inside its edge a runway's surface comes to its full strength, metres, and how far that
// edge wanders. Estimates.
const EDGE_SOFT_M: f32 = 1.6;
const EDGE_WANDER_M: f32 = 1.2;

// How much of the runway's own surface shows at a point, 0 at its edge to 1 inside.
fn turf_cover(in: TurfOut, footprint: f32) -> f32 {
    let ends = min(in.at.x, in.extent.x - in.at.x);
    let sides = in.extent.y - abs(in.at.y);
    let wander = EDGE_WANDER_M * seen_noise(in.at, 5.0, footprint, 3u);
    return smoothstep(0.0, EDGE_SOFT_M + footprint, min(ends, sides) - wander);
}

// How much of the ground's snow lies here: an unpaved runway isn't cleared.
fn turf_snow(in: TurfOut, footprint: f32) -> f32 {
    if (!snow_possible()) {
        return 0.0;
    }
    return snow_lying(snow_cover_at(in.world), seen_noise(in.at, 4.0, footprint, 7u));
}

fn footprint_of(at: vec2f) -> f32 {
    return max(max(length(dpdx(at)), length(dpdy(at))), 1e-3);
}

fn albedo_only(colour: vec4f) -> Blended {
    var out: Blended;
    out.albedo = colour;
    out.normal = vec4f(0.0);
    out.motion = vec2f(0.0);
    out.emissive = vec4f(0.0);
    return out;
}

// Mown grass: the ground's own colour, whatever the season, a little lighter and yellower, in
// strips a mower's width across, alternately lighter and darker as the blades lie. The blend
// doubles source times destination, so a half leaves the ground as it is. Estimates.
const MOWN: vec3f = vec3f(1.42, 1.34, 1.14);
const MOWER_M: f32 = 6.0;
const MOWER_CONTRAST: f32 = 0.06;

@fragment
fn fs_grass(in: TurfOut) -> Blended {
    let footprint = footprint_of(in.at);
    let lane = in.at.y / MOWER_M;
    let bands = sin(3.14159265 * lane) * smoothstep(1.5, 4.0, MOWER_M / footprint);
    let worn = 0.9 + 0.2 * seen_noise(in.at, 9.0, footprint, 5u);
    let cover = turf_cover(in, footprint) * (1.0 - turf_snow(in, footprint));
    let gain = mix(vec3f(1.0), MOWN * worn * (1.0 + MOWER_CONTRAST * bands), cover);
    return albedo_only(vec4f(clamp(0.5 * gain, vec3f(0.0), vec3f(1.0)), 0.0));
}

// Gravel, bare earth and packed snow, their own colours, and how much of the ground's colour gravel
// and earth cover: the ground's picture often shows the runway itself. Estimates.
const GRAVEL: vec3f = vec3f(0.31, 0.27, 0.2);
const EARTH: vec3f = vec3f(0.24, 0.175, 0.11);
const BARE_COVER: f32 = 0.72;

@fragment
fn fs_bare(in: TurfOut) -> Blended {
    let footprint = footprint_of(in.at);
    // Patches metres across, ruts along the runway and stones.
    let patches = seen_noise(in.at, 11.0, footprint, 11u) - 0.5;
    let ruts = seen_noise(vec2f(in.at.x / 14.0, in.at.y), 0.9, footprint, 13u) - 0.5;
    let stones = seen_noise(in.at, 0.12, footprint, 17u) - 0.5;
    let texture = 1.0 + 0.24 * patches + 0.18 * ruts + 0.2 * stones;
    let wet = clamp(view.detail.y, 0.0, 1.0);
    if (in.material > 2.5) {
        let packed = SNOW_ALBEDO * (0.94 + 0.06 * texture);
        return albedo_only(vec4f(packed, turf_cover(in, footprint)));
    }
    let ground = select(EARTH, GRAVEL, in.material < 1.5) * texture;
    // Grass and stones of the ground around show through where it's thin.
    let thin = 0.12 * seen_noise(in.at, 6.0, footprint, 19u);
    let cover = BARE_COVER * turf_cover(in, footprint) * (1.0 - thin) * (1.0 - turf_snow(in, footprint));
    return albedo_only(vec4f(wet_albedo(ground, wet), cover));
}
