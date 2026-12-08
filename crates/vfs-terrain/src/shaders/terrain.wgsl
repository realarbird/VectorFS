// Streamed terrain into the G-buffer. Prepended with view.wgsl. Each node is drawn relative to its
// own centre, which arrives eye-relative per draw, so positions stay precise at any distance.

@group(0) @binding(0) var<uniform> view: View;

struct Draw {
    // xyz: node centre minus eye, metres.
    origin: vec4f,
    // Maps node texture coordinates into the imagery tile: xy scale, zw offset.
    imagery: vec4f,
    // xyz: node centre, ECEF modulo DETAIL_PERIOD_M; w: the imagery's texel, metres.
    detail: vec4f,
    // Maps node texture coordinates into the land-cover tile (landcover.rs), as `imagery` does.
    cover: vec4f,
    // Maps node texture coordinates into repeats of the detail materials (lib.rs's `material`).
    material: vec4f,
}
@group(1) @binding(0) var<uniform> draw: Draw;
@group(2) @binding(0) var imagery: texture_2d<f32>;
@group(2) @binding(1) var imagery_sampler: sampler;
// ESA WorldCover's classes, rows from the north; one texel of no data where there are none.
@group(3) @binding(0) var cover: texture_2d<u32>;
// The detail materials (landcover.rs's DETAIL_LAYERS): a set's luminance over its mean in red, its
// normal's east and north in green and blue, 128 meaning no change.
@group(3) @binding(1) var detail_materials: texture_2d_array<f32>;
@group(3) @binding(2) var detail_sampler: sampler;

struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
}

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) uv: vec2f,
    @location(2) current: vec4f,
    @location(3) previous: vec4f,
    // The point in ECEF modulo DETAIL_PERIOD_M, metres, and the imagery's texel there.
    @location(4) detail: vec3f,
    @location(5) @interpolate(flat) texel: f32,
    // The point's place in the land-cover tile.
    @location(6) cover: vec2f,
    // The point in detail material repeats.
    @location(7) material: vec2f,
    // How far into its winter the ground is (`ground_dormancy`), 0 when the season is off.
    @location(8) dormancy: f32,
}

struct GBuffer {
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}

fn terrain_clip(position: vec3f) -> vec4f {
    let world = draw.origin.xyz + position;
    return view.view_proj * vec4f(world, 1.0);
}

@vertex
fn vs_main(vertex: Vertex) -> Varyings {
    let world = draw.origin.xyz + vertex.position;
    var out: Varyings;
    out.clip = terrain_clip(vertex.position);
    out.current = out.clip;
    out.previous = view.prev_view_proj * vec4f(world, 1.0);
    out.normal = vertex.normal;
    out.uv = vertex.uv * draw.imagery.xy + draw.imagery.zw;
    out.detail = draw.detail.xyz + vertex.position;
    out.texel = draw.detail.w;
    out.cover = vertex.uv * draw.cover.xy + draw.cover.zw;
    out.material = vertex.uv * draw.material.xy + draw.material.zw;
    out.dormancy = 0.0;
    if (view.season.x >= 0.0) {
        // The vertex's latitude and height from the eye's, north and up of it and below it by the
        // Earth's curve: a sphere's are close enough for a calendar that moves 4 days a degree.
        let local = (view.ecef_to_local * vec4f(world, 0.0)).xyz;
        let lat = view.season.y + local.y / SEASON_EARTH_RADIUS_M;
        let height = view.fog.z + local.z + dot(local.xy, local.xy) / (2.0 * SEASON_EARTH_RADIUS_M);
        out.dormancy = ground_dormancy(view.season.x, degrees(lat), height);
    }
    return out;
}

@vertex
fn vs_shadow(@location(0) position: vec3f) -> @builtin(position) vec4f {
    return terrain_clip(position);
}

