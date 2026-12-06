// The day's snow on the ground (snow_map.rs; docs/design/snow.md): a window of NOAA's daily snow
// analysis round the aircraft, north up on the tangent plane at its centre, each texel how much of
// its cell lies under snow. Prepend after view.wgsl in a pass whose group 0 is the view layout.

@group(0) @binding(1) var snow_map: texture_2d<f32>;
@group(0) @binding(2) var snow_map_sampler: sampler;

// Whether snow may lie anywhere in view, from the weather (`detail.w`) or the map: without, the
// passes skip their snow work.
fn snow_possible() -> bool {
    return view.detail.w > 0.0 || view.snow_map.w > 0.0;
}

// How much snow lies at `world`, an eye-relative position, 0 to 1: the larger of the weather's
// cover and the map's there. Outside the map's window, the weather's alone.
fn snow_cover_at(world: vec3f) -> f32 {
    var cover = view.detail.w;
    if (view.snow_map.w > 0.0) {
        let east = view.snow_map.x + dot(world, view.snow_east.xyz);
        let north = view.snow_map.y + dot(world, view.snow_north.xyz);
        let uv = vec2f(0.5 + east * view.snow_map.z, 0.5 - north * view.snow_map.z);
        if (all(uv >= vec2f(0.0)) && all(uv <= vec2f(1.0))) {
            cover = max(cover, textureSampleLevel(snow_map, snow_map_sampler, uv, 0.0).r);
        }
    }
    return cover;
}

// The eye-relative position of the point at `clip`, its clip-space position this frame.
fn clip_world(clip: vec4f) -> vec3f {
    let world = view.inv_view_proj * clip;
    return world.xyz / world.w;
}
