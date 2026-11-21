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
    // Its height along the plane's up, metres, for the storeys of the night windows.
    @location(7) height: f32,
    // The share of the night windows' full light its building gives off (mesh.rs), by height.
    @location(8) windows: f32,
}
struct GBuffer {
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}
@vertex fn vs_main(vertex: Vertex) -> Varyings {
    let world = draw.origin.xyz + vertex.position;
    var out: Varyings;
    out.clip = view.view_proj * vec4f(world, 1.0);
    out.current = out.clip;
    out.previous = view.prev_view_proj * vec4f(world, 1.0);
    out.normal = vertex.normal.xyz;
    out.albedo = vertex.albedo.rgb;
    out.water = select(0.0, 1.0, vertex.normal.w > 0.5);
    out.roughness = select(0.9, WATER_ROUGHNESS, vertex.normal.w > 0.5);
    out.plane = vec2f(
        dot(draw.east.xyz, vertex.position) + draw.east.w,
        dot(draw.north.xyz, vertex.position) + draw.north.w,
    );
    out.height = dot(draw.up.xyz, vertex.position) + draw.up.w;
    out.windows = vertex.albedo.a;
    return out;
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

// The water's slope on the ripple plane (east and north) under `wind` (m/s on the plane, towards
// where it blows), and the mean square slope of the ripples the pixel can't show, which roughen
// it instead. `dx` and `dy` are the plane's metres per pixel across and down the screen.
fn ripples(plane: vec2f, wind: vec2f, dx: vec2f, dy: vec2f) -> vec3f {
    let speed = length(wind);
    let heading = wind / speed;
    // Equal shares of the wind's slope variance, as equal steps of log length carry about equal
    // slope: a sinusoid of slope amplitude a carries a²/2. The gusts average 1, from 0.5 to 1.5.
    let gusts = 0.5 + 0.7 * value_noise(plane / GUST_M.x) + 0.3 * value_noise(plane / GUST_M.y + 17.3);
    let amplitude = gusts * sqrt(2.0 * SLOPE_VARIANCE_PER_WIND * speed / f32(RIPPLES));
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

// Night windows: every wall a grid of bays BAY_M wide and storeys STOREY_M high, counted from a
// datum on the plane, each with a pane in its middle. LIT_SHARE of them are lit, picked by a hash
// of the cell so the pattern stays put. Window light is warm interior light through glass, of the
// order of 40 nits from an office or a block of flats; an estimate. A house's walls give off a
// share of it (the vertex's `windows`, mesh.rs).
const BAY_M: f32 = 3.0;
const STOREY_M: f32 = 3.2;
const LIT_SHARE: f32 = 0.35;
const PANE: vec4f = vec4f(0.25, 0.75, 0.3, 0.75);
const WINDOW_NITS: f32 = 40.0;
const WINDOW_COLOUR: vec3f = vec3f(1.0, 0.72, 0.42);

// The light a wall with outward `normal` gives off at night where it lies at `plane` and
// `height`. `dx`, `dy`, `dhx` and `dhy` are the plane's and the height's change from one pixel to
// the next. Where a bay spans under about four pixels the panes would shimmer, so the wall gives
// off their average instead. Roofs and floors give off nothing.
fn windows(plane: vec2f, height: f32, normal: vec3f, dx: vec2f, dy: vec2f, dhx: f32, dhy: f32) -> vec3f {
    if (abs(dot(normal, draw.up.xyz)) > 0.3) {
        return vec3f(0.0);
    }
    let outward = normalize(vec2f(dot(normal, draw.east.xyz), dot(normal, draw.north.xyz)));
    let along = vec2f(-outward.y, outward.x);
    let cell = vec2f(dot(plane, along) / BAY_M, height / STOREY_M);
    let f = fract(cell);
    let lit = select(0.0, 1.0, lattice(vec2i(floor(cell))) < LIT_SHARE);
    let pane = step(PANE.x, f.x) * step(f.x, PANE.y) * step(PANE.z, f.y) * step(f.y, PANE.w);
    let average = LIT_SHARE * (PANE.y - PANE.x) * (PANE.w - PANE.z);
    let cells_per_pixel =
        max(max(abs(dot(dx, along)), abs(dot(dy, along))) / BAY_M, max(abs(dhx), abs(dhy)) / STOREY_M);
    let shown = mix(lit * pane, average, smoothstep(0.15, 0.3, cells_per_pixel));
    return WINDOW_COLOUR * (WINDOW_NITS / NITS_PER_UNIT) * shown;
}

@fragment fn fs_main(in: Varyings) -> GBuffer {
    // Before any branch, as derivatives need every pixel: metres of the ripple plane per pixel.
    let dx = dpdx(in.plane);
    let dy = dpdy(in.plane);
    let dhx = dpdx(in.height);
    let dhy = dpdy(in.height);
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
    var out: GBuffer;
    out.albedo = vec4f(in.albedo, 1.0);
    out.normal = vec4f(normal, roughness);
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    // Water reflects as a dielectric does (the resolve's specular); buildings don't ask for it.
    out.emissive = vec4f(0.0, 0.0, 0.0, in.water);
    // Windows light up as the sun goes down, fully once it is 6 degrees under the horizon.
    let dusk = smoothstep(0.0, -0.1, normalize(view.sun_local.xyz).z);
    if (in.water < 0.5 && dusk > 0.0) {
        out.emissive = vec4f(windows(in.plane, in.height, normal, dx, dy, dhx, dhy) * in.windows * dusk, 0.0);
    }
    return out;
}

// Streetlamps (lamps.rs): each fixture drawn as the airport's lamps are, and the pool of its light
// on the ground under it, which is most of what an aircraft above sees of a lit street. Written
// in from lamps.rs: LAMP_NADIR, LAMP_PEAK_DEG, LAMP_FALL_DEG, LAMP_EDGE, LAMP_UP, LAMP_UP_DEG,
// GROUND_REFLECTANCE and POOL_REACH; SPRITE_PROFILE from vfs-render.
struct LampIn {
    // The ground under the fixture, relative to the tile's centre, and its height over it.
    @location(0) foot: vec3f,
    @location(1) height: f32,
    @location(2) colour: vec3f,
    // Peak intensity, frame units.
    @location(3) intensity: f32,
    // The sine of the sun's elevation below which its photocell has it lit.
    @location(4) on_below: f32,
}
struct LampOut {
    @builtin(position) clip: vec4f,
    @location(0) corner: vec2f,
    @location(1) @interpolate(flat) colour: vec3f,
}
struct PoolOut {
    @builtin(position) clip: vec4f,
    // Where on the ground, in lamp heights from the foot.
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) colour: vec3f,
}
// The fixture's lens across, metres.
const LAMP_LENS_M: f32 = 0.5;
// The pool is drawn as if this much over the ground it lies on, by depth alone, so the coarser
// drape of the ground at range doesn't hide it; never nearer by more than POOL_PULL of its
// distance, so from near the ground it doesn't show over walls in front of it.
const POOL_LIFT_M: f32 = 3.0;
const POOL_PULL: f32 = 0.02;
const PI: f32 = 3.14159265;
// A primitive drawn here makes no fragments.
const NOWHERE: vec4f = vec4f(2.0, 2.0, 2.0, 1.0);

// The lamp's intensity towards a direction whose angle from straight down has cosine `c`, as a
// share of its peak: lamps.rs's lamp_spread.
fn lamp_spread(c: f32) -> f32 {
    if (c >= 0.0) {
        let rise = mix(LAMP_NADIR, 1.0, smoothstep(1.0, cos(radians(LAMP_PEAK_DEG)), c));
        return rise * mix(1.0, LAMP_EDGE, smoothstep(cos(radians(LAMP_FALL_DEG)), 0.0, c));
    }
    return LAMP_EDGE * mix(1.0, LAMP_UP, smoothstep(0.0, -sin(radians(LAMP_UP_DEG)), c));
}

fn lamp_lit(lamp: LampIn) -> bool {
    return normalize(view.sun_local.xyz).z < lamp.on_below;
}

@vertex fn vs_lamp(@builtin(vertex_index) index: u32, lamp: LampIn) -> LampOut {
    let corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index % 6u];
    var out: LampOut;
    out.corner = corner;
    out.colour = vec3f(0.0);
    if (!lamp_lit(lamp)) {
        out.clip = NOWHERE;
        return out;
    }
    let up = draw.lamp.xyz;
    let per_pixel = draw.lamp.w;
    let world = draw.origin.xyz + lamp.foot + up * lamp.height;
    let distance = max(length(world), 1.0);
    let shown = clamp(LAMP_LENS_M / (distance * per_pixel), 2.0, 34.0);
    let half = 0.5 * shown * distance * per_pixel;
    let towards = world / distance;
    let side = normalize(cross(towards, select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(towards.z) > 0.9)));
    let top = cross(side, towards);
    out.clip = view.view_proj * vec4f(world + (side * corner.x + top * corner.y) * half, 1.0);
    // Its intensity towards the eye, whose direction from it is -towards: the cosine of that from
    // straight down is dot(towards, up). Over the sprite, or over the lens where that's larger.
    let spread = max(half, 0.5 * LAMP_LENS_M);
    let intensity = lamp.intensity * lamp_spread(dot(towards, up));
    out.colour = lamp.colour * intensity * fog_through(world) / (SPRITE_PROFILE * spread * spread);
    return out;
}

