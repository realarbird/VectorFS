// Rain and snow: drops or flakes in a box around the eye, fixed in the air and wrapped as the eye
// moves, each drawn as the streak it makes over a short exposure as it falls, the wind carries it
// and the eye moves past. Drawn after the temporal pass at the output's size, each tested against
// the scene's depth at the render size, and behind the low-visibility haze. Prepended with
// atmosphere.wgsl, view.wgsl, fog.wgsl, cloud_shadow.wgsl and haze_light.wgsl; BOX_M is written in
// ahead of this file from precipitation.rs, which also holds what tells rain from snow.

struct Drops {
    // Eye-relative world position to clip space, without the temporal jitter.
    clip: mat4x4f,
    // xyz: the eye's place in the box (ECEF axes), metres, less how far the drops have moved,
    // wrapped to it.
    offset: vec4f,
    // xyz: how far a drop moves relative to the eye over the exposure, metres, ECEF axes;
    // w: how big a drop is across, metres.
    streak: vec4f,
    // xyz: down at the eye, ECEF axes; w: one output pixel's angle at the frame's centre.
    down: vec4f,
    // xy: the output's size, pixels; zw: the render size over it, to find a pixel's depth.
    output: vec4f,
    // x: how much of what is behind a drop's width it hides; y: single-scattering albedo;
    // z: forward-scattering asymmetry (Henyey-Greenstein g); w: diffuse backscatter on direct sun.
    look: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> drops: Drops;
@group(1) @binding(1) var depth_tex: texture_depth_2d;
@group(2) @binding(0) var transmittance_lut: texture_2d<f32>;
@group(2) @binding(1) var lut_sampler: sampler;
@group(2) @binding(2) var<storage, read> sky_irradiance: vec4f;
@group(2) @binding(3) var<uniform> cloud_shadow: CloudShadow;
@group(2) @binding(4) var cloud_shadow_map: texture_2d<f32>;
@group(2) @binding(5) var cloud_shadow_sampler: sampler;
// The town's light going up (haze_light.wgsl's haze_glow), which lights drops over it at night.
@group(2) @binding(6) var cloud_glow_map: texture_2d<f32>;

// Narrower than a pixel, a streak is drawn a pixel and a half wide with as much less opacity, but
// never under this share of it: at its true share a raindrop a few metres off is a few hundredths
// of a pixel and rain would not show at all, where the eye sees a veil of streaks.
const MIN_COVERAGE: f32 = 0.25;

struct DropOut {
    @builtin(position) clip: vec4f,
    @location(0) across: f32,
    @location(1) alpha: f32,
    @location(2) towards: vec3f,
}

fn pcg(x: u32) -> u32 {
    var h = x * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    return (h >> 22u) ^ h;
}

@vertex
fn vs_drop(@builtin(vertex_index) index: u32, @builtin(instance_index) drop: u32) -> DropOut {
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
    // Fixed in the moving air, and wrapped into the box centred on the eye.
    let placed = seed * BOX_M - drops.offset.xyz;
    let head = (fract(placed / BOX_M + 0.5) - 0.5) * BOX_M;
    var along = drops.streak.xyz;
    if (dot(along, along) < 1e-8) {
        along = drops.down.xyz * 1e-4;
    }
    let distance = max(length(head), 1e-3);
    let size = drops.streak.w;
    let width = max(size, 1.5 * drops.down.w * distance);
    // The streak runs a half width past each end, so a slow flake is a dot rather than nothing.
    let at = head - along * corner.x + normalize(along) * (width * (0.5 - corner.x));
    let side = normalize(cross(normalize(along), at / max(length(at), 1e-3)) + vec3f(1e-6, 0.0, 0.0));
    let pos = at + side * (0.5 * width * corner.y);
    var out: DropOut;
    out.clip = drops.clip * vec4f(pos, 1.0);
    out.across = corner.y;
    // Faded in from the eye and out towards the box's edge, so neither shows; and behind the haze.
    let near = smoothstep(0.3, 1.0, length(head));
    let far = 1.0 - smoothstep(0.3 * BOX_M, 0.5 * BOX_M, length(head));
    out.alpha = drops.look.x * max(size / width, MIN_COVERAGE) * near * far * fog_through(head);
    out.towards = pos;
    return out;
}

@fragment
fn fs_drop(in: DropOut) -> @location(0) vec4f {
    // Hidden by anything nearer in the scene (reversed Z: larger is nearer).
    let size = vec2i(textureDimensions(depth_tex));
    let at = clamp(vec2i(in.clip.xy * drops.output.zw), vec2i(0), size - 1);
    if (textureLoad(depth_tex, at, 0) > in.clip.z) {
        discard;
    }
    let alpha = in.alpha * (1.0 - abs(in.across));
    // Same sky, cloud-shadow and haze-scattered sun light at the eye as fog_light (haze_light.wgsl),
    // weighted by the drop or flake's own forward and backscatter phase so backlit precipitation
    // glows towards the sun rather than showing darker than the sunlit haze behind it.
    let len = length(in.towards);
    let towards = select(vec3f(0.0, 0.0, 1.0), in.towards / len, len > 1e-6);
    let cosine = clamp(dot(towards, normalize(view.sun_ecef.xyz)), -1.0, 1.0);
    let phase = hg_phase(cosine, drops.look.z) + drops.look.w * (0.5 - 0.5 * cosine);
    let light = drops.look.y * air_light(phase);
    // Premultiplied: the drop's light over what it hides.
    return vec4f(light * alpha * view.eye.y, alpha);
}
