// The reference ground: the WGS84 ellipsoid tessellated around the eye, written to the G-buffer.
// Prepended with view.wgsl.

@group(0) @binding(0) var<uniform> view: View;

struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) albedo: vec3f,
}

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) albedo: vec3f,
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
    var out: Varyings;
    out.clip = view.view_proj * vec4f(vertex.position, 1.0);
    out.current = out.clip;
    out.previous = view.prev_view_proj * vec4f(vertex.position, 1.0);
    out.normal = vertex.normal;
    out.albedo = vertex.albedo;
    return out;
}

@fragment
fn fs_main(in: Varyings) -> GBuffer {
    var out: GBuffer;
    out.albedo = vec4f(in.albedo, 1.0);
    out.normal = vec4f(normalize(in.normal), 0.9);
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    out.emissive = vec4f(0.0);
    return out;
}
