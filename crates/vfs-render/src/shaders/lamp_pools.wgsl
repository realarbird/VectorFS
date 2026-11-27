// Lamps that light the ground under them (lamp_pools.rs): each fixture drawn as a sprite, as the
// airport's lamps are, and its light on whatever surfaces it reaches, as the G-buffer holds them
// (lamp_light_volume and fs_lamp_light, in the lamp light pass), which is most of what an aircraft
// above sees of a lit street or apron. Needs view.wgsl, fog.wgsl and the constants
// lamp_pool_constants writes in: SPRITE_PROFILE, LAMP_NADIR, LAMP_PEAK_DEG, LAMP_FALL_DEG,
// LAMP_EDGE, LAMP_UP, LAMP_UP_DEG and POOL_REACH.
struct LampIn {
    // The ground under the fixture, relative to the pass's origin, and its height over it.
    @location(0) foot: vec3f,
    @location(1) height: f32,
    @location(2) colour: vec3f,
    // Peak intensity, frame units.
    @location(3) intensity: f32,
    // The sine of the sun's elevation below which its photocell has it lit.
    @location(4) on_below: f32,
    // The fixture's lens across, metres.
    @location(5) lens: f32,
}
struct LampOut {
    @builtin(position) clip: vec4f,
    @location(0) corner: vec2f,
    @location(1) @interpolate(flat) colour: vec3f,
}
struct LampLightOut {
    @builtin(position) clip: vec4f,
    // The lens relative to the eye, and the local up.
    @location(0) @interpolate(flat) lens: vec3f,
    @location(1) @interpolate(flat) up: vec3f,
    // Intensity in each channel, frame units, and how far from the foot its light reaches.
    @location(2) @interpolate(flat) light: vec3f,
    @location(3) @interpolate(flat) reach: f32,
    @location(4) @interpolate(flat) height: f32,
}
// The G-buffer the lamp light reads (lamp_light_layout).
@group(2) @binding(0) var lamp_albedo: texture_2d<f32>;
@group(2) @binding(1) var lamp_normal: texture_2d<f32>;
@group(2) @binding(2) var lamp_depth: texture_depth_2d;
@group(2) @binding(3) var lamp_emissive: texture_2d<f32>;

const LAMP_PI: f32 = 3.14159265;
// A primitive drawn here makes no fragments.
const LAMP_NOWHERE: vec4f = vec4f(2.0, 2.0, 2.0, 1.0);

// The lamp's intensity towards a direction whose angle from straight down has cosine `c`, as a
// share of its peak: lamp_pools.rs's lamp_spread.
fn lamp_spread(c: f32) -> f32 {
    if (c >= 0.0) {
        let rise = mix(LAMP_NADIR, 1.0, 1.0 - smoothstep(cos(radians(LAMP_PEAK_DEG)), 1.0, c));
        return rise * mix(1.0, LAMP_EDGE, 1.0 - smoothstep(0.0, cos(radians(LAMP_FALL_DEG)), c));
    }
    return LAMP_EDGE * mix(1.0, LAMP_UP, 1.0 - smoothstep(-sin(radians(LAMP_UP_DEG)), 0.0, c));
}

fn lamp_lit(lamp: LampIn) -> bool {
    return normalize(view.sun_local.xyz).z < lamp.on_below;
}

fn lamp_corner(index: u32) -> vec2f {
    let corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    return corners[index % 6u];
}

// The fixture of `lamp`, whose foot is at `foot` relative to the eye, with the local `up` and
// `per_pixel` radians of the view to a pixel.
fn lamp_sprite(index: u32, lamp: LampIn, foot: vec3f, up: vec3f, per_pixel: f32) -> LampOut {
    let corner = lamp_corner(index);
    var out: LampOut;
    out.corner = corner;
    out.colour = vec3f(0.0);
    if (!lamp_lit(lamp)) {
        out.clip = LAMP_NOWHERE;
        return out;
    }
    let world = foot + up * lamp.height;
    let distance = max(length(world), 1.0);
    let shown = clamp(lamp.lens / (distance * per_pixel), 2.0, 34.0);
    let half = 0.5 * shown * distance * per_pixel;
    let towards = world / distance;
    let side = normalize(cross(towards, select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(towards.z) > 0.9)));
    let top = cross(side, towards);
    out.clip = view.view_proj * vec4f(world + (side * corner.x + top * corner.y) * half, 1.0);
    // Its intensity towards the eye, whose direction from it is -towards: the cosine of that from
    // straight down is dot(towards, up). Over the sprite, or over the lens where that's larger.
    let spread = max(half, 0.5 * lamp.lens);
    let intensity = lamp.intensity * lamp_spread(dot(towards, up));
    out.colour = lamp.colour * intensity * fog_through(world) / (SPRITE_PROFILE * spread * spread);
    return out;
}

@fragment fn fs_lamp(in: LampOut) -> @location(0) vec4f {
    let core = 1.0 - smoothstep(0.0, 1.0, length(in.corner));
    // Additive: light, and nothing taken from behind.
    return vec4f(in.colour * core * core * view.eye.y, 0.0);
}