// Satellite photos carry the haze and exposure of the day they were taken. A slight lift in
// saturation and gain brings them back toward surface albedo before the sun lights them; more
// turns irrigated fields neon under a low sun.
const IMAGERY_GAIN: f32 = 1.03;
const IMAGERY_SATURATION: f32 = 1.06;
// Photos already hold the shadows of the day they were taken, and the sun darkens shaded slopes
// again. The darkest texels move part of the way up to a floor (linear), the same added to each
// channel, so their colour's differences stay as they were rather than grow.
const SHADOW_FLOOR: f32 = 0.03;
const SHADOW_LIFT: f32 = 0.5;
// Clouds baked into the photos would otherwise light up like snowfields.
const ALBEDO_CEILING: f32 = 0.8;

// Near the ground the photo runs out: its texels are half a metre across at best, and grass, soil
// and stones vary far finer. Value noise in octaves from DETAIL_LONGEST_M down to a sixteenth of a
// metre stands for that, modulating the photo's albedo by DETAIL_CONTRAST per octave. An octave
// shows only where the photo's texels are too coarse to hold it, fading out between one and four
// texels, and where the pixels are fine enough to show it, fading in between 1.5 and 3 pixels a
// wavelength: so the photo is never textured over, and nothing finer than a pixel shimmers. The
// noise is in ECEF, wrapped every DETAIL_PERIOD_M (lib.rs) so it stays precise in single floats,
// and continuous across nodes. Estimates, standing for the land-class detail sets the plan names.
const DETAIL_PERIOD_M: f32 = 4096.0;
const DETAIL_LONGEST_M: f32 = 4.0;
const DETAIL_OCTAVES: i32 = 7;
const DETAIL_CONTRAST: f32 = 0.2;
// The same octaves as relief: a bump this share of its wavelength high, tilting the shading
// normal by the bumps' slope across the pixel, so a low sun picks out the ground's unevenness.
// An estimate; it moves nothing, as the ground stays where physics has it.
const DETAIL_RELIEF: f32 = 0.02;

// A value from -1 to 1 for lattice point `c`, its octave `octave`, the lattice wrapping every
// `cells`.
fn detail_lattice(c: vec3i, cells: i32, octave: i32) -> f32 {
    let w = vec3u(((c % cells) + cells) % cells);
    var h = (w.x * 0x8da6b343u) ^ (w.y * 0xd8163841u) ^ (w.z * 0xcb1ab31fu) ^ (u32(octave) * 0x9e3779b9u);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 8388608.0 - 1.0;
}

// Value noise at `p`, in lattice cells, smoothly interpolated, wrapping every `cells`.
fn detail_noise(p: vec3f, cells: i32, octave: i32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec3i(i);
    let n = cells;
    let a = mix(detail_lattice(c, n, octave), detail_lattice(c + vec3i(1, 0, 0), n, octave), u.x);
    let b = mix(detail_lattice(c + vec3i(0, 1, 0), n, octave), detail_lattice(c + vec3i(1, 1, 0), n, octave), u.x);
    let d = mix(detail_lattice(c + vec3i(0, 0, 1), n, octave), detail_lattice(c + vec3i(1, 0, 1), n, octave), u.x);
    let e = mix(detail_lattice(c + vec3i(0, 1, 1), n, octave), detail_lattice(c + vec3i(1, 1, 1), n, octave), u.x);
    return mix(mix(a, b, u.y), mix(d, e, u.y), u.z);
}

// The detail by what covers the ground (WorldCover's class): the octaves' contrast at the
// coarsest (DETAIL_LONGEST_M) and at the finest, and the relief, as DETAIL_RELIEF. Trees leave
// litter and roots, shrubland is clumped, grass is fine and even, built-up ground is paved, bare
// ground is gravel and stones, snow is smooth, water has none here (its surface draws over it).
// No data (outside the map, or before its tile arrives) keeps the detail as it was. Estimates.
fn cover_profile(kind: u32) -> vec3f {
    switch kind {
        case 10u, 95u: { return vec3f(0.28, 0.22, 0.035); }
        case 20u: { return vec3f(0.30, 0.18, 0.03); }
        case 30u: { return vec3f(0.12, 0.20, 0.015); }
        case 40u: { return vec3f(0.10, 0.15, 0.01); }
        case 50u: { return vec3f(0.06, 0.08, 0.004); }
        case 60u: { return vec3f(0.22, 0.32, 0.04); }
        case 70u: { return vec3f(0.05, 0.03, 0.012); }
        case 80u: { return vec3f(0.0, 0.0, 0.0); }
        case 90u: { return vec3f(0.15, 0.15, 0.008); }
        case 100u: { return vec3f(0.18, 0.22, 0.02); }
        default: { return vec3f(DETAIL_CONTRAST, DETAIL_CONTRAST, DETAIL_RELIEF); }
    }
}

