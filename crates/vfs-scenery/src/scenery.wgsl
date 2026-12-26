@group(0) @binding(0) var<uniform> view: View;
// Open water: smooth, but wind ripples it enough that the sun shows as a glitter path, not a disc.
const WATER_ROUGHNESS: f32 = 0.12;
struct Draw {
    // The tile's centre, eye-relative.
    origin: vec4f,
    // xyz: the ripple plane's east and north in ECEF axes; w: the tile centre's east and north on
    // it, metres. One plane for every tile, so the ripples run on across seams.
    east: vec4f,
    north: vec4f,
    // xyz: the plane's up; w: the tile centre's height along it, metres.
    up: vec4f,
    // xyz: the tile centre's own up, for its streetlamps; w: radians of the view to a pixel.
    lamp: vec4f,
    // x: day of year (0 to 365, Jan 1 = 0); y: tile centre's latitude, degrees (-90 to 90);
    // z: tile centre's height above sea level, metres; w: unused.
    season: vec4f,
}
@group(1) @binding(0) var<uniform> draw: Draw;
struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec4f,
    @location(2) albedo: vec4f,
}
struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) albedo: vec3f,
    @location(2) roughness: f32,
    @location(3) current: vec4f,
    @location(4) previous: vec4f,
    // 1 for water, 0 for buildings (the normal's fourth component).
    @location(5) water: f32,
    // Where the point lies on the ripple plane, east and north, metres.
    @location(6) plane: vec2f,
    // Its height along its tile's up over its building's storeys' datum, metres, for the storeys
    // of the windows: where its foundation falls in a storey (mesh.rs's `storeys`).
    @location(7) height: f32,
    // The share of the night windows' full light its building gives off (mesh.rs), by height;
    // for water, how far the wind runs over it, as a share of the open sea's (its whitecaps); for
    // surf, how far out from the shore, as a share of its width.
    @location(8) windows: f32,
    // 1 for surf (mesh.rs's SURF, 126 of 127 in the normal's fourth component), else 0.
    @location(9) surf: f32,
    // A building's facade (mesh.rs's `facade`), an index into FACADE_BAY and FACADE_PANE, and 4
    // more where the part stands on a raised base (mesh.rs's `storeys`), with no street storey;
    // over the low byte, the building's hash for its floors at night (`vs_main`).
    @location(10) @interpolate(flat) facade: u32,
    // Where its wall stands from along its tile's up, metres: its triangle's first vertex, which
    // mesh.rs makes the wall's foot (`emit`); with `level`, the point's own, how far up its wall
    // it is.
    @location(11) @interpolate(flat) base: f32,
    @location(12) level: f32,
}
struct GBuffer {
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}
fn building_clip(position: vec3f) -> vec4f {
    let world = draw.origin.xyz + position;
    return view.view_proj * vec4f(world, 1.0);
}

@vertex fn vs_main(vertex: Vertex) -> Varyings {
    let world = draw.origin.xyz + vertex.position;
    var out: Varyings;
    out.clip = building_clip(vertex.position);
    out.current = out.clip;
    out.previous = view.prev_view_proj * vec4f(world, 1.0);
    out.normal = vertex.normal.xyz;
    out.albedo = vertex.albedo.rgb;
    out.water = select(0.0, 1.0, vertex.normal.w > 0.5);
    out.surf = select(0.0, 1.0, vertex.normal.w > 0.5 && vertex.normal.w < 0.996);
    out.roughness = select(0.9, WATER_ROUGHNESS, vertex.normal.w > 0.5);
    out.plane = vec2f(
        dot(draw.east.xyz, vertex.position) + draw.east.w,
        dot(draw.north.xyz, vertex.position) + draw.north.w,
    );
    // Where the foundation falls in a storey, in 49ths, and from 50 a raised base (mesh.rs's
    // `storeys`).
    let phase = round(-vertex.normal.w * 127.0);
    let raised = vertex.normal.w < 0.0 && phase >= 49.5;
    let storey = select(0.0, (phase - select(0.0, 50.0, raised)) / 49.0, vertex.normal.w < 0.0);
    out.level = dot(draw.lamp.xyz, vertex.position);
    out.base = out.level;
    out.height = out.level - storey * STOREY_M;
    // A building's fourth albedo channel holds its facade in its top two bits and its windows'
    // share in the six below (mesh.rs's `facade_and_share`); water's is all its own.
    let packed = round(vertex.albedo.a * 255.0);
    let building = vertex.normal.w <= 0.0;
    out.windows = select(vertex.albedo.a, (packed % 64.0) / 63.0, building);
    // The building's floors at night go by a hash of what every one of its wall vertices carries
    // alike: its colour, its facade and windows' share, and where its foundation falls in a storey
    // (raised or not). Not by where its walls stand from (`base`), which is along the tile
    // centre's up and so falls away with the Earth's curve: 0.7 cm along a 60 m wall 700 m out,
    // and keyed to the centimetre, a wall's two triangles could take two buildings' floors and
    // split them corner to corner (Antigravity found it).
    let rgb = vec3u(round(vertex.albedo.rgb * 255.0));
    let unraised = u32(max(phase - select(0.0, 50.0, raised), 0.0));
    let colour = rgb.r | (rgb.g << 8u) | (rgb.b << 16u) | (u32(packed) << 24u);
    let floors = u32(lattice(vec2i(bitcast<i32>(colour), i32(unraised) + 4241)) * 16777215.0);
    out.facade = select(0u, min(u32(packed / 64.0), 3u) | select(0u, 4u, raised) | (floors << 8u), building);
    return out;
}

@vertex fn vs_shadow(@location(0) position: vec3f) -> @builtin(position) vec4f {
    return building_clip(position);
}

const TAU: f32 = 6.2831853;
const GRAVITY: f32 = 9.81;
// Wind ripples: sinusoids on the ripple plane, 16 m to 0.6 m long in even steps of log length,
// headed off the wind's direction by up to 75 degrees. Headings and phases are scattered by hand,
// only so that crests don't line up into a lattice.
const RIPPLES: u32 = 16u;
const RIPPLE_WAVELENGTHS = array<f32, 16>(16.00, 12.85, 10.33, 8.30, 6.67, 5.36, 4.30, 3.46, 2.78, 2.23, 1.79, 1.44, 1.16, 0.93, 0.75, 0.60);
const RIPPLE_HEADINGS = array<f32, 16>(
    0.0, 0.71, -0.52, 1.18, -0.95, 0.33, -0.21, 0.88, -1.27, 0.12, -0.66, 1.05, -0.39, 0.57, -0.83, 0.26,
);
const RIPPLE_PHASES = array<f32, 16>(
    0.0, 2.4, 4.9, 1.3, 3.7, 5.8, 0.6, 3.1, 5.2, 1.9, 4.4, 0.2, 2.8, 5.5, 1.1, 3.9,
);
// How much a clean sea's mean square slope grows per m/s of wind (Cox and Munk, 1954). Their
// constant part, the slope with no wind, is left to the water's own roughness.
const SLOPE_VARIANCE_PER_WIND: f32 = 0.00512;
// Sinusoids alone tile into a lattice. Two long undulations (50 and 83 m, radians per metre) turn
// each ripple's phase by up to BEND radians, bending its crests. Gusts leave rougher and calmer
// patches: smooth noise over 180 m and 70 m scales the slope by up to half either way. Noise, not
// more sinusoids: three of those showed as a plaid across the distant sea, where every ripple is
// roughness.
const BEND_A = vec2f(0.0948, 0.0824);
const BEND_B = vec2f(-0.0344, 0.0675);
const BEND: f32 = 2.0;
const GUST_M = vec2f(180.0, 70.0);
// Gusts' patches drift downwind at the wind's speed, as cat's paws do. The patches are drawn twice,
// half GUST_DRIFT_S apart, each carried downwind over that time and then starting again where it
// set out, while the other is at its fullest, so neither's restart shows. It divides the clock's
// cycle, so the clock's wrap doesn't show either.
const GUST_DRIFT_S: f32 = 60.0;

// A hash of a lattice point to 0 to 1.
fn lattice(c: vec2i) -> f32 {
    var h = (bitcast<u32>(c.x) * 0x8da6b343u) ^ (bitcast<u32>(c.y) * 0xd8163841u);
    h = (h ^ (h >> 13u)) * 0x5bd1e995u;
    h = h ^ (h >> 15u);
    return f32(h) / 4294967295.0;
}

// Smooth value noise, 0 to 1, varying over about one unit of `p`.
fn value_noise(p: vec2f) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec2i(cell);
    let bottom = mix(lattice(c), lattice(c + vec2i(1, 0)), u.x);
    let top = mix(lattice(c + vec2i(0, 1)), lattice(c + vec2i(1, 1)), u.x);
    return mix(bottom, top, u.y);
}

// One drawing of the gusts' patches: 0 to 1, about 0.5 on average.
fn gust_patches(plane: vec2f) -> f32 {
    return 0.7 * value_noise(plane / GUST_M.x) + 0.3 * value_noise(plane / GUST_M.y + 17.3);
}

// How rough the gusts leave the water at `plane` under `wind` (m/s on the plane), 0.5 to 1.5 and
// 1 on average, drifting downwind with the clock.
fn gusts(plane: vec2f, wind: vec2f) -> f32 {
    let a = fract(view.environment.w / GUST_DRIFT_S);
    let b = fract(a + 0.5);
    // The second drawing's share: all of it as the first starts again, none as it does.
    let w = abs(2.0 * a - 1.0);
    let first = gust_patches(plane - wind * (a * GUST_DRIFT_S));
    let second = gust_patches(plane - wind * (b * GUST_DRIFT_S) + vec2f(311.0, 173.0));
    // Two drawings mixed lose contrast midway; it is scaled back about their mean.
    let spread = inverseSqrt(w * w + (1.0 - w) * (1.0 - w));
    return 0.5 + clamp(0.5 + (mix(first, second, w) - 0.5) * spread, 0.0, 1.0);
}

