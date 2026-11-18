// Streamed terrain into the G-buffer. Prepended with view.wgsl. Each node is drawn relative to its
// own centre, which arrives eye-relative per draw, so positions stay precise at any distance.

@group(0) @binding(0) var<uniform> view: View;

struct Draw {
    // xyz: node centre minus eye, metres.
    origin: vec4f,
    // Maps node texture coordinates into the imagery tile: xy scale, zw offset.
    imagery: vec4f,
}
@group(1) @binding(0) var<uniform> draw: Draw;
@group(2) @binding(0) var imagery: texture_2d<f32>;
@group(2) @binding(1) var imagery_sampler: sampler;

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
}

struct GBuffer {
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}

@vertex
fn vs_main(vertex: Vertex) -> Varyings {
    let world = draw.origin.xyz + vertex.position;
    var out: Varyings;
    out.clip = view.view_proj * vec4f(world, 1.0);
    out.current = out.clip;
    out.previous = view.prev_view_proj * vec4f(world, 1.0);
    out.normal = vertex.normal;
    out.uv = vertex.uv * draw.imagery.xy + draw.imagery.zw;
    return out;
}

// Satellite photos carry the haze and exposure of the day they were taken. A slight lift in
// saturation and gain brings them back toward surface albedo before the sun lights them; more
// turns irrigated fields neon under a low sun.
const IMAGERY_GAIN: f32 = 1.03;
const IMAGERY_SATURATION: f32 = 1.06;
// Photos already hold the shadows of the day they were taken, and the sun darkens shaded slopes
// again. The darkest texels move part of the way up to a floor (linear), keeping their hue.
const SHADOW_FLOOR: f32 = 0.03;
const SHADOW_LIFT: f32 = 0.5;
// Clouds baked into the photos would otherwise light up like snowfields.
const ALBEDO_CEILING: f32 = 0.8;

@fragment
fn fs_main(in: Varyings) -> GBuffer {
    var photo: vec3f;
    if (view.detail.x != 0.0) {
        // Upscaled: sample as sharp as the output shows the ground, not the smaller render.
        photo = textureSampleBias(imagery, imagery_sampler, in.uv, view.detail.x).rgb;
    } else {
        photo = textureSample(imagery, imagery_sampler, in.uv).rgb;
    }
    let luma = dot(photo, vec3f(0.2126, 0.7152, 0.0722));
    let lifted = mix(luma, max(luma, SHADOW_FLOOR), SHADOW_LIFT);
    let shade = photo * (lifted / max(luma, 1e-4));
    let graded = mix(vec3f(lifted), shade, IMAGERY_SATURATION) * IMAGERY_GAIN;
    let albedo = clamp(graded, vec3f(0.0), vec3f(ALBEDO_CEILING));
    var out: GBuffer;
    out.albedo = vec4f(albedo, 1.0);
    out.normal = vec4f(normalize(in.normal), 0.92);
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    out.emissive = vec4f(0.0);
    return out;
}