// The four nearest pixels of the land-cover tile at `uv` and their bilinear fraction, loaded once
// per fragment and reused by `cover_detail`, `materials` and `weather_at`.
struct CoverSample {
    kinds: vec4u,
    f: vec2f,
}

fn sample_cover(uv: vec2f) -> CoverSample {
    let size = vec2i(textureDimensions(cover));
    let p = uv * vec2f(size) - 0.5;
    let fl = floor(p);
    let i = vec2i(fl);
    let f = p - fl;
    let max_i = size - 1;
    let kinds = vec4u(
        textureLoad(cover, clamp(i, vec2i(0), max_i), 0).r,
        textureLoad(cover, clamp(i + vec2i(1, 0), vec2i(0), max_i), 0).r,
        textureLoad(cover, clamp(i + vec2i(0, 1), vec2i(0), max_i), 0).r,
        textureLoad(cover, clamp(i + vec2i(1, 1), vec2i(0), max_i), 0).r,
    );
    return CoverSample(kinds, f);
}

// The detail profile for `cs`, blended between its four nearest pixels so a change of class some
// 14 m a pixel shows as a change, not as the pixels' edges.
fn cover_detail(cs: CoverSample) -> vec3f {
    let top = mix(cover_profile(cs.kinds.x), cover_profile(cs.kinds.y), cs.f.x);
    let bottom = mix(cover_profile(cs.kinds.z), cover_profile(cs.kinds.w), cs.f.x);
    return mix(top, bottom, cs.f.y);
}

// Snow on the ground (`view.detail.w`, the renderer's snow cover; view.wgsl's SNOW_ALBEDO,
// `snow_holds` and `snow_lying`): on ground flat enough, so cliffs and steep gullies stay dark, and
// while thin in patches some tens of metres across, filling in as the cover grows.

// The weather on a class's ground: x, how much of its snow shows from above (under trees the
// canopy hides most of it, built-up ground is part cleared and part roofs and walls, and water has
// none, its surface drawing over it); y, how much of it rain wets as view.wgsl's `wet_albedo`
// darkens it: bare ground and paving soak through, crops are part soil, grass blades and leaves
// shed most of it, moss soaks, and water and snow don't darken. No data holds snow as open ground
// does and wets as grass and soil between. Estimates.
fn cover_weather(kind: u32) -> vec2f {
    switch kind {
        case 10u, 95u: { return vec2f(0.45, 0.4); }
        case 20u: { return vec2f(0.8, 0.6); }
        case 30u: { return vec2f(1.0, 0.5); }
        case 40u: { return vec2f(1.0, 0.8); }
        case 50u: { return vec2f(0.6, 0.9); }
        case 60u: { return vec2f(1.0, 1.0); }
        case 70u: { return vec2f(1.0, 0.0); }
        case 80u: { return vec2f(0.0, 0.0); }
        case 90u: { return vec2f(1.0, 0.5); }
        case 100u: { return vec2f(1.0, 0.8); }
        default: { return vec2f(1.0, 0.7); }
    }
}

// The ground's weather for `cs` (`cover_weather`), blended between its four nearest pixels as
// `cover_detail` is.
fn weather_at(cs: CoverSample) -> vec2f {
    let top = mix(cover_weather(cs.kinds.x), cover_weather(cs.kinds.y), cs.f.x);
    let bottom = mix(cover_weather(cs.kinds.z), cover_weather(cs.kinds.w), cs.f.x);
    return mix(top, bottom, cs.f.y);
}

