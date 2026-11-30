// The light forward-drawn transparent surfaces take (forward.wgsl's ForwardLight), worked out once
// a frame at the eye after the cloud shadow is drawn: the clear sky's irradiance and the sun
// through the clear air (aerial.wgsl's `irradiance`), under the cloud layer the deck's light and
// the sun through the cloud shadow, as the resolve and precipitation light theirs
// (haze_light.wgsl). The clear values alone had lit glass and a propeller disc under an overcast
// as on a clear day, glinting with a sun the deck hid. Prepended after atmosphere.wgsl,
// view.wgsl, fog.wgsl, cloud_shadow.wgsl and haze_light.wgsl.

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var transmittance_lut: texture_2d<f32>;
@group(1) @binding(1) var lut_sampler: sampler;
// The clear sky's irradiance on a level surface at the eye (the first of aerial.wgsl's two).
@group(1) @binding(2) var<storage, read> sky_irradiance: vec4f;
@group(1) @binding(3) var<uniform> cloud_shadow: CloudShadow;
@group(1) @binding(4) var cloud_shadow_map: texture_2d<f32>;
@group(1) @binding(5) var cloud_shadow_sampler: sampler;
@group(1) @binding(6) var cloud_glow_map: texture_2d<f32>;
// The same buffer whole: the clear sky's irradiance, then the clear sun at the eye.
@group(1) @binding(7) var<storage, read> clear: array<vec4f, 2>;
@group(1) @binding(8) var<storage, read_write> forward_out: array<vec4f, 2>;

@compute @workgroup_size(1)
fn forward_light() {
    let eye = vec3f(0.0);
    forward_out[0] = vec4f(sky_light(clear[0].rgb, eye), 1.0);
    forward_out[1] = vec4f(clear[1].rgb * cloud_light(eye), 1.0);
}