// The water's slope on the ripple plane (east and north) under `wind` (m/s on the plane, towards
// where it blows), and the mean square slope of the ripples the pixel can't show, which roughen
// it instead. `dx` and `dy` are the plane's metres per pixel across and down the screen.
fn ripples(plane: vec2f, wind: vec2f, dx: vec2f, dy: vec2f) -> vec3f {
    let speed = length(wind);
    let heading = wind / speed;
    // Equal shares of the wind's slope variance, as equal steps of log length carry about equal
    // slope: a sinusoid of slope amplitude a carries a²/2. The gusts average 1, from 0.5 to 1.5.
    let amplitude = gusts(plane, wind) * sqrt(2.0 * SLOPE_VARIANCE_PER_WIND * speed / f32(RIPPLES));
    let bend_a = vec2f(sin(dot(BEND_A, plane)), cos(dot(BEND_A, plane)));
    let bend_b = vec2f(sin(dot(BEND_B, plane)), cos(dot(BEND_B, plane)));
    var wavelengths = RIPPLE_WAVELENGTHS;
    var headings = RIPPLE_HEADINGS;
    var phases = RIPPLE_PHASES;
    var slope = vec2f(0.0);
    var unresolved = 0.0;
    for (var i = 0u; i < RIPPLES; i++) {
        let c = cos(headings[i]);
        let s = sin(headings[i]);
        let along = vec2f(heading.x * c - heading.y * s, heading.x * s + heading.y * c);
        let k = TAU / wavelengths[i];
        // Deep water's ω² = g k, rounded to whole cycles of the clock so its wrap doesn't show.
        let omega = round(sqrt(GRAVITY * k) * CLOCK_WRAP_S / TAU) * TAU / CLOCK_WRAP_S;
        // How far its phase turns from one pixel to the next, the way it runs on screen: drawn
        // while four pixels or more span a wavelength, gone at two.
        let turn = k * max(abs(dot(along, dx)), abs(dot(along, dy)));
        let kept = 1.0 - smoothstep(0.25 * TAU, 0.5 * TAU, turn);
        // Each ripple bends its own way.
        let wa = BEND * sin(f32(i) * 1.7);
        let wb = BEND * cos(f32(i) * 2.3);
        let bend = wa * bend_a.x + wb * bend_b.x;
        let bend_gradient = wa * bend_a.y * BEND_A + wb * bend_b.y * BEND_B;
        let phase = k * dot(along, plane) + bend - omega * view.environment.w + phases[i];
        // The height is (a / k) sin(phase), so its slope is (a / k) cos(phase) times the phase's
        // gradient: k along the ripple, plus the bend's.
        slope += (amplitude * kept / k) * cos(phase) * (k * along + bend_gradient);
        unresolved += (1.0 - kept * kept) * 0.5 * amplitude * amplitude;
    }
    return vec3f(slope, unresolved);
}

// Whitecaps: breaking crests cover W = 3.84e-6 U^3.41 of open sea at a wind of U m/s
// (Monahan and O'Muircheartaigh, 1980): none below about 3 m/s, about 1% at 10 m/s, 4% at 15.
// Each WHITECAP_CELL_M square along the wind may hold a crest at a hashed place and size, as many
// of them as the cover asks: an ellipse lying across the wind, along its wave's crest, more than
// twice as long that way. Each flares and fades
// over WHITECAP_LIFE_S (a whole number of times in the clock's cycle), from its own phase.
// Foam is a bright diffuse surface in place of the mirror: fresh, FOAM_ALBEDO, so that over a
// crest's life (its mean strength 0.245) it gives back about 0.21 of the light, Koepke's (1984)
// effective whitecap reflectance, 0.22.
// Where the cells span under a few pixels they would shimmer, so the water takes their average.
const WHITECAP_CELL_M: f32 = 30.0;
const WHITECAP_LIFE_S: f32 = 6.0;
const WHITECAP_LEAST_WIND: f32 = 3.0;
const FOAM_ALBEDO: f32 = 0.85;
// A crest's half lengths in its cell, along the wind and across it, at its mean size (each is
// 0.7 to 1.1 of it), and the cover a grid of cells gives when every one holds a crest: the
// noise-warped ellipse's area under its soft edge, 0.0410 of the cell over the sizes. At least
// two rotated grids lie over the sea, up to WHITECAP_GRIDS (the cover stops at 6%, about 18 m/s),
// with full [0, 1)^2 cell placement and a 2x2 neighbour check so crests scatter across cell borders
// without forming mid-range rows. Each crest's mean strength over its life is WHITECAP_MEAN_LIFE
// = (1 - exp(-4)) / 4 = 0.2454, so the crests touch Monahan's cover and their foam averages
// Koepke's effective reflectance (0.21) both near and in the sub-pixel far-field mean.
const WHITECAP_ELLIPSE: vec2f = vec2f(0.1, 0.24);
const WHITECAP_FILL: f32 = 0.0410;
const WHITECAP_MEAN_LIFE: f32 = 0.2454;
const WHITECAP_MOST: f32 = 0.06;
const WHITECAP_GRIDS: i32 = 5;

// The share of the water at `plane` under foam, with the wind `wind` on the plane (m/s, towards
// where it blows) and `fetch` its share of the open sea's run; `dx` and `dy` are the plane's
// metres per pixel.
fn whitecaps(plane: vec2f, wind: vec2f, fetch: f32, dx: vec2f, dy: vec2f) -> f32 {
    let speed = length(wind);
    if (fetch <= 0.0 || speed <= WHITECAP_LEAST_WIND) {
        return 0.0;
    }
    let cover = min(3.84e-6 * pow(speed, 3.41), WHITECAP_MOST) * fetch;
    let far_mean = cover * WHITECAP_MEAN_LIFE;
    let cells_per_pixel = max(length(dx), length(dy)) / WHITECAP_CELL_M;
    // Past the fade band smoothstep(0.1, 0.25, cells_per_pixel) == 1.0, so skip the rotated
    // lattice loops entirely on the far sea. No derivatives run inside whitecaps().
    if (cells_per_pixel >= 0.25) {
        return far_mean;
    }
    let wanted = cover / WHITECAP_FILL;
    let grids = clamp(i32(ceil(wanted)), 2, WHITECAP_GRIDS);
    let share = wanted / f32(grids);
    let heading = wind / speed;
    let across = vec2f(-heading.y, heading.x);
    let along = vec2f(dot(plane, heading), dot(plane, across)) / WHITECAP_CELL_M;
    var foam = 0.0;
    var warp = 0.0;
    var have_warp = false;
    for (var k = 0; k < grids; k++) {
        // Rotate each lattice by 0.65 rad (~37 deg) so no grid rows align across layers, while
        // keeping every crest's ellipse aligned across the wind (+/-12 deg).
        let angle = f32(k) * 0.65;
        let gc = cos(angle);
        let gs = sin(angle);
        let q = vec2f(along.x * gc - along.y * gs, along.x * gs + along.y * gc)
            + vec2f(0.37, 0.61) * f32(k);
        let base = vec2i(floor(q));
        let f = fract(q);
        // Max warped crest radius is 0.24 * 1.1 * 1.275 = 0.337 < 0.5, so only the nearest
        // 2x2 cells around `f` can ever reach this pixel.
        let ox = select(1, -1, f.x < 0.5);
        let oy = select(1, -1, f.y < 0.5);
        for (var ix = 0; ix < 2; ix++) {
            for (var iy = 0; iy < 2; iy++) {
                let off = vec2i(select(0, ox, ix == 1), select(0, oy, iy == 1));
                let cell = base + off + vec2i(101 * k, -53 * k);
                if (lattice(cell) >= share) {
                    continue;
                }
                let centre = vec2f(lattice(cell + vec2i(17, 31)), lattice(cell + vec2i(5, -9)));
                let delta_grid = f - (vec2f(off) + centre);
                if (dot(delta_grid, delta_grid) > 0.12) {
                    continue;
                }
                let yaw = (lattice(cell + vec2i(29, -17)) - 0.5) * 0.42;
                let a = -angle + yaw;
                let ca = cos(a);
                let sa = sin(a);
                let local = vec2f(
                    delta_grid.x * ca - delta_grid.y * sa,
                    delta_grid.x * sa + delta_grid.y * ca,
                );
                let size = 0.7 + 0.4 * lattice(cell + vec2i(-7, 41));
                let reach = length(local / (WHITECAP_ELLIPSE * size));
                if (reach >= 1.3) {
                    continue;
                }
                if (!have_warp) {
                    warp = (0.65 * value_noise(plane / 3.5) + 0.35 * value_noise(plane / 1.4 + 13.7) - 0.5)
                        * 0.55;
                    have_warp = true;
                }
                let age = fract(view.environment.w / WHITECAP_LIFE_S + lattice(cell + vec2i(-23, 11)));
                foam = max(foam, (1.0 - smoothstep(0.6, 1.0, reach + warp)) * exp(-4.0 * age));
            }
        }
    }
    return mix(foam, far_mean, smoothstep(0.1, 0.25, cells_per_pixel));
}