// How much snow covers the ground at `p` (wrapped ECEF, metres), 0 to 1, with `normal` the ground's
// own (not its bumps') and `holding` what its land cover shows (`weather_at`'s x), under the
// renderer's `cover`: at full cover all the open, flat ground; at half, patches of half of it.
fn snow_on(cover: f32, normal: vec3f, holding: f32, p: vec3f) -> f32 {
    if (holding <= 0.0) {
        return 0.0;
    }
    let up = vec3f(view.ecef_to_local[0].z, view.ecef_to_local[1].z, view.ecef_to_local[2].z);
    let holds = snow_holds(dot(normal, up));
    if (holds <= 0.0) {
        return 0.0;
    }
    // From 0 to 1, varying over 64 m and 16 m.
    let patches = 0.5 + 0.3 * detail_noise(p / 64.0, 64, 11) + 0.2 * detail_noise(p / 16.0, 256, 12);
    return snow_lying(cover, patches) * holds * holding;
}

// The seasons on the ground (`view.season`; docs/design/seasons.md, the user's option 2). The
// photographs are mostly taken leaf-on in summer, so from late autumn to spring their greens turn,
// gently, towards straw, and in the woods towards grey-brown: by land cover, and only by how green
// the photograph is there, so imagery already taken in winter or in a dry summer isn't browned
// twice. The calendar is the trees' (vfs-scenery's phenology, Hopkins' law) and season.rs mirrors
// it: the grass greening and browning between GROUND_PHENOLOGY's days (0-based) at
// SEASON_REF_LAT_DEG north at sea level, from 27 March to 6 May and from 13 October to 27 November;
// later in spring and earlier in autumn poleward and uphill, by the days per degree and per 100 m,
// the latitude's shift held within SEASON_LAT_CLAMP_DEG; six months apart south of the equator;
// and the swing fading out between SEASON_TROPIC's latitudes, so the tropics stay green. Estimates.
const GROUND_PHENOLOGY: vec4f = vec4f(85.0, 125.0, 285.0, 330.0);
const SEASON_REF_LAT_DEG: f32 = 42.0;
const SEASON_LAT_CLAMP_DEG: f32 = 12.0;
const SEASON_TROPIC: vec2f = vec2f(20.0, 32.0);
const SPRING_DAYS_PER_DEG: f32 = 4.0;
const SPRING_DAYS_PER_100M: f32 = 2.0;
const AUTUMN_DAYS_PER_DEG: f32 = 4.0;
const AUTUMN_DAYS_PER_100M: f32 = 1.0;
const SEASON_EARTH_RADIUS_M: f32 = 6371000.0;

// How far into its winter the open ground is on `day` (0-based) at `lat_deg` and `height_m` above
// the sea: 0 through the growing season, 1 when dormant. Mirrors season.rs's `ground_dormancy`.
fn ground_dormancy(day: f32, lat_deg: f32, height_m: f32) -> f32 {
    let abs_lat = abs(lat_deg);
    let swing = smoothstep(SEASON_TROPIC.x, SEASON_TROPIC.y, abs_lat);
    if (swing <= 0.0) {
        return 0.0;
    }
    var doy = day;
    if (lat_deg < 0.0) {
        doy += 182.5;
    }
    doy -= 365.0 * floor(doy / 365.0);
    let d_lat = clamp(abs_lat - SEASON_REF_LAT_DEG, -SEASON_LAT_CLAMP_DEG, SEASON_LAT_CLAMP_DEG);
    let hm = max(height_m, 0.0) / 100.0;
    var green_by = GROUND_PHENOLOGY.y + SPRING_DAYS_PER_DEG * d_lat + SPRING_DAYS_PER_100M * hm;
    var brown_from = GROUND_PHENOLOGY.z - AUTUMN_DAYS_PER_DEG * d_lat - AUTUMN_DAYS_PER_100M * hm;
    // Where the summer closes up entirely, high and far north: ten days of it.
    if (green_by > brown_from - 10.0) {
        let mid = 0.5 * (green_by + brown_from);
        green_by = mid - 5.0;
        brown_from = mid + 5.0;
    }
    let green_from = green_by - (GROUND_PHENOLOGY.y - GROUND_PHENOLOGY.x);
    let brown_by = brown_from + (GROUND_PHENOLOGY.w - GROUND_PHENOLOGY.z);
    if (doy < green_from) {
        doy += 365.0;
    }
    let green = smoothstep(green_from, green_by, doy) * (1.0 - smoothstep(brown_from, brown_by, doy));
    return (1.0 - green) * swing;
}