@fragment fn fs_lamp(in: LampOut) -> @location(0) vec4f {
    let core = smoothstep(1.0, 0.0, length(in.corner));
    // Additive: light, and nothing taken from behind.
    return vec4f(in.colour * core * core, 0.0);
}

@vertex fn vs_pool(@builtin(vertex_index) index: u32, lamp: LampIn) -> PoolOut {
    let corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index % 6u];
    var out: PoolOut;
    out.at = corner * POOL_REACH;
    out.colour = vec3f(0.0);
    let up = draw.lamp.xyz;
    let foot = draw.origin.xyz + lamp.foot;
    // The eye's height over the ground the pool lies on; from under it, there is nothing to see.
    let over = -dot(foot, up);
    if (!lamp_lit(lamp) || over <= 0.0) {
        out.clip = NOWHERE;
        return out;
    }
    let east = normalize(cross(vec3f(0.0, 0.0, 1.0), up));
    let north = cross(up, east);
    let world = foot + (east * corner.x + north * corner.y) * (POOL_REACH * lamp.height);
    // Pulled towards the eye along its ray, keeping x/w and y/w, as the ground POOL_LIFT_M higher
    // would be.
    let nearer = 1.0 - min(POOL_LIFT_M / over, POOL_PULL);
    out.clip = view.view_proj * vec4f(world * nearer, 1.0);
    // The ground's radiance under the lamp per share of its spread: diffuse, ρ/π of the
    // illuminance I / h² straight down.
    out.colour = lamp.colour * (lamp.intensity * GROUND_REFLECTANCE / (PI * lamp.height * lamp.height))
        * fog_through(foot);
    return out;
}

@fragment fn fs_pool(in: PoolOut) -> @location(0) vec4f {
    // r lamp heights from the foot, the lamp is seen at an angle from straight down whose cosine c
    // is 1 / sqrt(1 + r²), and is sqrt(1 + r²) heights off: the ground's illuminance is
    // I(c) c / d², which is I(c) c³ over the height squared.
    let r2 = dot(in.at, in.at);
    let c = inverseSqrt(1.0 + r2);
    let fade = 1.0 - smoothstep(0.6 * POOL_REACH, POOL_REACH, sqrt(r2));
    return vec4f(in.colour * lamp_spread(c) * c * c * c * fade, 0.0);
}