// Night windows: every wall a grid of bays along the plane and storeys STOREY_M high (mesh.rs's)
// counted from its building's foundation, each with a pane. LIT_SHARE of them are lit, picked by a
// hash of the cell so the pattern stays put. Window light is warm interior light through glass, of
// the order of 40 nits from an office or a block of flats; an estimate. A house's walls give off a
// share of it (the vertex's `windows`, mesh.rs).
const LIT_SHARE: f32 = 0.35;
// Floors: late in the evening an office or a block of flats is lit floor by floor, a floor where
// people still are mostly lit and the rest mostly dark, not every floor alike. FLOOR_OCCUPIED of
// each building's floors light 0.6 to 0.95 of their panes, the rest 0.05 to 0.3, so the mean stays
// LIT_SHARE. A building is told by its hash (`vs_main`'s `floors`, of what its walls carry alike),
// so a lit floor runs round it; by squares of the plane, floors had broken off at the squares'
// edges. Seen from the harbour at night, downtown's towers had glowed as even tan slabs. Where a
// pixel spans several storeys their shares are averaged over it (FLOOR_FILTER of them at most), so
// a far tower still shows its floors, in bands as wide as a pixel, without shimmering; they had
// given way to their mean past a storey a pixel, and from 3 km downtown's towers read alike.
// Estimates.
const FLOOR_OCCUPIED: f32 = 0.29;
const LIT_FLOOR_SHARE: vec2f = vec2f(0.6, 0.95);
const DARK_FLOOR_SHARE: vec2f = vec2f(0.05, 0.3);
const FLOOR_FILTER: i32 = 8;

// The share of lit panes on `storey` of the building with hash `floors`.
fn floor_share(storey: i32, floors: i32) -> f32 {
    let occupied = lattice(vec2i(storey, floors)) < FLOOR_OCCUPIED;
    let range = select(DARK_FLOOR_SHARE, LIT_FLOOR_SHARE, occupied);
    return mix(range.x, range.y, lattice(vec2i(storey + 7919, floors)));
}
// The floors' share box-filtered over the `w` storeys about `y` (storeys up the wall), at most
// FLOOR_FILTER of them: past that the span's middle ones stand for it.
fn floors_over(y: f32, w: f32, floors: i32) -> f32 {
    let half = 0.5 * clamp(w, 1e-4, f32(FLOOR_FILTER));
    let lo = y - half;
    let hi = y + half;
    let first = i32(floor(lo));
    let last = min(i32(floor(hi)), first + FLOOR_FILTER);
    var sum = 0.0;
    for (var s = first; s <= last; s++) {
        sum += floor_share(s, floors) * max(min(hi, f32(s + 1)) - max(lo, f32(s)), 0.0);
    }
    return sum / (hi - lo);
}
// The facades (mesh.rs's `facade`): a bay's width along the wall, metres, and its pane's place in
// it, as shares of the bay across (x to y) and of the storey up (z to w). Punched windows in a
// masonry wall; ribbon windows, a band of glass along each storey broken by mullions; a curtain
// wall, all glass but its mullions and a spandrel at each slab; and a house's or a big box's
// sparse windows. Estimates.
const FACADE_BAY = array<f32, 4>(3.0, 1.5, 1.5, 4.0);
const FACADE_PANE = array<vec4f, 4>(
    vec4f(0.25, 0.75, 0.3, 0.75),
    vec4f(0.04, 0.96, 0.38, 0.82),
    vec4f(0.04, 0.96, 0.12, 0.96),
    vec4f(0.3, 0.7, 0.35, 0.72),
);
// A curtain wall's frame, its mullions and spandrels, is anodised aluminium and opaque glass: the
// building's colour darkened to this share of it. An estimate.
const CURTAIN_FRAME: f32 = 0.35;
const WINDOW_NITS: f32 = 40.0;
const WINDOW_COLOUR: vec3f = vec3f(1.0, 0.72, 0.42);
// Shopfronts: the street storey of a block with punched or ribbon windows is a shop's along
// SHOP_SHARE of its walls, picked by hash in SHOP_RUN_M stretches, glazed nearly from pavement
// to fascia in SHOP_BAY_M bays. At night most are lit, by their displays, brighter and whiter than
// the rooms over them (some 150 nits). Not on a part standing on a raised base, whose lowest storey
// meets no street, nor on houses, big boxes or curtain walls (glazed to the ground already).
// Estimates.
const SHOP_RUN_M: f32 = 24.0;
const SHOP_SHARE: f32 = 0.5;
const SHOP_BAY_M: f32 = 4.0;
const SHOP_PANE: vec4f = vec4f(0.05, 0.95, 0.05, 0.85);
const SHOP_LIT_SHARE: f32 = 0.85;
const SHOP_NITS: f32 = 150.0;
const SHOP_COLOUR: vec3f = vec3f(1.0, 0.86, 0.7);

// Daytime glass: every pane of the grid is glazed, dark, as the rooms behind give little light
// back by day, and smooth, mirroring the sky and the sun as glass does (the resolve's specular,
// whose dielectric 0.04 at normal incidence is glass's). Estimates.
const GLASS_ALBEDO: vec3f = vec3f(0.03, 0.035, 0.04);
const GLASS_ROUGHNESS: f32 = 0.16;

// How much of the span `w` wide about `x` lies in [a, b] of each unit cell: the window grid box-
// filtered over a pixel's footprint, so a pane's edge is smooth and a mullion under a pixel blends
// in by its width rather than shimmer. Worked about the cell `x` is in, so it keeps its precision
// tens of kilometres from the tile's centre.
fn box_share(x: f32, w: f32, a: f32, b: f32) -> f32 {
    let half = 0.5 * max(w, 1e-4);
    let t = x - floor(x);
    return (cells_in(t + half, a, b) - cells_in(t - half, a, b)) / (2.0 * half);
}
// How much of [0, t] lies in [a, b] of each unit cell.
fn cells_in(t: f32, a: f32, b: f32) -> f32 {
    return floor(t) * (b - a) + clamp(fract(t), a, b) - a;
}

// The window grid of `facade` where a wall with outward `normal` lies at `plane` and `height`,
// `rise` metres up the wall from its foot, its street storey a shop's if `street` allows, its
// floors lit by its building's hash `floors`: how much of the pixel at the point is pane (x), the
// effective night lit share (y), and 1 in a shopfront (z). Where a bay or a storey spans under
// about four pixels, individual panes blend into their floor's share, averaged over the storeys
// the pixel spans (`floors_over`) and past eight storeys a pixel their mean, varied by building
// (~35 m), averaging LIT_SHARE, so distant curtain-wall towers keep building and floor variation
// without shimmering.
// `dx`, `dy`, `dhx` and `dhy` are the plane's and the height's change from one pixel to the next.
// Roofs and floors have no panes.
fn panes(
    plane: vec2f,
    height: f32,
    rise: f32,
    floors: i32,
    normal: vec3f,
    facade: u32,
    street: bool,
    dx: vec2f,
    dy: vec2f,
    dhx: f32,
    dhy: f32,
) -> vec3f {
    if (abs(dot(normal, draw.up.xyz)) > 0.3) {
        return vec3f(0.0);
    }
    let outward = normalize(vec2f(dot(normal, draw.east.xyz), dot(normal, draw.north.xyz)));
    let along = vec2f(-outward.y, outward.x);
    let along_m = dot(plane, along);
    let across_m = dot(plane, outward);
    // A shop's stretch of the street storey, by the wall's line (its offset along its normal) and
    // the stretch along it.
    let stretch = vec2i(i32(floor(along_m / SHOP_RUN_M)), i32(round(across_m)) + 7919);
    let shop = street && (facade == 0u || facade == 1u) && rise >= 0.0 && rise < STOREY_M
        && lattice(stretch) < SHOP_SHARE;
    let bay = select(FACADE_BAY[facade], SHOP_BAY_M, shop);
    let opening = select(FACADE_PANE[facade], SHOP_PANE, shop);
    let cell = vec2f(along_m / bay, height / STOREY_M);
    // Cells to a pixel, along the wall and up it.
    let w = vec2f(max(abs(dot(dx, along)), abs(dot(dy, along))) / bay, max(abs(dhx), abs(dhy)) / STOREY_M);
    let pane = box_share(cell.x, w.x, opening.x, opening.y) * box_share(cell.y, w.y, opening.z, opening.w);
    // This floor's share of lit panes, by its building (`floors`, its hash) and its storey.
    let share = floor_share(i32(floor(cell.y)), floors);
    let lit = select(0.0, 1.0, lattice(vec2i(floor(cell))) < select(share, SHOP_LIT_SHARE, shop));
    let fade = smoothstep(0.15, 0.3, max(w.x, w.y));
    let w_b = max(length(dx), length(dy)) / 35.0;
    let b_keep = 1.0 - smoothstep(0.25, 0.6, w_b);
    let b_noise = value_noise(plane / 35.0 + outward * 0.37) - 0.5;
    // The floors' shares averaged over the storeys the pixel spans; past FLOOR_FILTER of them,
    // their mean.
    let floor_keep = 1.0 - smoothstep(0.5 * f32(FLOOR_FILTER), f32(FLOOR_FILTER), w.y);
    // Averaged only where it shows: not where the panes are drawn one by one (`fade` 0), nor past
    // FLOOR_FILTER storeys a pixel (Antigravity's note). No derivatives are taken in it.
    var floors_seen = LIT_SHARE;
    if (fade > 0.0 && floor_keep > 0.0) {
        floors_seen = floors_over(cell.y, w.y, floors);
    }
    let far_lit = mix(LIT_SHARE, floors_seen, floor_keep) * clamp(1.0 + 1.5 * b_noise * b_keep, 0.35, 1.65);
    return vec3f(pane, mix(lit, select(far_lit, SHOP_LIT_SHARE, shop), fade), select(0.0, 1.0, shop));
}