// How far a class's ground turns with the season (x), and how much of what it turns to is the
// woods' grey-brown rather than straw (y). Grass and wetland most; cropland nearly as much (stubble
// and soil in winter, though winter wheat stays green); shrubs some; the ground in the woods least,
// as much of it is evergreen and the trees drawn over it carry the season there. Built-up ground,
// bare ground, snow, water, mangroves, moss and no data not at all. Estimates.
fn cover_season(kind: u32) -> vec2f {
    switch kind {
        case 10u: { return vec2f(0.35, 1.0); }
        case 20u: { return vec2f(0.6, 0.5); }
        case 30u: { return vec2f(1.0, 0.0); }
        case 40u: { return vec2f(0.85, 0.0); }
        case 90u: { return vec2f(0.9, 0.0); }
        default: { return vec2f(0.0, 0.0); }
    }
}

// The hues the ground's greens turn to, at the photograph's luminance times their own: dormant
// grass a muted straw, a little lighter than it was green; the woods' floor and bare branches a
// grey-brown. Estimates, to tune against winter imagery.
const SEASON_STRAW: vec3f = vec3f(1.18, 0.985, 0.58) * 1.1;
const SEASON_BARE_WOODS: vec3f = vec3f(1.14, 0.98, 0.78);
// The most of the way to them the greenest ground goes, dormant: the photograph's own colour keeps
// the rest. Enough that dormant grass reads as straw rather than olive; the caution is in what
// turns (the land cover and the photograph's green), not in how far.
const SEASON_STRENGTH: f32 = 0.8;
// How far green leads red and blue, over the luminance, for a pixel to count as wholly green.
const SEASON_GREEN: f32 = 0.25;

// The photograph's `albedo` at `dormancy` (`ground_dormancy`) over the land cover `cs`.
fn seasoned(albedo: vec3f, dormancy: f32, cs: CoverSample) -> vec3f {
    let a = cover_season(cs.kinds.x);
    let b = cover_season(cs.kinds.y);
    let c = cover_season(cs.kinds.z);
    let d = cover_season(cs.kinds.w);
    // The woods' share weighted by how far each pixel turns, so a wood beside water turns as wood.
    let top = mix(vec2f(a.x, a.x * a.y), vec2f(b.x, b.x * b.y), cs.f.x);
    let bottom = mix(vec2f(c.x, c.x * c.y), vec2f(d.x, d.x * d.y), cs.f.x);
    let turns = mix(top, bottom, cs.f.y);
    if (turns.x <= 0.0) {
        return albedo;
    }
    let luma = dot(albedo, vec3f(0.2126, 0.7152, 0.0722));
    let green = smoothstep(0.0, SEASON_GREEN, (albedo.g - max(albedo.r, albedo.b)) / max(luma, 1e-4));
    let dormant = luma * mix(SEASON_STRAW, SEASON_BARE_WOODS, turns.y / turns.x);
    return mix(albedo, dormant, SEASON_STRENGTH * dormancy * turns.x * green);
}

