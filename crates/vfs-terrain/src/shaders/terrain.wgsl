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

// Satellite photos carry the haze and exposure of the day they were taken. A gentle lift in
// saturation and a small gain bring them back toward surface albedo before the sun lights them.
const IMAGERY_GAIN: f32 = 1.1;
const IMAGERY_SATURATION: f32 = 1.15;

@fragment
fn fs_main(in: Varyings) -> GBuffer {
    let photo = textureSample(imagery, imagery_sampler, in.uv).rgb;
    let luma = dot(photo, vec3f(0.2126, 0.7152, 0.0722));
    let albedo = clamp(mix(vec3f(luma), photo, IMAGERY_SATURATION) * IMAGERY_GAIN, vec3f(0.0), vec3f(0.9));
    var out: GBuffer;
    out.albedo = vec4f(albedo, 1.0);
    out.normal = vec4f(normalize(in.normal), 0.92);
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    return out;
}