// Cladding, a wall's own texture between its windows, for the near views: brick in running bond
// on a block of punched windows whose colour is a brick's (its red well over its green and blue),
// US modular brick, a course every 67.7 mm and a brick every 203 mm with 9.5 mm mortar joints, the
// mortar the wall's colour half greyed and a third lighter (a light grey would leave the bricks,
// keeping the wall's mean, a saturated red); and clapboard on a house's or a big box's walls, boards 150 mm high, each
// darker towards its top, in the shadow of the lip of the board above. Box-filtered over the pixel, as
// the window grid is, and set so a wall's mean over them is its mapped colour: from a few pixels a
// course on, the wall is its colour as before. Estimates.
const BRICK_COURSE_M: f32 = 0.0677;
const BRICK_LENGTH_M: f32 = 0.2032;
const MORTAR_M: f32 = 0.0095;
const MORTAR_LIGHTER: f32 = 1.35;
const BOARD_M: f32 = 0.15;
const BOARD_SHADE: f32 = 0.35;
// A hangar's upright ribs of sheet metal, their width and how much darker one side is. Estimates.
const RIB_M: f32 = 0.3;
const RIB_SHADE: f32 = 0.3;
// The mean of the sawtooth fract(x) over [x - w/2, x + w/2].
fn mean_fract(x: f32, w: f32) -> f32 {
    let half = 0.5 * max(w, 1e-4);
    let t = x - floor(x);
    let a = t - half;
    let b = t + half;
    let integral_a = floor(a) * 0.5 + 0.5 * fract(a) * fract(a);
    let integral_b = floor(b) * 0.5 + 0.5 * fract(b) * fract(b);
    return (integral_b - integral_a) / (2.0 * half);
}
// A wall's albedo `albedo` with its cladding, at `plane` and `height` (the storeys' datum, as
// `panes` takes it), facing `normal`, of `facade`; `dx`, `dy`, `dhx` and `dhy` as for `panes`.
fn cladding(
    albedo: vec3f,
    plane: vec2f,
    height: f32,
    normal: vec3f,
    facade: u32,
    hangar: bool,
    dx: vec2f,
    dy: vec2f,
    dhx: f32,
    dhy: f32,
) -> vec3f {
    if (abs(dot(normal, draw.up.xyz)) > 0.3) {
        return albedo;
    }
    let outward = normalize(vec2f(dot(normal, draw.east.xyz), dot(normal, draw.north.xyz)));
    let along_m = dot(plane, vec2f(-outward.y, outward.x));
    let w_along = max(abs(dot(dx, vec2f(-outward.y, outward.x))), abs(dot(dy, vec2f(-outward.y, outward.x))));
    let w_up = max(abs(dhx), abs(dhy));
    if (hangar) {
        return albedo * (1.0 - RIB_SHADE * (mean_fract(along_m / RIB_M, w_along / RIB_M) - 0.5));
    }
    if (facade == 3u) {
        let shade = 1.0 - BOARD_SHADE * (mean_fract(height / BOARD_M, w_up / BOARD_M) - 0.5);
        return albedo * shade;
    }
    let brick = facade == 0u && albedo.r > 1.3 * albedo.g && albedo.r > 1.3 * albedo.b;
    if (!brick) {
        return albedo;
    }
    let course = height / BRICK_COURSE_M;
    let w_course = w_up / BRICK_COURSE_M;
    let bed_share = MORTAR_M / BRICK_COURSE_M;
    let head_share = MORTAR_M / BRICK_LENGTH_M;
    let bed = box_share(course, w_course, 0.0, bed_share);
    // Each course's head joints half a brick on from the last's; once a pixel spans a course
    // or so, their mean.
    let offset = 0.5 * f32(i32(floor(course)) & 1);
    let exact = box_share(along_m / BRICK_LENGTH_M + offset, w_along / BRICK_LENGTH_M, 0.0, head_share);
    let head = mix(exact, head_share, smoothstep(0.3, 0.6, w_course));
    let mortar = bed + (1.0 - bed) * head;
    let mean = bed_share + (1.0 - bed_share) * head_share;
    let grey = vec3f(dot(albedo, vec3f(0.2126, 0.7152, 0.0722)));
    let mortar_albedo = min(mix(albedo, grey, 0.5) * MORTAR_LIGHTER, vec3f(0.8));
    // The brick's own colour, so that with the mortar the wall's mean is its mapped colour.
    let bricks = max((albedo - mean * mortar_albedo) / (1.0 - mean), vec3f(0.0));
    return mix(bricks, mortar_albedo, mortar);
}

// The light a wall gives off at night from its grid `p` (`panes`): a shop's its own, the rooms'
// over it by its building's `share` of the full light.
fn windows(p: vec3f, wall: f32, share: f32) -> vec3f {
    let light = mix(WINDOW_COLOUR * WINDOW_NITS * share, SHOP_COLOUR * SHOP_NITS, p.z);
    return light / NITS_PER_UNIT * (p.y * p.x * wall);
}

// How much of a wall is glass by day at its grid `p`.
fn glazing(p: vec3f, wall: f32) -> f32 {
    return p.x * wall;
}

// Surf where the sea meets the shore, on mesh.rs's strips along it (`distance` 0 at the shore to
// 1 SURF_WIDTH_M out). Swell breaks as it reaches shallow water, so every SURF_PERIOD_S a line of
// foam comes in from the strip's inner part to the shore, leaving foam behind it that fades over
// SURF_TRAIL of the width; the swash keeps the water's edge white. The waves arrive unevenly
// along the shore and the foam lies in patches. There is surf in a calm, from the swell, and more
// under the wind. Where a pixel spans more than a couple of metres, the strip takes the foam's
// mean instead, so it doesn't shimmer. The strip shades as the sea does, its foam mixed in, so
// where there is none it is the sea under it. Estimates. The period divides the clock's cycle, so
// the clock's wrap doesn't show (it was 9 s, two thirds of a wave short of a whole number).
const SURF_PERIOD_S: f32 = 10.0;
const SURF_TRAIL: f32 = 0.2;
const SURF_SWASH: f32 = 0.2;
// The integral over [a, b] of the swash's ramp, 1 at the shore falling to 0 at SURF_SWASH (an
// approximation of its smoothstep's fall), outside the strip nothing.
fn swash_integral(a: f32, b: f32) -> f32 {
    let lo = clamp(a, 0.0, SURF_SWASH);
    let hi = clamp(b, 0.0, SURF_SWASH);
    return (hi - hi * hi / (2.0 * SURF_SWASH)) - (lo - lo * lo / (2.0 * SURF_SWASH));
}

fn surf(distance: f32, across: f32, plane: vec2f, wind: vec2f, dx: vec2f, dy: vec2f) -> f32 {
    let phase = fract(view.environment.w / SURF_PERIOD_S + value_noise(plane / 60.0));
    let crest = 1.0 - phase;
    let behind = distance - crest;
    let breaking = 1.0 - smoothstep(0.6, 0.9, crest);
    let front = breaking * smoothstep(-0.03, 0.0, behind) * exp(-max(behind, 0.0) / SURF_TRAIL);
    let swash = 1.0 - smoothstep(0.0, SURF_SWASH, distance);
    let patches = mix(0.6, 1.0, smoothstep(0.3, 0.7, value_noise(plane / 4.0)));
    let strength = 0.8 + 0.2 * smoothstep(2.0, 10.0, length(wind));
    let foam = clamp((front + swash) * patches * strength, 0.0, 1.0);
    // The pattern's mean over its waves and patches (0.8) and over the pixel, `across` of the
    // strip's width wide about it: the swash, and about 0.15 behind the breakers out to where
    // they start, 0.8 of the width. Where the pixel spans water or land past the strip, no foam.
    let a = distance - 0.5 * across;
    let b = distance + 0.5 * across;
    let breakers = max(min(b, 0.8) - max(a, 0.0), 0.0);
    let mean = min((swash_integral(a, b) + 0.15 * breakers) / max(b - a, 1e-4), 1.0) * 0.8 * strength;
    // Nothing at the strip's outer edge, where the open sea takes over.
    let edge = 1.0 - smoothstep(0.8, 1.0, distance);
    return mix(edge * foam, mean, smoothstep(1.0, 3.0, max(length(dx), length(dy))));
}

