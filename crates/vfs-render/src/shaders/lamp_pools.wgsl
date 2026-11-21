// Lamps that light the ground under them (lamp_pools.rs): each fixture drawn as a sprite, as the
// airport's lamps are, and the pool of its light on the ground under it, which is most of what
// an aircraft above sees of a lit street or apron. Needs view.wgsl, fog.wgsl and the constants
// lamp_pool_constants writes in: SPRITE_PROFILE, LAMP_NADIR, LAMP_PEAK_DEG, LAMP_FALL_DEG,
// LAMP_EDGE, LAMP_UP, LAMP_UP_DEG, GROUND_REFLECTANCE and POOL_REACH.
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
struct PoolOut {
    @builtin(position) clip: vec4f,
    // Where on the ground, in lamp heights from the foot.
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) colour: vec3f,
}
// The pool is drawn as if this much over the ground it lies on, by depth alone, so the coarser
// drape of the ground at range doesn't hide it; never nearer by more than POOL_PULL of its
// distance, so from near the ground it doesn't show over walls in front of it.
const POOL_LIFT_M: f32 = 3.0;
const POOL_PULL: f32 = 0.02;
const LAMP_PI: f32 = 3.14159265;
// A primitive drawn here makes no fragments.
const LAMP_NOWHERE: vec4f = vec4f(2.0, 2.0, 2.0, 1.0);

// The lamp's intensity towards a direction whose angle from straight down has cosine `c`, as a
// share of its peak: lamp_pools.rs's lamp_spread.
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
    let core = smoothstep(1.0, 0.0, length(in.corner));
    // Additive: light, and nothing taken from behind.
    return vec4f(in.colour * core * core, 0.0);
}

// The pool of `lamp`'s light on the ground, its foot at `foot` relative to the eye, on the plane
// square to the local `up`.
fn lamp_pool(index: u32, lamp: LampIn, foot: vec3f, up: vec3f) -> PoolOut {
    let corner = lamp_corner(index);
    var out: PoolOut;
    out.at = corner * POOL_REACH;
    out.colour = vec3f(0.0);
    // The eye's height over the ground the pool lies on; from under it, there is nothing to see.
    let over = -dot(foot, up);
    if (!lamp_lit(lamp) || over <= 0.0) {
        out.clip = LAMP_NOWHERE;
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
    out.colour = lamp.colour * (lamp.intensity * GROUND_REFLECTANCE / (LAMP_PI * lamp.height * lamp.height))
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
