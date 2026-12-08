// The day's snow on the ground (snow_map.rs; docs/design/snow.md): a window of NOAA's daily snow
// analysis round the aircraft, north up on the tangent plane at its centre, each texel how much of
// its cell lies under snow. Prepend after view.wgsl in a pass whose group 0 is the view layout.

@group(0) @binding(1) var snow_map: texture_2d<f32>;
@group(0) @binding(2) var snow_map_sampler: sampler;

// Whether snow may lie anywhere in view, from the weather (`detail.w`) or the map: without, the
// passes skip their snow work.
fn snow_possible() -> bool {
    return view.detail.w > 0.0 || view.snow_map.w > 0.0;
}

// How far a lookup wanders, in cells, and over how many cells its wandering turns, for each of
// two octaves: the map's cells are square and its snowlines follow their edges, so each point
// looks up the map a little to one side, by a smooth noise fixed to the ground, and a line of
// steps becomes a run of irregular lobes. Estimates.
const SNOW_MAP_WARP: vec4f = vec4f(0.8, 2.7, 0.3, 0.9);

fn snow_map_lattice(c: vec2i) -> f32 {
    var h = (u32(c.x) * 0x8da6b343u) ^ (u32(c.y) * 0xd8163841u);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    return f32(h ^ (h >> 15u)) / 4294967295.0 * 2.0 - 1.0;
}

// Value noise from -1 to 1 over cells of 1.
fn snow_map_noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec2i(i);
    let bottom = mix(snow_map_lattice(c), snow_map_lattice(c + vec2i(1, 0)), u.x);
    let top = mix(snow_map_lattice(c + vec2i(0, 1)), snow_map_lattice(c + vec2i(1, 1)), u.x);
    return mix(bottom, top, u.y);
}

// How much snow lies at `world`, an eye-relative position, 0 to 1: the larger of the weather's
// cover and the map's there. Outside the map's window, the weather's alone.
fn snow_cover_at(world: vec3f) -> f32 {
    var cover = view.detail.w;
    if (view.snow_map.w > 0.0) {
        let cell = view.snow_east.w;
        let at = vec2f(view.snow_map.x + dot(world, view.snow_east.xyz), view.snow_map.y + dot(world, view.snow_north.xyz));
        let p = at / cell;
        let w = SNOW_MAP_WARP;
        let wander = w.x * vec2f(snow_map_noise(p / w.y), snow_map_noise(p / w.y + vec2f(31.7, 11.3)))
            + w.z * vec2f(snow_map_noise(p / w.w + vec2f(7.1, 43.9)), snow_map_noise(p / w.w + vec2f(59.3, 23.5)));
        let east = at.x + wander.x * cell;
        let north = at.y + wander.y * cell;
        let uv = vec2f(0.5 + east * view.snow_map.z, 0.5 - north * view.snow_map.z);
        if (all(uv >= vec2f(0.0)) && all(uv <= vec2f(1.0))) {
            cover = max(cover, textureSampleLevel(snow_map, snow_map_sampler, uv, 0.0).r);
        }
    }
    return cover;
}

// The eye-relative position of the point at `clip`, its clip-space position this frame.
fn clip_world(clip: vec4f) -> vec3f {
    let world = view.inv_view_proj * clip;
    return world.xyz / world.w;
}