@fragment fn fs_main(in: Varyings) -> GBuffer {
    // Before any branch, as derivatives need every pixel: metres of the ripple plane per pixel.
    let dx = dpdx(in.plane);
    let dy = dpdy(in.plane);
    let dhx = dpdx(in.height);
    let dhy = dpdy(in.height);
    // How much of the surf's width a pixel spans.
    let across = fwidth(in.windows);
    var normal = normalize(in.normal);
    var roughness = in.roughness;
    let wind = vec2f(dot(view.environment.xyz, draw.east.xyz), dot(view.environment.xyz, draw.north.xyz));
    // Calm water stays a mirror, exactly as without wind.
    if (in.water > 0.5 && dot(wind, wind) > 0.0) {
        let r = ripples(in.plane, wind, dx, dy);
        normal = normalize(normal - draw.east.xyz * r.x - draw.north.xyz * r.y);
        // GGX's α² grows by the mean square slope of the ripples the pixel can't show.
        roughness = sqrt(sqrt(pow(WATER_ROUGHNESS, 4.0) + r.z));
    }
    // Foam on open water under the wind: diffuse and bright, no mirror.
    var foam = 0.0;
    if (in.water > 0.5) {
        // The surf's strip is the sea too, drawn over it: the open sea's whitecaps, and its surf.
        let fetch = select(in.windows, 1.0, in.surf > 0.5);
        foam = whitecaps(in.plane, wind, fetch, dx, dy);
        if (in.surf > 0.5) {
            foam = max(foam, surf(in.windows, across, in.plane, wind, dx, dy));
        }
    }
    // A building's walls, their window grid: glass by day, some panes lit at night. A surface
    // with no windows' share has none: a bridge's deck (mesh.rs's `decks`).
    let wall = (1.0 - in.water) * step(0.5 / 63.0, in.windows);
    let facade = in.facade & 3u;
    let street = (in.facade & 4u) == 0u;
    let floors = i32(in.facade >> 8u);
    let grid = panes(in.plane, in.height, in.level - in.base, floors, normal, facade, street, dx, dy, dhx, dhy);
    let glass = glazing(grid, wall);
    let framed = wall * select(0.0, 1.0, facade == 2u && abs(dot(normal, draw.up.xyz)) <= 0.3);
    // A hangar's walls are of the sparse style without a windows' share (mesh.rs's `Airside`).
    let hangar = in.water < 0.5 && wall == 0.0 && facade == 3u;
    let clad = select(
        in.albedo,
        cladding(in.albedo, in.plane, in.height, normal, facade, hangar, dx, dy, dhx, dhy),
        wall > 0.0 || hangar,
    );
    var surface = clad * mix(1.0, CURTAIN_FRAME, framed);
    // Rain darkens and smooths roofs, decks and piers, and walls in streaks (view.wgsl's
    // `wet_albedo`, `wet_share`); glass and water have their own. Dry, nothing here runs.
    if (view.detail.y > 0.0 && in.water < 0.5) {
        let wet = clamp(view.detail.y, 0.0, 1.0) * wet_share(dot(normalize(in.normal), draw.up.xyz));
        surface = wet_albedo(surface, wet);
        roughness = wet_roughness(roughness, wet);
    }
    // Snow on roofs, decks and piers as on the ground (view.wgsl's `snow_holds`, `snow_lying`;
    // the weather's or the day's map's, snow_map.wgsl): by their slope, so walls stay bare and
    // steep roofs shed it, and while thin in patches. None on water. Without snow, nothing here
    // runs.
    if (snow_possible() && in.water < 0.5) {
        let cover = snow_cover_at(clip_world(in.current));
        if (cover > 0.0) {
            let patches = 0.5 * value_noise(in.plane / 64.0) + 0.5 * value_noise(in.plane / 16.0);
            let snow = snow_lying(cover, patches) * snow_holds(dot(normalize(in.normal), draw.up.xyz));
            surface = mix(surface, SNOW_ALBEDO, snow);
            roughness = mix(roughness, SNOW_ROUGHNESS, snow);
        }
    }
    var out: GBuffer;
    out.albedo = vec4f(mix(mix(surface, vec3f(FOAM_ALBEDO), foam), GLASS_ALBEDO, glass), 1.0);
    // Keep water's roughness intact on partial foam: `emissive.a` already scales the exposed
    // `(1 - foam)` water mirror linearly to 0 at full foam, so pushing roughness toward 1.0 too
    // double-damped the remaining water's grazing Fresnel reflection into dark specks.
    out.normal = vec4f(normal, mix(roughness, GLASS_ROUGHNESS, glass));
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    // Water and glass reflect as dielectrics do (the resolve's specular); walls and roofs don't
    // ask for it.
    out.emissive = vec4f(0.0, 0.0, 0.0, in.water * (1.0 - foam) + glass);
    // Windows light up as the sun goes down, fully once it is 6 degrees under the horizon.
    let dusk = 1.0 - smoothstep(-0.1, 0.0, normalize(view.sun_local.xyz).z);
    if (dusk > 0.0) {
        out.emissive = vec4f(windows(grid, wall, in.windows) * dusk, out.emissive.a);
    }
    return out;
}

// Streetlamps (lamps.rs), drawn by vfs-render's lamp_pools.wgsl: their light on the surfaces it
// reaches, in the lamp light pass, and the fixtures. Their feet are tile-relative; the draw
// uniform's `lamp` holds the tile's up and the view's radians to a pixel.
@vertex fn vs_light(@builtin(vertex_index) index: u32, lamp: LampIn) -> LampLightOut {
    return lamp_light_volume(index, lamp, draw.origin.xyz + lamp.foot, draw.lamp.xyz);
}
@vertex fn vs_lamp(@builtin(vertex_index) index: u32, lamp: LampIn) -> LampOut {
    return lamp_sprite(index, lamp, draw.origin.xyz + lamp.foot, draw.lamp.xyz, draw.lamp.w);
}

// Trees (trees.rs): each a unit tree, 1 high with a crown 1 in radius, turned, scaled by its
// height and crown, and stood up on its foot along the tile's up. Out to TREE_RANGE_M from the
// eye, dissolving over its last quarter in a dither the temporal pass smooths.
struct TreeIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) crown: f32,
    @location(3) foot: vec3f,
    @location(4) height: f32,
    @location(5) radius: f32,
    @location(6) tint: f32,
    // An index into TREE_GREENS (trees.rs's SPECIES, written in ahead of this file).
    @location(7) species: u32,
    @location(8) turn: f32,
}
struct TreeOut {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) albedo: vec3f,
    @location(2) occlusion: f32,
    @location(3) current: vec4f,
    @location(4) previous: vec4f,
    @location(5) @interpolate(flat) fade: f32,
    @location(6) @interpolate(flat) seed: f32,
    @location(7) crown: f32,
    @location(8) @interpolate(flat) density: f32,
    @location(9) local: vec3f,
}
struct TreeShadowOut {
    @builtin(position) clip: vec4f,
    @location(0) crown: f32,
    @location(1) @interpolate(flat) density: f32,
    @location(2) @interpolate(flat) seed: f32,
    @location(3) local: vec3f,
}
const TREE_RANGE_M: f32 = 4000.0;
// Size of the 3D tree-local cell hashed for bare-crown thinning, metres: holes stay anchored to
// branches in motion and shadow cascades, and TAA averages cells smaller than a pixel.
const TREE_THIN_CELL_M: f32 = 0.25;
// Foliage and bark albedos: a conifer's dark needles, a broadleaf's lighter leaves. Estimates.
const BARK: vec3f = vec3f(0.11, 0.085, 0.06);
// The most of the snow lying around a tree its crown's upper side shows, with full cover: boughs
// hold some, the rest falls through or slides off. An estimate.
const TREE_SNOW: f32 = 0.5;
// The same for a bare broadleaf's crown, all twigs: a little lies along the bigger boughs, and
// the rest is soon shaken off, where needles and leaves hold it (the user's choice, from
// Antigravity's review of snow by date). Crowns between take a share by how bare they are
// (`tree_bareness`); conifers, never bare, keep TREE_SNOW. An estimate.
const TREE_SNOW_BARE: f32 = 0.15;
// How much of the rain's wetness darkens a crown: the terrain's forest's (terrain.wgsl's
// `cover_weather`).
const TREE_WET: f32 = 0.4;
const TREE_NOWHERE: vec4f = vec4f(2.0, 2.0, 2.0, 1.0);

// Hash of a 3D tree-local cell and per-tree seed to [0, 1).
fn tree_cell_hash(local: vec3f, seed: f32) -> f32 {
    let c = vec3i(floor(local / TREE_THIN_CELL_M));
    let s = bitcast<u32>(i32(seed * 4093.0));
    var h = (bitcast<u32>(c.x) * 0x8da6b343u)
        ^ (bitcast<u32>(c.y) * 0xd8163841u)
        ^ (bitcast<u32>(c.z) * 0xcb1ab31fu)
        ^ (s * 0x9e3779b9u);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 16777216.0;
}

// How bare a crown of `density` (`tree_foliage`'s) is: 0 in full leaf, as a conifer always is, to
// 1 with its leaves all fallen.
fn tree_bareness(density: f32) -> f32 {
    return clamp((1.0 - density) / max(1.0 - TREE_BARE_DENSITY, 1e-4), 0.0, 1.0);
}

// Seasonal foliage linear albedo (rgb) and crown density (a, TREE_BARE_DENSITY..=1.0) for
// `species` on `day` (0-based, Jan 1 = 0) at `lat_deg` and `elevation_m` MSL. Mirrors
// `trees::seasonal_foliage` in Rust using the constants generated from `trees.rs`.
fn tree_foliage(species: u32, day: f32, lat_deg: f32, elevation_m: f32, variation: f32, hue: f32) -> vec4f {
    let idx = min(species, TREE_SPECIES - 1u);
    var greens = TREE_GREENS;
    let green = greens[idx];
    if (species < TREE_CONIFERS) {
        return vec4f(green, 1.0);
    }
    let abs_lat = abs(lat_deg);
    let swing = smoothstep(TREE_TROPIC_LOW_DEG, TREE_TROPIC_HIGH_DEG, abs_lat);
    if (swing <= 0.0) {
        return vec4f(green, 1.0);
    }
    let shifted = select(day, day + 182.5, lat_deg < 0.0);
    var doy = shifted - 365.0 * floor(shifted / 365.0);
    let d_lat = clamp(abs_lat - TREE_REF_LAT_DEG, -TREE_LAT_CLAMP_DEG, TREE_LAT_CLAMP_DEG);
    let elev_hm = max(elevation_m, 0.0) / 100.0;
    let jitter = (variation - 0.5) * TREE_TIMING_JITTER_DAYS;
    let spring_shift = TREE_SPRING_DAYS_PER_DEG * d_lat + TREE_SPRING_DAYS_PER_100M * elev_hm + jitter;
    let autumn_shift = -TREE_AUTUMN_DAYS_PER_DEG * d_lat - TREE_AUTUMN_DAYS_PER_100M * elev_hm + jitter;
    var phenos = TREE_PHENOLOGY;
    let ph = phenos[idx];
    let leaf_span = ph.y - ph.x;
    let autumn_span = ph.w - ph.z;
    var t_green = ph.y + spring_shift;
    var t_autumn = ph.z + autumn_shift;
    if (t_green > t_autumn - 10.0) {
        let mid = 0.5 * (t_green + t_autumn);
        t_green = mid - 5.0;
        t_autumn = mid + 5.0;
    }
    let t_leaf = t_green - leaf_span;
    let t_bare = t_autumn + autumn_span;
    let t_peak = t_autumn + 0.45 * autumn_span;
    if (doy < t_leaf) {
        doy += 365.0;
    }
    let spring_t = smoothstep(t_leaf, t_green, doy);
    let turn = smoothstep(t_autumn, t_peak, doy);
    let drop = smoothstep(t_peak, t_bare, doy);
    let spring_green = green * vec3f(1.15, 1.12, 0.85);
    let leaf_green = mix(spring_green, green, spring_t);
    var aut_a = TREE_AUTUMN_A;
    var aut_b = TREE_AUTUMN_B;
    let autumn_col = mix(aut_a[idx], aut_b[idx], clamp(hue, 0.0, 1.0));
    let foliage_col = mix(leaf_green, autumn_col, turn);
    let foliage = spring_t * (1.0 - drop);
    let seasonal_albedo = mix(TREE_BARE_TWIG, foliage_col, foliage);
    let seasonal_density = mix(TREE_BARE_DENSITY, 1.0, foliage);
    return vec4f(mix(green, seasonal_albedo, swing), mix(1.0, seasonal_density, swing));
}

