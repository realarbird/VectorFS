// Light for forward-drawn transparent surfaces, at group 3. Prepend after view.wgsl.

struct ForwardLight {
    // The sky's irradiance on a level surface at the eye.
    sky: vec4f,
    // Sunlight reaching the eye, in the frame's units.
    sun: vec4f,
}

@group(3) @binding(0) var<storage, read> forward_light: ForwardLight;
