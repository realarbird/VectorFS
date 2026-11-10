@group(0) @binding(0) var<uniform> view: View;
// Open water: smooth, but wind ripples it enough that the sun shows as a glitter path, not a disc.
const WATER_ROUGHNESS: f32 = 0.12;
struct Draw { origin: vec4f }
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
    return out;
}
@fragment fn fs_main(in: Varyings) -> GBuffer {
    var out: GBuffer;
    out.albedo = vec4f(in.albedo, 1.0);
    out.normal = vec4f(normalize(in.normal), in.roughness);
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    // Water reflects as a dielectric does (the resolve's specular); buildings don't ask for it.
    out.emissive = vec4f(0.0, 0.0, 0.0, in.water);
    return out;
}