// The detail material for a class (landcover.rs's DETAIL_LAYERS, in order: grass, forest floor,
// dirt and stones, dry soil, fine gravel, stony ground, snow, moss), and none for water and no data.
fn cover_layer(kind: u32) -> i32 {
    switch kind {
        case 30u: { return 0; }
        case 10u, 95u: { return 1; }
        case 20u: { return 2; }
        case 40u: { return 3; }
        case 50u: { return 4; }
        case 60u: { return 5; }
        case 70u: { return 6; }
        case 90u, 100u: { return 7; }
        default: { return -1; }
    }
}
// How strongly each layer's structure shows on the photo: paved built-up ground least. Estimates.
// The user found the ground up close too artificial at full strength (a fibrous carpet over soft
// dark blotches) and chose, from four looks on 4 December, the materials softer and varying in
// patches: MATERIAL_GAIN on these strengths, MATERIAL_TILT at 0.4 where it was 0.6, the
// procedural octaves' albedo contrast at DETAIL_UNDER_MATERIAL of the profile's where a material
// lies (it carries the fine structure), and MATERIAL_PATCHES. Estimates.
const MATERIAL_STRENGTH = array<f32, 8>(0.5, 0.5, 0.5, 0.4, 0.25, 0.45, 0.6, 0.45);
const MATERIAL_GAIN: f32 = 0.7;
// How far the material's normals tilt the shading normal.
const MATERIAL_TILT: f32 = 0.4;
const DETAIL_UNDER_MATERIAL: f32 = 0.4;
// How far each material's strength varies over the ground in patches 8 to 32 m across, up and
// down by this share of it, so a field isn't one even carpet; its two samplings' blend varies
// too, over 4 m (`fs_main`).
const MATERIAL_PATCHES: f32 = 0.6;
// A second sampling of each material, at 0.37 times the scale and turned 0.6 radians, blended
// with the first (half and half, varied in patches) so a repeat does not read as a pattern: 313 and 214 over 1024, so the 1024
// repeats each node's offset wraps by move it a whole number of repeats too, with no seam. Its
// normal turns back by MATERIAL_TURN, the same turn, into the ground's east and north.
const MATERIAL_SECOND: mat2x2f = mat2x2f(0.3056640625, 0.208984375, -0.208984375, 0.3056640625);
const MATERIAL_TURN: mat2x2f = mat2x2f(0.8255013, 0.5644002, -0.5644002, 0.8255013);

