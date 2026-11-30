// Light for forward-drawn transparent surfaces, at group 3. Prepend after view.wgsl.

struct ForwardLight {
    // The sky's irradiance on a level surface at the eye.
    sky: vec4f,
    // Sunlight reaching the eye, in the frame's units.
    sun: vec4f,
}

@group(3) @binding(0) var<storage, read> forward_light: ForwardLight;
// Copy of the lit HDR frame made before the transparent pass when rain is active (pre-exposed).
@group(3) @binding(1) var forward_lit: texture_2d<f32>;
@group(3) @binding(2) var forward_sampler: sampler;