// The tree's east and north round its trunk, turned by its own turn, and its up: the ripple
// plane's. The plane moves once the eye is 50 km from where it was fixed, so a tree within its
// 4 km range stands at most some 54 km from it, where the up turns by half a degree: its top
// leans some 17 cm on 20 m.
fn tree_axes(tree: TreeIn) -> mat3x3f {
    let c = cos(tree.turn);
    let s = sin(tree.turn);
    let east = draw.east.xyz;
    let north = draw.north.xyz;
    return mat3x3f(east * c + north * s, north * c - east * s, draw.up.xyz);
}

// The vertex relative to `tree.foot` in the tree's own metric axes.
fn tree_local(tree: TreeIn) -> vec3f {
    return vec3f(tree.position.xy * tree.radius, tree.position.z * tree.height);
}

// Where this vertex of the tree lies, eye-relative.
fn tree_world(tree: TreeIn) -> vec3f {
    return draw.origin.xyz + tree.foot + tree_axes(tree) * tree_local(tree);
}

@vertex fn vs_tree(tree: TreeIn) -> TreeOut {
    var out: TreeOut;
    let local = tree_local(tree);
    let axes = tree_axes(tree);
    let foot = draw.origin.xyz + tree.foot;
    let world = foot + axes * local;
    out.fade = 1.0 - smoothstep(0.75 * TREE_RANGE_M, TREE_RANGE_M, length(foot));
    out.seed = fract(tree.turn * 7.31);
    out.crown = tree.crown;
    out.density = 1.0;
    out.local = local;
    if (out.fade <= 0.0) {
        out.clip = TREE_NOWHERE;
        return out;
    }
    out.clip = view.view_proj * vec4f(world, 1.0);
    out.current = out.clip;
    out.previous = view.prev_view_proj * vec4f(world, 1.0);
    // The scaled shape's normal: by the inverse of its scale. Foliage lit as a soft mass, so its
    // normals lean towards the sky.
    let n = normalize(axes * (tree.normal / vec3f(tree.radius, tree.radius, tree.height)));
    out.normal = normalize(mix(n, axes[2], 0.3 * tree.crown));
    let elevation_m = draw.season.z + dot(tree.foot, draw.lamp.xyz);
    let foliage = tree_foliage(
        tree.species,
        draw.season.x,
        draw.season.y,
        elevation_m,
        fract(tree.turn * 13.37),
        fract(tree.turn * 23.17),
    );
    out.density = foliage.a;
    out.albedo = mix(BARK, foliage.rgb * tree.tint, tree.crown);
    // Inner and lower foliage is shaded by the rest; bare twig crowns let more sky light through.
    let bare = tree_bareness(foliage.a);
    out.occlusion = mix(0.5, mix(mix(0.55, 0.72, bare), 1.0, tree.position.z), tree.crown);
    return out;
}

// Into the sun's cascades, depth-only (no fragment stage): used for conifers and for broadleaf
// draws where every tree on the tile is in full leaf, keeping early depth enabled.
@vertex fn vs_tree_shadow_solid(tree: TreeIn) -> @builtin(position) vec4f {
    if (length(draw.origin.xyz + tree.foot) > TREE_RANGE_M) {
        return TREE_NOWHERE;
    }
    return view.view_proj * vec4f(tree_world(tree), 1.0);
}

// Into the sun's cascades when a tile's broadleaves can thin: discards bare crown cells with the
// same tree-local hash as `fs_tree`, keeping trunks solid.
@vertex fn vs_tree_shadow(tree: TreeIn) -> TreeShadowOut {
    var out: TreeShadowOut;
    out.crown = tree.crown;
    out.density = 1.0;
    out.seed = fract(tree.turn * 7.31);
    out.local = tree_local(tree);
    if (length(draw.origin.xyz + tree.foot) > TREE_RANGE_M) {
        out.clip = TREE_NOWHERE;
        return out;
    }
    out.clip = view.view_proj * vec4f(tree_world(tree), 1.0);
    if (tree.species >= TREE_CONIFERS) {
        let elevation_m = draw.season.z + dot(tree.foot, draw.lamp.xyz);
        out.density = tree_foliage(
            tree.species,
            draw.season.x,
            draw.season.y,
            elevation_m,
            fract(tree.turn * 13.37),
            fract(tree.turn * 23.17),
        ).a;
    }
    return out;
}

@fragment fn fs_tree_shadow(in: TreeShadowOut) {
    if (in.crown > 0.5 && in.density < 1.0 && tree_cell_hash(in.local, in.seed) > in.density) {
        discard;
    }
}

@fragment fn fs_tree(in: TreeOut) -> GBuffer {
    // Beyond three quarters of the range, screen-space dither as before; on thinning broadleaf
    // crowns (never trunks), 3D tree-local cell discard anchored to the branches.
    if (in.fade < 1.0 && lattice(vec2i(in.clip.xy) + vec2i(i32(in.seed * 977.0), 0)) > in.fade) {
        discard;
    }
    if (in.crown > 0.5 && in.density < 1.0 && tree_cell_hash(in.local, in.seed) > in.density) {
        discard;
    }
    var out: GBuffer;
    let normal = normalize(in.normal);
    var albedo = in.albedo;
    var roughness = 0.9;
    // Wet crowns, darkened as the terrain's forest is (TREE_WET of the rain's wetness: leaves shed
    // most of it).
    if (view.detail.y > 0.0) {
        let wet = TREE_WET * clamp(view.detail.y, 0.0, 1.0);
        albedo = wet_albedo(albedo, wet);
        roughness = wet_roughness(roughness, wet);
    }
    // Snow on the crowns' upper sides, where boughs hold it: TREE_SNOW of the snow at most, less
    // on bare twigs (TREE_SNOW_BARE), the rest falls through or off, under a cover that grows
    // with the weather's or the day's map's (snow_map.wgsl).
    if (snow_possible()) {
        let up = vec3f(view.ecef_to_local[0].z, view.ecef_to_local[1].z, view.ecef_to_local[2].z);
        let cover = snow_cover_at(clip_world(in.current));
        let hold = mix(TREE_SNOW, TREE_SNOW_BARE, tree_bareness(in.density));
        let snow = hold * cover * smoothstep(0.3, 0.9, dot(normal, up));
        albedo = mix(albedo, SNOW_ALBEDO, snow);
        roughness = mix(roughness, SNOW_ROUGHNESS, snow);
    }
    out.albedo = vec4f(albedo, in.occlusion);
    out.normal = vec4f(normal, roughness);
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    out.emissive = vec4f(0.0);
    return out;
}

// Roads (roads.rs), laid as decals by the renderer's decal stage. Each segment is a capsule
// `half` wide about the line from `start` to `end` on the ground, drawn as the back of a box
// ROAD_BOX_M (roads.rs's) above and below that line, from `half` before its start to `half` past
// its end. At each pixel the road finds the surface the G-buffer holds there (group 2) and lies
// on it if it is in the capsule, within the box, faces up and asks for no mirror (water and
// glass do). It fades out over ROAD_FADE_M, past which the photograph's own roads carry it, and
// where it spans under a few pixels. Estimates.
const ROAD_FADE_M: vec2f = vec2f(1500.0, 2500.0);
// Linear albedos. Asphalt by class rank (roads.rs): cycleways, paved tracks, service drives and
// alleys (lighter, patched), residential streets (weathered), then tertiary to motorway (darker,
// newer surfacing), and a tramway's street. Footways' concrete, pedestrian paving, a railway's
// ballast, its sleepers and its rails; dirt for unpaved ways; the markings' yellow and white
// paint.
const ROAD_ASPHALT = array<vec3f, 10>(
    vec3f(0.10, 0.10, 0.095),
    vec3f(0.12, 0.115, 0.11),
    vec3f(0.12, 0.12, 0.115),
    vec3f(0.10, 0.10, 0.095),
    vec3f(0.085, 0.085, 0.083),
    vec3f(0.08, 0.08, 0.078),
    vec3f(0.075, 0.075, 0.073),
    vec3f(0.07, 0.07, 0.068),
    vec3f(0.07, 0.07, 0.068),
    vec3f(0.10, 0.10, 0.095),
);
const ROAD_CONCRETE: vec3f = vec3f(0.26, 0.25, 0.23);
const ROAD_PAVING: vec3f = vec3f(0.22, 0.20, 0.18);
const ROAD_BALLAST: vec3f = vec3f(0.19, 0.17, 0.15);
const ROAD_SLEEPER: vec3f = vec3f(0.11, 0.10, 0.09);
const ROAD_RAIL: vec3f = vec3f(0.30, 0.30, 0.31);
const ROAD_DIRT: vec3f = vec3f(0.17, 0.14, 0.10);
// Wet from rain (the view's wetness, as the airport's pavement takes it): asphalt and dirt give
// back about half the light, sealed paint a little less; `fs_road_wet` makes them smooth and
// mirroring.
const ROAD_WET_DARKENING: f32 = 0.55;
const ROAD_WET_PAINT_DARKENING: f32 = 0.85;
const ROAD_YELLOW: vec3f = vec3f(0.45, 0.30, 0.04);
const ROAD_WHITE: vec3f = vec3f(0.60, 0.60, 0.58);
// Lines 0.12 m wide (4 to 6 inches); a double centre line's two 0.3 m apart; edge lines 0.4 m in
// from the paved edge, or at a one-way roadway's travelled way; lanes 3.3 m; dashes 3 m in every
// 12 (10 feet in 40).
const ROAD_LINE_M: f32 = 0.12;
const ROAD_LANE_M: f32 = 3.3;
const ROAD_DASH: vec2f = vec2f(3.0, 12.0);
// Standard gauge, 1.435 m between the rails' inner faces, their heads 0.07 m wide; sleepers
// 2.6 m long and 0.25 m wide, every 0.6 m.
const RAIL_GAUGE_M: f32 = 1.435;
const RAIL_HEAD_M: f32 = 0.07;
const RAIL_SLEEPER: vec3f = vec3f(2.6, 0.25, 0.6);