// The screen the light of `lamp`, its foot at `foot` relative to the eye under the local `up`,
// can reach: a square facing the eye over the sphere round the lens holding every point within
// POOL_REACH lamp heights of the foot, or the whole screen from within it.
fn lamp_light_volume(index: u32, lamp: LampIn, foot: vec3f, up: vec3f) -> LampLightOut {
    let corner = lamp_corner(index);
    var out: LampLightOut;
    out.lens = foot + up * lamp.height;
    out.up = up;
    out.light = lamp.colour * lamp.intensity * fog_through(foot);
    out.reach = POOL_REACH * lamp.height;
    out.height = lamp.height;
    if (!lamp_lit(lamp)) {
        out.clip = LAMP_NOWHERE;
        return out;
    }
    let radius = 1.05 * lamp.height * sqrt(1.0 + POOL_REACH * POOL_REACH);
    let distance = length(out.lens);
    if (distance < 1.5 * radius) {
        out.clip = vec4f(corner, 0.5, 1.0);
        return out;
    }
    // Wide enough that the square covers the sphere's outline seen from the eye.
    let half = radius * distance / sqrt(distance * distance - radius * radius);
    let towards = out.lens / distance;
    let side = normalize(cross(towards, select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(towards.z) > 0.9)));
    let top = cross(side, towards);
    // Brought to the sphere's near side, so it is never behind the eye.
    let at = out.lens - towards * radius;
    out.clip = view.view_proj * vec4f(at + (side * corner.x + top * corner.y) * half, 1.0);
    return out;
}

// Where the surface asks for a mirror (the emissive alpha: wet pavement, water, glass), the
// lamp shows in it too, as the sun does in the resolve: a GGX lobe at the surface's roughness
// (the normal's alpha), height-correlated Smith visibility and Schlick's Fresnel from a
// dielectric's 0.04, times the lamp's illuminance. At a grazing view the lobe stretches into the
// streaks a wet street shows. The lobe is held under LAMP_LOBE_MAX so a lamp mirrored at a
// grazing angle stays inside the frame's half floats.
const LAMP_F0: f32 = 0.04;
const LAMP_LOBE_MAX: f32 = 400.0;
fn lamp_mirror(normal: vec3f, l: vec3f, v: vec3f, roughness: f32) -> f32 {
    let r = clamp(roughness, 0.045, 1.0);
    let a2 = r * r * r * r;
    let h = normalize(l + v);
    let n_dot_l = max(dot(normal, l), 0.0);
    let n_dot_v = max(dot(normal, v), 1e-4);
    let n_dot_h = max(dot(normal, h), 0.0);
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    let ggx = a2 / (LAMP_PI * d * d);
    let along_v = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let along_l = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    let visibility = 0.5 / max(along_v + along_l, 1e-5);
    let fresnel = LAMP_F0 + (1.0 - LAMP_F0) * pow(1.0 - clamp(dot(v, h), 0.0, 1.0), 5.0);
    return min(ggx * visibility * fresnel, LAMP_LOBE_MAX);
}

// The light the surface at this pixel gives back from the lamp: as a diffuse surface of its own
// albedo, ρ/π of the illuminance I(c) cos i / d², where c is the cosine of the direction from the
// lamp from straight down, and where it asks for a mirror, its reflection (`lamp_mirror`). It
// fades out over the last two fifths of its reach from the foot.
@fragment fn fs_lamp_light(in: LampLightOut) -> @location(0) vec4f {
    let coord = vec2i(in.clip.xy);
    let depth = textureLoad(lamp_depth, coord, 0);
    if (depth <= 0.0) {
        discard;
    }
    let size = vec2f(textureDimensions(lamp_depth));
    let ndc = vec2f(in.clip.x / size.x * 2.0 - 1.0, 1.0 - in.clip.y / size.y * 2.0);
    let w = view.inv_view_proj * vec4f(ndc, depth, 1.0);
    let point = w.xyz / w.w;
    let to_lamp = in.lens - point;
    let d2 = max(dot(to_lamp, to_lamp), 0.01);
    let l = to_lamp * inverseSqrt(d2);
    let foot = in.lens - in.up * in.height;
    let off = point - foot;
    let across = length(off - in.up * dot(off, in.up));
    let fade = 1.0 - smoothstep(0.6 * in.reach, in.reach, across);
    if (fade <= 0.0) {
        discard;
    }
    let surface = textureLoad(lamp_normal, coord, 0);
    let normal = normalize(surface.xyz);
    let albedo = textureLoad(lamp_albedo, coord, 0).rgb;
    let illuminance = lamp_spread(dot(l, in.up)) * max(dot(normal, l), 0.0) / d2;
    let mirror = clamp(textureLoad(lamp_emissive, coord, 0).a, 0.0, 1.0);
    var reflected = 0.0;
    if (mirror > 0.0) {
        reflected = mirror * lamp_mirror(normal, l, normalize(-point), surface.w);
    }
    return vec4f(in.light * (albedo / LAMP_PI + reflected) * illuminance * fade * view.eye.y, 0.0);
}
