// A stand-in for passes not written yet: arithmetic at every pixel of the render size, as many
// rounds as the uniform says, into a scratch target nothing reads. It costs GPU time and changes
// nothing in the frame.

struct StandIn {
    iterations: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

@group(0) @binding(0) var<uniform> load: StandIn;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) position: vec4f) -> @location(0) vec4f {
    var x = fract(dot(position.xy, vec2f(0.0137, 0.0293)));
    for (var i = 0u; i < load.iterations; i++) {
        x = fract(x * 1.6180339 + x * x + 0.31830988);
    }
    return vec4f(x, 0.0, 0.0, 1.0);
}