@group(2) @binding(0) var decal_emissive: texture_2d<f32>;
@group(2) @binding(1) var decal_normal: texture_2d<f32>;
@group(2) @binding(2) var decal_depth: texture_depth_2d;

struct RoadIn {
    @location(0) start: vec3f,
    @location(1) half: f32,
    @location(2) end: vec3f,
    @location(3) along: f32,
    @location(4) kind: u32,
}
struct RoadOut {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) start: vec3f,
    @location(1) @interpolate(flat) half: f32,
    @location(2) @interpolate(flat) end: vec3f,
    @location(3) @interpolate(flat) along: f32,
    @location(4) @interpolate(flat) kind: u32,
}

// A box corner, bit 0 its end, bit 1 its side, bit 2 above or below the line.
@vertex fn vs_road(@builtin(vertex_index) corner: u32, road: RoadIn) -> RoadOut {
    let up = draw.lamp.xyz;
    let start = draw.origin.xyz + road.start;
    let end = draw.origin.xyz + road.end;
    let d = end - start;
    let flat = d - up * dot(d, up);
    let dir = flat / max(length(flat), 1e-4);
    let side = cross(up, dir);
    let c = vec3f(f32(corner & 1u), f32((corner >> 1u) & 1u), f32((corner >> 2u) & 1u)) * 2.0 - 1.0;
    let base = select(start - dir * road.half, end + dir * road.half, c.x > 0.0);
    var out: RoadOut;
    out.clip = view.view_proj * vec4f(base + side * (c.y * road.half) + up * (c.z * ROAD_BOX_M), 1.0);
    out.start = start;
    out.end = end;
    out.half = road.half;
    out.along = road.along;
    out.kind = road.kind;
    return out;
}

// The share of a pixel `pixel` wide about `at` that the band from `a` to `b` covers.
fn band(at: f32, pixel: f32, a: f32, b: f32) -> f32 {
    let p = max(pixel, 1e-4);
    return max(min(at + 0.5 * p, b) - max(at - 0.5 * p, a), 0.0) / p;
}

// A line ROAD_LINE_M wide across the road at `centre`.
fn road_line(v: f32, dv: f32, centre: f32) -> f32 {
    return band(v, dv, centre - 0.5 * ROAD_LINE_M, centre + 0.5 * ROAD_LINE_M);
}

// Stripes `on` long every `period` along the road at `along`; where one spans under a couple of
// pixels, their mean.
fn road_stripes(along: f32, du: f32, on: f32, period: f32) -> f32 {
    let f = fract(along / period) * period;
    var covered = 0.0;
    for (var k = -1; k <= 1; k++) {
        let a = f32(k) * period;
        covered += band(f, du, a, a + on);
    }
    return mix(min(covered, 1.0), on / period, smoothstep(0.25, 0.5, du / on));
}

// The road's dashed lines.
fn road_dashes(along: f32, du: f32) -> f32 {
    return road_stripes(along, du, ROAD_DASH.x, ROAD_DASH.y);
}

// A railway's two rails across it, by their heads.
fn rails(v: f32, dv: f32) -> f32 {
    let c = 0.5 * (RAIL_GAUGE_M + RAIL_HEAD_M);
    let h = 0.5 * RAIL_HEAD_M;
    return band(v, dv, -c - h, -c + h) + band(v, dv, c - h, c + h);
}

// Where the surface at a pixel lies against a road segment: the surface's eye-relative point, how
// far along the segment's line (from its start) and across it (left positive), how far over the
// line, the line's level length, and how far out of the segment's capsule's spine.
struct RoadPlace {
    point: vec3f,
    u: f32,
    v: f32,
    rise: f32,
    run: f32,
    reach: f32,
}

fn road_place(in: RoadOut, depth: f32, size: vec2f) -> RoadPlace {
    let ndc = vec2f(in.clip.x / size.x * 2.0 - 1.0, 1.0 - in.clip.y / size.y * 2.0);
    let w = view.inv_view_proj * vec4f(ndc, depth, 1.0);
    var p: RoadPlace;
    p.point = w.xyz / w.w;
    let up = draw.lamp.xyz;
    let d = in.end - in.start;
    let level = d - up * dot(d, up);
    // Never zero, even for a piece whose ends round to one point in single floats.
    p.run = max(length(level), 1e-4);
    let dir = level / p.run;
    let rel = p.point - in.start;
    p.u = dot(rel, dir);
    p.v = dot(rel, cross(up, dir));
    p.rise = dot(rel, up) - clamp(p.u / p.run, 0.0, 1.0) * dot(d, up);
    p.reach = length(vec2f(p.u - clamp(p.u, 0.0, p.run), p.v));
    return p;
}

// How much of the pixel the road covers, soft over a pixel at its edge, fading out with distance
// and where it spans few pixels.
fn road_cover(in: RoadOut, p: RoadPlace, dv: f32) -> f32 {
    let edge = clamp((in.half - p.reach) / max(dv, 0.02), 0.0, 1.0);
    let far = 1.0 - smoothstep(ROAD_FADE_M.x, ROAD_FADE_M.y, length(p.point));
    let seen = smoothstep(1.0, 3.0, 2.0 * in.half / max(dv, 1e-3));
    return edge * far * seen;
}

@fragment fn fs_road(in: RoadOut) -> @location(0) vec4f {
    let coord = vec2i(in.clip.xy);
    let depth = textureLoad(decal_depth, coord, 0);
    let place = road_place(in, depth, vec2f(textureDimensions(decal_depth)));
    let point = place.point;
    let u = place.u;
    let v = place.v;
    let run = place.run;
    let reach = place.reach;
    let up = draw.lamp.xyz;
    // How far the surface's place along and across the road moves from one pixel to the next,
    // before any pixel is left out.
    let du = fwidth(u);
    let dv = fwidth(v);
    if (depth <= 0.0) {
        discard;
    }
    if (reach > in.half || abs(place.rise) > ROAD_BOX_M) {
        discard;
    }
    let normal = normalize(textureLoad(decal_normal, coord, 0).xyz);
    if (dot(normal, up) < 0.7 || textureLoad(decal_emissive, coord, 0).a > 0.0) {
        discard;
    }
    let rank = in.kind & 15u;
    let markings = (in.kind >> 4u) & 15u;
    let unpaved = ((in.kind >> 8u) & 1u) == 1u;
    let material = (in.kind >> 10u) & 3u;
    // Grain anchored to the ground: patches over a metre and a half and stones over 0.4 m, each
    // fading where a pixel spans it.
    let at = point - draw.origin.xyz;
    let plane = vec2f(dot(draw.east.xyz, at) + draw.east.w, dot(draw.north.xyz, at) + draw.north.w);
    let pixel = max(du, dv);
    let grain = (value_noise(plane / 1.5) - 0.5) * (1.0 - smoothstep(0.4, 1.5, pixel))
        + (value_noise(plane / 0.4) - 0.5) * (1.0 - smoothstep(0.1, 0.4, pixel));
    var base = ROAD_ASPHALT[min(rank, 9u)];
    if (material == 1u) {
        base = ROAD_CONCRETE;
    } else if (material == 2u) {
        base = ROAD_PAVING;
    } else if (material == 3u) {
        base = ROAD_BALLAST;
    }
    let coarse = unpaved || material == 3u;
    var colour = select(base, ROAD_DIRT, unpaved) * (1.0 + grain * select(0.3, 0.6, coarse));
    // Markings, measured across from the line (left of the way it runs positive) and along it,
    // on past its ends, so where the next segment's cap covers this one's end its dashes and
    // sleepers run on in step.
    let along = in.along + u;
    let edge = in.half - 0.4;
    var yellow = 0.0;
    var white = 0.0;
    if (markings == 1u) {
        yellow = road_line(v, dv, 0.0) * road_dashes(along, du);
    } else if (markings == 2u) {
        yellow = road_line(v, dv, -0.15) + road_line(v, dv, 0.15);
        white = road_line(v, dv, -edge) + road_line(v, dv, edge);
    } else if (markings == 3u) {
        // One way: the travelled way's lanes centred on the line, the yellow edge on its left.
        let lanes = max(floor((2.0 * in.half - 0.6) / ROAD_LANE_M), 1.0);
        let way = 0.5 * lanes * ROAD_LANE_M;
        let left = select(1.0, -1.0, ((in.kind >> 9u) & 1u) == 1u);
        yellow = road_line(v, dv, left * way);
        white = road_line(v, dv, -left * way);
        for (var k = 1.0; k < lanes; k += 1.0) {
            white += road_line(v, dv, -way + k * ROAD_LANE_M) * road_dashes(along, du);
        }
    } else if (markings == 6u) {
        // A crosswalk, its line across the street: bars along the traffic from kerb to kerb.
        white = road_stripes(along, du, CROSSWALK_BAR_M, 2.0 * CROSSWALK_BAR_M) * band(u, du, 0.0, run);
    } else if (markings == 7u) {
        // A stop line, its line across the lanes it stops: solid from end to end.
        white = band(u, du, 0.0, run);
    }
    colour = mix(colour, ROAD_YELLOW, min(yellow, 1.0));
    colour = mix(colour, ROAD_WHITE, min(white, 1.0));
    // A railway's sleepers on its ballast and its rails on them; a tramway's rails alone.
    var steel = 0.0;
    if (markings == 4u) {
        let sleepers = band(v, dv, -0.5 * RAIL_SLEEPER.x, 0.5 * RAIL_SLEEPER.x)
            * road_stripes(along, du, RAIL_SLEEPER.y, RAIL_SLEEPER.z);
        colour = mix(colour, ROAD_SLEEPER, sleepers);
        steel = rails(v, dv);
    } else if (markings == 5u) {
        steel = rails(v, dv);
    }
    colour = mix(colour, ROAD_RAIL, min(steel, 1.0));
    let paint = min(yellow + white, 1.0);
    let wet = clamp(view.detail.y, 0.0, 1.0);
    colour *= mix(1.0, mix(ROAD_WET_DARKENING, ROAD_WET_PAINT_DARKENING, paint), wet);
    var cover = road_cover(in, place, dv);
    // A tramway shows only its rails, set in the street, and a crosswalk and a stop line only
    // their paint.
    if (markings == 5u) {
        cover *= min(steel, 1.0);
    } else if (markings == 6u || markings == 7u) {
        cover *= min(white, 1.0);
    }
    return vec4f(colour, cover);
}

