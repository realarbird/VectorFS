// Falling rain: drops in a box around the eye, fixed in the world and wrapped as the eye moves,
// each drawn as the streak it makes over a short exposure as it falls and the eye moves past it.
// Drawn after the temporal pass at the output's size, each drop tested against the scene's depth
// at the render size, and behind the low-visibility haze. Prepended with view.wgsl, fog.wgsl and
// forward.wgsl; BOX_M and FALL_MPS are written in ahead of this file from rain.rs.

struct Rain {
    // Eye-relative world position to clip space, without the temporal jitter.
    clip: mat4x4f,
    // xyz: the eye's place in the drops' box (ECEF axes), metres, wrapped to it; w: how much of
    // the sky's light a cloud layer above takes the place of.
    offset: vec4f,
    // xyz: how far a drop moves relative to the eye over the exposure, metres, ECEF axes;
    // w: the animation clock, seconds.
    streak: vec4f,
    // xyz: down at the eye, ECEF axes; w: one output pixel's angle at the frame's centre.
    down: vec4f,
    // xy: the output's size, pixels; zw: the render size over it, to find a pixel's depth.
    output: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> rain: Rain;
@group(1) @binding(1) var depth_tex: texture_depth_2d;

// A drop's width, metres: a couple of millimetres. Narrower than a pixel, a streak is drawn a
// pixel and a half wide with as much less opacity, but never under MIN_COVERAGE of it: at its true
// share a drop a few metres off is a few hundredths of a pixel and rain would not show at all,
// where the eye sees a veil of glinting streaks. A look, not an energy balance.
const DROP_M: f32 = 0.002;
const MIN_COVERAGE: f32 = 0.25;
// How much of what is behind a drop's width it hides, and so how much of its own light shows.
const DROP_OPACITY: f32 = 0.6;
// A drop refracts the light around it into the eye: taken as a white level surface's.
const DROP_GLOW: f32 = 1.0;

struct RainOut {
    @builtin(position) clip: vec4f,
    @location(0) across: f32,
    @location(1) alpha: f32,
}

fn pcg(x: u32) -> u32 {
    var h = x * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    return (h >> 22u) ^ h;
}

@vertex
fn vs_rain(@builtin(vertex_index) index: u32, @builtin(instance_index) drop: u32) -> RainOut {
    // x: from the drop (0) to where it was at the start of the exposure (1); y: across it.
    let corners = array<vec2f, 6>(
        vec2f(0.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(0.0, -1.0), vec2f(1.0, 1.0), vec2f(0.0, 1.0),
    );
    let corner = corners[index % 6u];
    let a = pcg(drop);
    let b = pcg(a);
    let c = pcg(b);
    let seed = vec3f(f32(a), f32(b), f32(c)) / 4294967295.0;
    // Fixed in the world, falling, and wrapped into the box centred on the eye.
    let placed = seed * BOX_M - rain.offset.xyz + rain.down.xyz * (FALL_MPS * rain.streak.w);
    let head = (fract(placed / BOX_M + 0.5) - 0.5) * BOX_M;
    let at = head - rain.streak.xyz * corner.x;
    let distance = max(length(at), 1e-3);
    var along = rain.streak.xyz;
    if (dot(along, along) < 1e-8) {
        along = rain.down.xyz;
    }
    let side = normalize(cross(normalize(along), at / distance) + vec3f(1e-6, 0.0, 0.0));
    let width = max(DROP_M, 1.5 * rain.down.w * distance);
    var out: RainOut;
    out.clip = rain.clip * vec4f(at + side * (0.5 * width * corner.y), 1.0);
    out.across = corner.y;
    // Faded in from the eye and out towards the box's edge, so neither shows; and behind the haze.
    let near = smoothstep(0.3, 1.0, length(head));
    let far = 1.0 - smoothstep(0.3 * BOX_M, 0.5 * BOX_M, length(head));
    out.alpha = DROP_OPACITY * max(DROP_M / width, MIN_COVERAGE) * near * far * fog_through(head);
    return out;
}

@fragment
fn fs_rain(in: RainOut) -> @location(0) vec4f {
    // Hidden by anything nearer in the scene (reversed Z: larger is nearer).
    let size = vec2i(textureDimensions(depth_tex));
    let at = clamp(vec2i(in.clip.xy * rain.output.zw), vec2i(0), size - 1);
    if (textureLoad(depth_tex, at, 0) > in.clip.z) {
        discard;
    }
    let alpha = in.alpha * (1.0 - abs(in.across));
    // The light on a level surface at the eye: the sky's and the sun's. Under a cloud layer, by its
    // coverage, the light the layer scatters down instead, as on surfaces (lighting.wgsl's
    // sky_light, with the sun through the air at the eye for that at the layer's top). Without
    // the sun's, drops show darker than the sunlit haze they fall through.
    let sky = forward_light.sky.rgb;
    let sun = forward_light.sun.rgb * max(normalize(view.sun_local.xyz).z, 0.0);
    let lit = mix(sky + sun, (sun + sky) * CLOUD_DIFFUSE, rain.offset.w);
    let light = DROP_GLOW * lit / 3.14159265;
    // Premultiplied: the drop's light over what it hides.
    return vec4f(light * alpha, alpha);
}