// The detail materials at `t` (repeats, moving `dtx` and `dty` a pixel), as the classes of the four
// land-cover pixels in `cs` blend: x the change in albedo (the structure's luminance ratio less
// one, by its strength), yz the tilt east and north. `blend` is the first sampling's share.
// Corners of one class sample once.
fn materials(cs: CoverSample, t: vec2f, dtx: vec2f, dty: vec2f, blend: f32) -> vec3f {
    let k0 = cs.kinds.x;
    if (k0 == cs.kinds.y && k0 == cs.kinds.z && k0 == cs.kinds.w) {
        let layer = cover_layer(k0);
        if (layer < 0) {
            return vec3f(0.0);
        }
        let t2 = MATERIAL_SECOND * t;
        let a = textureSampleGrad(detail_materials, detail_sampler, t, layer, dtx, dty).rgb * (255.0 / 128.0) - 1.0;
        let b = textureSampleGrad(detail_materials, detail_sampler, t2, layer, MATERIAL_SECOND * dtx, MATERIAL_SECOND * dty).rgb * (255.0 / 128.0) - 1.0;
        let mean = mix(vec3f(b.x, MATERIAL_TURN * b.yz), a, blend);
        let f = cs.f;
        let w = (((1.0 - f.x) * (1.0 - f.y) + f.x * (1.0 - f.y)) + (1.0 - f.x) * f.y) + f.x * f.y;
        return w * MATERIAL_GAIN * MATERIAL_STRENGTH[layer] * mean;
    }
    var layers = array<i32, 4>(
        cover_layer(k0),
        cover_layer(cs.kinds.y),
        cover_layer(cs.kinds.z),
        cover_layer(cs.kinds.w),
    );
    let f = cs.f;
    var weights = array<f32, 4>((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y);
    for (var k = 1; k < 4; k++) {
        for (var j = 0; j < k; j++) {
            if (layers[j] == layers[k] && weights[j] > 0.0) {
                weights[j] += weights[k];
                weights[k] = 0.0;
                break;
            }
        }
    }
    let t2 = MATERIAL_SECOND * t;
    var out = vec3f(0.0);
    for (var k = 0; k < 4; k++) {
        let layer = layers[k];
        if (weights[k] <= 0.0 || layer < 0) {
            continue;
        }
        let a = textureSampleGrad(detail_materials, detail_sampler, t, layer, dtx, dty).rgb * (255.0 / 128.0) - 1.0;
        let b = textureSampleGrad(detail_materials, detail_sampler, t2, layer, MATERIAL_SECOND * dtx, MATERIAL_SECOND * dty).rgb * (255.0 / 128.0) - 1.0;
        // Each as no change at zero: the ratio less one, and the tilt, the second's turned back.
        let mean = mix(vec3f(b.x, MATERIAL_TURN * b.yz), a, blend);
        out += weights[k] * MATERIAL_GAIN * MATERIAL_STRENGTH[layer] * mean;
    }
    return out;
}

// The factor on the photo's albedo at `p` (wrapped ECEF, metres) where its texels are `texel`
// metres and a pixel covers `footprint` metres, and the bumps' height there, metres; `profile`
// is the ground's (`cover_profile`).
fn ground_detail(p: vec3f, texel: f32, footprint: f32, profile: vec3f) -> vec2f {
    var sum = 0.0;
    var height = 0.0;
    var wavelength = DETAIL_LONGEST_M;
    for (var octave = 0; octave < DETAIL_OCTAVES; octave++) {
        let ratio = wavelength / footprint;
        if (ratio <= 1.5) {
            break;
        }
        let shown = smoothstep(1.5, 3.0, ratio)
            * (1.0 - smoothstep(texel, 4.0 * texel, wavelength));
        if (shown > 0.0) {
            let cells = i32(round(DETAIL_PERIOD_M / wavelength));
            let n = shown * detail_noise(p / wavelength, cells, octave);
            sum += n * mix(profile.x, profile.y, f32(octave) / f32(DETAIL_OCTAVES - 1));
            height += n * profile.z * wavelength;
        }
        wavelength *= 0.5;
    }
    return vec2f(clamp(1.0 + sum, 0.5, 1.5), height);
}

// `normal` tilted by the slope of a bump `height` that changes across the pixel by `dhx` and
// `dhy`, the surface moving `dpx` and `dpy` (Mikkelsen's surface gradient).
fn bumped(normal: vec3f, dpx: vec3f, dpy: vec3f, dhx: f32, dhy: f32) -> vec3f {
    let r1 = cross(dpy, normal);
    let r2 = cross(normal, dpx);
    let det = dot(dpx, r1);
    if (abs(det) < 1e-12) {
        return normal;
    }
    return normalize(abs(det) * normal - sign(det) * (dhx * r1 + dhy * r2));
}

@fragment
fn fs_main(in: Varyings) -> GBuffer {
    // Taken first, in uniform control flow.
    let dpx = dpdx(in.detail);
    let dpy = dpdy(in.detail);
    let footprint = max(length(dpx), length(dpy));
    // Upscaled, the materials as sharp as the output shows the ground, as the imagery is.
    let sharpen = exp2(view.detail.x);
    let dtx = dpdx(in.material) * sharpen;
    let dty = dpdy(in.material) * sharpen;
    var photo: vec3f;
    if (view.detail.x != 0.0) {
        // Upscaled: sample as sharp as the output shows the ground, not the smaller render.
        photo = textureSampleBias(imagery, imagery_sampler, in.uv, view.detail.x).rgb;
    } else {
        photo = textureSample(imagery, imagery_sampler, in.uv).rgb;
    }
    let luma = dot(photo, vec3f(0.2126, 0.7152, 0.0722));
    let lifted = mix(luma, max(luma, SHADOW_FLOOR), SHADOW_LIFT);
    // Added, not scaled by lifted / luma: scaling kept a near-black texel's hue by multiplying its
    // JPEG noise, by tens where green, which luma weighs most, was the channel near zero, into
    // magenta and purple specks across the photos' shadowed rock. From the floor up nothing is
    // added and the photo is as it was, to the bit.
    let shade = photo + vec3f(lifted - luma);
    var graded = mix(vec3f(lifted), shade, IMAGERY_SATURATION) * IMAGERY_GAIN;
    let cs = sample_cover(in.cover);
    // Out of season (`seasoned`); in the growing season, and with the season off, nothing here runs.
    if (in.dormancy > 0.0) {
        graded = seasoned(graded, in.dormancy, cs);
    }
    let foot = max(footprint, 1e-4);
    // Where a baked material lies, the octaves' albedo contrast down to DETAIL_UNDER_MATERIAL of
    // the profile's, blended as the classes are; their relief stays. Without the baked materials
    // (one texel of no change) the octaves stand alone, as before.
    var profile = cover_detail(cs);
    if (textureDimensions(detail_materials).x > 1u) {
        let f = cs.f;
        let has = vec4f(
            f32(cover_layer(cs.kinds.x) >= 0),
            f32(cover_layer(cs.kinds.y) >= 0),
            f32(cover_layer(cs.kinds.z) >= 0),
            f32(cover_layer(cs.kinds.w) >= 0),
        );
        let covered = mix(mix(has.x, has.y, f.x), mix(has.z, has.w, f.x), f.y);
        profile = vec3f(profile.xy * mix(1.0, DETAIL_UNDER_MATERIAL, covered), profile.z);
    }
    var detail = vec2f(1.0, 0.0);
    if (DETAIL_LONGEST_M / foot > 1.5) {
        detail = ground_detail(in.detail, in.texel, foot, profile);
    }
    // The materials' patches (MATERIAL_PATCHES): noise over 8 and 32 m for the strength and over
    // 4 m for the two samplings' blend, faded out before a pixel spans 2 m, where the materials
    // have mipped to no change anyway, so far ground costs nothing more.
    var strength = 1.0;
    var blend = 0.5;
    if (foot < 2.0) {
        let n = 0.65 * detail_noise(in.detail / 8.0, 512, 11) + 0.35 * detail_noise(in.detail / 32.0, 128, 12);
        let fade = 1.0 - smoothstep(1.0, 2.0, foot);
        strength = 1.0 + MATERIAL_PATCHES * fade * clamp(n * 1.6, -1.0, 1.0);
        blend = 0.5 + 0.4 * fade * clamp(detail_noise(in.detail / 4.0, 1024, 13) * 1.5, -1.0, 1.0);
    }
    let material = materials(cs, in.material, dtx, dty, blend) * strength;
    var albedo = clamp(graded * detail.x * (1.0 + material.x), vec3f(0.0), vec3f(ALBEDO_CEILING));
    // Derivatives stay in uniform control flow (`detail.y` is computed before this line).
    let n0 = normalize(in.normal);
    let bumps = bumped(n0, dpx, dpy, dpdx(detail.y), dpdy(detail.y));
    // The materials' tilt, east and north on the ground (the texture's right and up).
    let east = normalize(cross(vec3f(0.0, 0.0, 1.0), bumps) + vec3f(1e-6, 0.0, 0.0));
    let north = cross(bumps, east);
    var normal = normalize(bumps + MATERIAL_TILT * (material.y * east + material.z * north));
    var roughness = 0.92;
    // Rain darkens and smooths the ground by what covers it (view.wgsl's `wet_albedo`); snow, the
    // weather's or the day's map's (snow_map.wgsl), covers the photo and the materials' grass and
    // stones, keeping a little of the grain and the ground's bumps under it. In dry weather with
    // no snow, nothing here runs.
    if (view.detail.y > 0.0 || snow_possible()) {
        let weather = weather_at(cs);
        let wet = clamp(view.detail.y, 0.0, 1.0) * weather.y;
        albedo = wet_albedo(albedo, wet);
        roughness = wet_roughness(roughness, wet);
        if (snow_possible()) {
            let cover = snow_cover_at(clip_world(in.current));
            if (cover > 0.0) {
                let snow = snow_on(cover, n0, weather.x, in.detail);
                albedo = mix(albedo, SNOW_ALBEDO * mix(1.0, detail.x, 0.25), snow);
                normal = normalize(mix(normal, bumps, snow));
                roughness = mix(roughness, SNOW_ROUGHNESS, snow);
            }
        }
    }
    var out: GBuffer;
    out.albedo = vec4f(albedo, 1.0);
    out.normal = vec4f(normal, roughness);
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    out.emissive = vec4f(0.0);
    return out;
}