// A road's wet finish in the rain (the renderer's wet decal stage, which binds only the depth
// at group 2): smooth, at the airport's wet roughness, and asking for the mirror's reflection
// as wet pavement does, where the ground faces up (told from the depth, as the normal is being
// written).
const ROAD_WET_ROUGHNESS: f32 = 0.2;
@group(2) @binding(0) var wet_depth: texture_depth_2d;
struct WetFinish {
    @location(0) normal: vec4f,
    @location(1) emissive: vec4f,
}
@fragment fn fs_road_wet(in: RoadOut) -> WetFinish {
    let coord = vec2i(in.clip.xy);
    let depth = textureLoad(wet_depth, coord, 0);
    let place = road_place(in, depth, vec2f(textureDimensions(wet_depth)));
    let dv = fwidth(place.v);
    // The surface's normal turned towards the eye, at the origin, so a bridge deck's underside,
    // seen from below within the road's box, faces down and stays dry (Antigravity's review).
    let n = normalize(cross(dpdx(place.point), dpdy(place.point)));
    let facing = dot(select(n, -n, dot(n, place.point) > 0.0), draw.lamp.xyz);
    // Written so a NaN facing (a quad straddling the sky, its point at infinity) is discarded too.
    if (depth <= 0.0 || place.reach > in.half || abs(place.rise) > ROAD_BOX_M || !(facing >= 0.7)) {
        discard;
    }
    // A tramway's rails and a crosswalk's or stop line's paint are the street's, wet with it; a
    // dirt track and a railway's ballast darken in the rain but don't take wet asphalt's mirror.
    let markings = (in.kind >> 4u) & 15u;
    let unpaved = ((in.kind >> 8u) & 1u) == 1u;
    let material = (in.kind >> 10u) & 3u;
    if (markings >= 5u || unpaved || material == 3u) {
        discard;
    }
    let wet = clamp(view.detail.y, 0.0, 1.0) * road_cover(in, place, dv);
    var out: WetFinish;
    out.normal = vec4f(0.0, 0.0, 0.0, mix(1.0, ROAD_WET_ROUGHNESS, wet));
    out.emissive = vec4f(0.0, 0.0, 0.0, wet);
    return out;
}

// Traffic at night (roads.rs's segments, in the transparent pass): on each road from residential
// streets to motorways, the cars in each segment, each a headlight and a taillight drawn as the
// streetlamps' fixtures are (fs_lamp). Cars stand along the road at a spacing by its class with
// gaps, measured on the road's own distance along its line, which runs on from segment to
// segment, and move with the clock at its speed: on the right of a two-way road each way, or
// all one way on a one-way road, across its lanes. The pattern repeats every `TRAFFIC_CYCLE`
// cars and the speed is set so the clock's cycle moves it a whole number of them, so it runs on
// when the clock wraps. Lights come on as the streetlamps' do. Densities, speeds and candela are
// estimates: a car's two low beams some 2 000 cd towards the road ahead, its tail lamps 30.
const TRAFFIC_CARS: u32 = 3u;
// Mean spacing, metres, and speed, m/s, by class rank (residential to motorway).
const TRAFFIC_SPACING = array<f32, 9>(1.0, 1.0, 1.0, 400.0, 180.0, 110.0, 80.0, 60.0, 45.0);
const TRAFFIC_SPEED = array<f32, 9>(1.0, 1.0, 1.0, 10.0, 13.0, 15.0, 17.0, 22.0, 28.0);
const TRAFFIC_HEAD_CD: f32 = 2000.0;
const TRAFFIC_TAIL_CD: f32 = 30.0;
const TRAFFIC_HEAD: vec3f = vec3f(1.0, 0.93, 0.8);
const TRAFFIC_TAIL: vec3f = vec3f(1.0, 0.04, 0.02);
// The lights' height over the road, how far ahead and behind the car's middle, and their lens.
const TRAFFIC_LAMP_M: vec3f = vec3f(0.7, 2.0, 0.25);

// A light's intensity towards the eye as a share of its peak, by the cosine `c` between the way
// it shines and the way to the eye: a beam ahead, a little light to the side and none behind.
fn traffic_lobe(c: f32) -> f32 {
    return 0.03 + 0.97 * pow(max(c, 0.0), 4.0);
}

@vertex fn vs_traffic(@builtin(vertex_index) index: u32, road: RoadIn) -> LampOut {
    var out: LampOut;
    out.corner = lamp_corner(index % 6u);
    out.colour = vec3f(0.0);
    out.clip = LAMP_NOWHERE;
    let rank = road.kind & 15u;
    let unpaved = ((road.kind >> 8u) & 1u) == 1u;
    let oneway = ((road.kind >> 12u) & 1u) == 1u;
    let tail = ((index / 6u) & 1u) == 1u;
    let car = (index / 12u) % TRAFFIC_CARS;
    let back = index / (12u * TRAFFIC_CARS) == 1u;
    let dusk = 1.0 - smoothstep(-0.07, -0.035, normalize(view.sun_local.xyz).z);
    if (rank < 3u || rank > 8u || unpaved || dusk <= 0.0 || (oneway && back)) {
        return out;
    }
    let up = draw.lamp.xyz;
    let start = draw.origin.xyz + road.start;
    let d = draw.origin.xyz + road.end - start;
    let level = d - up * dot(d, up);
    let run = max(length(level), 1e-4);
    let dir = level / run;
    // Which way this stream runs along the line: the second stream of a two-way road, or a
    // one-way road's against its line, runs back.
    let reversed = ((road.kind >> 9u) & 1u) == 1u;
    let way = select(1.0, -1.0, back || (oneway && reversed));
    let spacing = TRAFFIC_SPACING[rank];
    let cycle = max(round(CLOCK_WRAP_S * TRAFFIC_SPEED[rank] / spacing), 1.0);
    let shift = view.environment.w * cycle * spacing / CLOCK_WRAP_S * way;
    // The cars of the stream in this segment, by their index along the road.
    let n = i32(floor((road.along - shift) / spacing)) + i32(car);
    let key = vec2i(((n % i32(cycle)) + i32(cycle)) % i32(cycle), select(17, 29, back));
    if (lattice(key) > 0.7) {
        return out;
    }
    let s = f32(n) * spacing + shift + 0.6 * spacing * lattice(key + vec2i(0, 101));
    if (s < road.along || s >= road.along + run) {
        return out;
    }
    // On the right of the way it runs (the segment's side is its left), or anywhere across a
    // one-way road's lanes.
    let side = cross(up, dir);
    let lane = select(-way * 0.5 * road.half, (lattice(key + vec2i(0, 211)) - 0.5) * max(2.0 * road.half - 3.0, 0.0), oneway);
    let heading = dir * way;
    let middle = start + dir * (s - road.along) + side * lane + up * TRAFFIC_LAMP_M.x;
    let shines = select(heading, -heading, tail);
    let at = middle + shines * TRAFFIC_LAMP_M.y;
    let distance = max(length(at), 1.0);
    let per_pixel = draw.lamp.w;
    let shown = clamp(TRAFFIC_LAMP_M.z / (distance * per_pixel), 2.0, 24.0);
    let half = 0.5 * shown * distance * per_pixel;
    let towards = at / distance;
    let across = normalize(cross(towards, select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(towards.z) > 0.9)));
    let top = cross(across, towards);
    out.clip = view.view_proj * vec4f(at + (across * out.corner.x + top * out.corner.y) * half, 1.0);
    let candela = select(TRAFFIC_HEAD_CD, TRAFFIC_TAIL_CD, tail);
    let colour = select(TRAFFIC_HEAD, TRAFFIC_TAIL, tail);
    let spread = max(half, 0.5 * TRAFFIC_LAMP_M.z);
    let intensity = candela / NITS_PER_UNIT * traffic_lobe(dot(shines, -towards)) * dusk;
    out.colour = colour * intensity * fog_through(at) / (SPRITE_PROFILE * spread * spread);
    return out;
}
