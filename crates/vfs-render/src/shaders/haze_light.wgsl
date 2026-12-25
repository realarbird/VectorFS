// The sun and sky's light under the cloud layer and in the low-visibility haze, shared by the
// resolve (lighting.wgsl), the cloud composite (clouds.wgsl) and precipitation
// (precipitation.wgsl), so the haze in front of a cloud is the haze in front of the sky and
// falling drops share the same sun, sky, moon, cloud-shadow and town light. Prepended after
// atmosphere.wgsl, view.wgsl, fog.wgsl and cloud_shadow.wgsl; the shader declares
// transmittance_lut, lut_sampler, sky_irradiance, cloud_shadow, cloud_shadow_map,
// cloud_shadow_sampler and cloud_glow_map.

fn transmittance(r: f32, mu: f32) -> vec3f {
    return textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(max(r, BOTTOM + 1e-4), mu), 0.0).rgb;
}

/// How much of the sun gets through the cloud layer to `world` (eye-relative ECEF): looked up
/// in the cloud shadow map where the ray towards the sun meets the layer's base. Above the layer,
/// lit; inside it, eased towards lit by how far up it is; off the map, lit, fading in over its
/// outer tenth so the map has no edge.
fn cloud_light(world: vec3f) -> f32 {
    let reach = cloud_shadow.layer.z;
    if (reach <= 0.0) {
        return 1.0;
    }
    if (layered()) {
        return cloud_light_above(world, -1);
    }
    let up = cloud_shadow.up.xyz;
    let sun = view.sun_ecef.xyz;
    let height = cloud_shadow.up.w + dot(world, up) + dot(world, world) / (2.0 * 6371000.0);
    let base = cloud_shadow.layer.x;
    let top = cloud_shadow.layer.y;
    let rise = dot(sun, up);
    if (rise <= 0.02 || height >= top) {
        return 1.0;
    }
    let hit = world + sun * (max(base - height, 0.0) / rise);
    let east = dot(hit, cloud_shadow.east.xyz) + cloud_shadow.east.w;
    let north = dot(hit, cloud_shadow.north.xyz) + cloud_shadow.north.w;
    let edge = max(abs(east), abs(north)) / reach;
    if (edge >= 1.0) {
        return 1.0;
    }
    let uv = vec2f(east, -north) / (2.0 * reach) + 0.5;
    let through = textureSampleLevel(cloud_shadow_map, cloud_shadow_sampler, uv, 0.0).r;
    let inside = clamp((height - base) / (top - base), 0.0, 1.0);
    return mix(mix(through, 1.0, inside), 1.0, smoothstep(0.9, 1.0, edge));
}

/// How much of the sun gets through layer `i` alone to `world`, as `cloud_light` has it for the one
/// layer, but off the map: there it is what a layer of that cover lets through on average, not
/// lit. A lower deck seen from between two would else shine under an overcast past the map's edge.
fn light_through(world: vec3f, i: i32) -> f32 {
    let layer = cloud_layer(i);
    let up = cloud_shadow.up.xyz;
    let sun = view.sun_ecef.xyz;
    let height = cloud_shadow.up.w + dot(world, up) + dot(world, world) / (2.0 * 6371000.0);
    let rise = dot(sun, up);
    if (layer.w <= 0.0 || rise <= 0.02 || height >= layer.y) {
        return 1.0;
    }
    let reach = cloud_shadow.layer.z;
    let hit = world + sun * (max(layer.x - height, 0.0) / rise);
    let east = dot(hit, cloud_shadow.east.xyz) + cloud_shadow.east.w;
    let north = dot(hit, cloud_shadow.north.xyz) + cloud_shadow.north.w;
    let edge = max(abs(east), abs(north)) / reach;
    var through = average_light(layer.w, rise);
    if (edge < 1.0) {
        let uv = vec2f(east, -north) / (2.0 * reach) + 0.5;
        let here = textureSampleLevel(cloud_shadow_map, cloud_shadow_sampler, uv, 0.0)[i];
        through = mix(here, through, smoothstep(0.9, 1.0, edge));
    }
    return mix(through, 1.0, clamp((height - layer.x) / (layer.y - layer.x), 0.0, 1.0));
}

/// How much of the sun gets to `world` through the layers above layer `i`; all of them at -1.
fn cloud_light_above(world: vec3f, i: i32) -> f32 {
    var light = 1.0;
    for (var j = i + 1; j < CLOUD_LAYERS; j++) {
        light *= light_through(world, j);
    }
    return light;
}

/// The light a layer of `cover` lets through on average with the sun's direction `rise` up: a fit
/// to its noise's own (scripts/clouds/drawing.py), within 0.06 from 3 to 60 degrees up.
fn average_light(cover: f32, rise: f32) -> f32 {
    return pow(1.0 - smoothstep(0.0, 0.85, cover), sqrt(0.87 / max(rise, 0.02)));
}

/// The light the lamps below send up onto the cloud layer's base over `world` (eye-relative
/// ECEF), frame units of irradiance: the glow map's, averaged over the spread the base's height
/// gives it. None off the map, with no layer, or with no lamp lit.
fn cloud_glow(world: vec3f) -> vec3f {
    return glow_at(world, cloud_shadow.glow.w);
}

/// The glow map's light going up under `world` (eye-relative ECEF), averaged at `level`, frame
/// units of irradiance; none off the map or with no lamp lit.
fn glow_at(world: vec3f, level: f32) -> vec3f {
    let reach = cloud_shadow.glow.z;
    if (reach <= 0.0) {
        return vec3f(0.0);
    }
    let east = dot(world, cloud_shadow.east.xyz) + cloud_shadow.glow.x;
    let north = dot(world, cloud_shadow.north.xyz) + cloud_shadow.glow.y;
    let uv = vec2f(east, -north) / (2.0 * reach) + 0.5;
    if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0))) {
        return vec3f(0.0);
    }
    return textureSampleLevel(cloud_glow_map, cloud_shadow_sampler, uv, level).rgb * GLOW_UNIT;
}

/// The light the lamps below send up into the low-visibility haze round the eye, frame units of
/// irradiance: the glow map's under the eye, averaged over about the visibility, as the haze in
/// view lies within it. A town's lamps light the haze over it from below, as they do a cloud
/// layer's base; with a layer as well, its base's light comes in through sky_light.
fn haze_glow() -> vec3f {
    let reach = cloud_shadow.glow.z;
    if (reach <= 0.0 || view.fog.x <= 0.0) {
        return vec3f(0.0);
    }
    let texel = 2.0 * reach / f32(textureDimensions(cloud_glow_map).x);
    let visibility = 3.912 / view.fog.x;
    let level = clamp(log2(visibility / texel), 0.0, f32(textureNumLevels(cloud_glow_map) - 1u));
    return glow_at(vec3f(0.0), level);
}

// The moon's albedo, as a Lambertian grey: about its geometric albedo. The sky draws its disc
// (lighting.wgsl) and moonlight lights the scene with it.
const MOON_ALBEDO: f32 = 0.12;

/// The moon's light falling square onto a surface at `r` (the atmosphere's radius units, km),
/// frame units of irradiance: none with no moon, the moon under the horizon or the sun up, when
/// it is lost in the daylight. The moon is the grey sphere the sky draws, of MOON_ALBEDO lit by
/// the sun, and such a sphere of angular radius θ gives off (2/3) a E θ² Φ(α), where α is its
/// phase angle and Φ Lambert's phase function, (sin α + (π − α) cos α) / π: about 0.2 lux full,
/// a third of that at a quarter, through the atmosphere towards it. Moonlight casts no shadows.
fn moonlight(r: f32) -> vec3f {
    let moon = view.moon;
    let sun = normalize(view.sun_local.xyz);
    if (moon.w <= 0.0 || moon.z <= 0.0 || sun.z >= 0.0) {
        return vec3f(0.0);
    }
    // At the moon, between the sun and the Earth: the sun's direction from the moon is its
    // direction from the eye, so far beyond is it.
    let alpha = acos(clamp(-dot(moon.xyz, sun), -1.0, 1.0));
    let phase = (sin(alpha) + (PI - alpha) * cos(alpha)) / PI;
    let full = (2.0 / 3.0) * MOON_ALBEDO * moon.w * moon.w * view.sun_ecef.w;
    return transmittance(r, moon.z) * full * phase;
}

/// How much of the cloud layer covers `world` (eye-relative ECEF) from the sky: its coverage
/// below its base, easing to none through it; none with no layer.
fn overcast(world: vec3f) -> f32 {
    let coverage = cloud_shadow.layer.w;
    if (cloud_shadow.layer.z <= 0.0 || coverage <= 0.0) {
        return 0.0;
    }
    let height = cloud_shadow.up.w + dot(world, cloud_shadow.up.xyz) + dot(world, world) / (2.0 * 6371000.0);
    if (layered()) {
        var open = 1.0;
        for (var i = 0; i < CLOUD_LAYERS; i++) {
            open *= 1.0 - covers(cloud_layer(i), height);
        }
        return 1.0 - open;
    }
    return coverage * (1.0 - smoothstep(cloud_shadow.layer.x, cloud_shadow.layer.y, height));
}

/// How much of the sky `layer` covers from `height`, as `overcast` has it for one.
fn covers(layer: vec4f, height: f32) -> f32 {
    if (layer.w <= 0.0) {
        return 0.0;
    }
    return layer.w * (1.0 - smoothstep(layer.x, layer.y, height));
}

/// The sky's light on a surface at `world` (eye-relative ECEF) under the cloud layer: `clear`,
/// the cloudless sky's, giving way by the layer's coverage to the light the layer scatters down:
/// `CLOUD_DIFFUSE` of what falls on its top, the sun through the atmosphere above it and the
/// clear sky's light, near white rather than the sky's blue. At night over a town the layer's
/// base gives back what it doesn't let through of the lamps' light from below (cloud_glow), which
/// lights the ground and the haze round about too. Above the layer the sky is clear.
fn sky_light(clear: vec3f, world: vec3f) -> vec3f {
    let covered = overcast(world);
    if (covered <= 0.0) {
        return clear;
    }
    if (layered()) {
        return light_under(clear, world);
    }
    return mix(clear, deck_light(clear, world), covered);
}

/// `sky_light` under several layers: down through them, what reaches each one's top giving way by
/// its cover to the light it sheds.
fn light_under(clear: vec3f, world: vec3f) -> vec3f {
    let height = cloud_shadow.up.w + dot(world, cloud_shadow.up.xyz) + dot(world, world) / (2.0 * 6371000.0);
    let glow = cloud_glow(world) * (1.0 - CLOUD_DIFFUSE);
    var light = clear;
    // Counting up: llvmpipe (Mesa 25.2) can take the -1 of a loop counting down from its mask of live
    // pixels, and then never leaves it.
    for (var n = 1; n <= CLOUD_LAYERS; n++) {
        let i = CLOUD_LAYERS - n;
        let covered = covers(cloud_layer(i), height);
        if (covered > 0.0) {
            // The lamps' light goes up to the lowest layer only.
            light = mix(light, shed(i, light) + select(vec3f(0.0), glow, i == 0), covered);
        }
    }
    return light;
}

/// The sky's light coming down onto layer `i`'s top through the layers above it.
fn sky_onto(i: i32, clear: vec3f) -> vec3f {
    var light = clear;
    // Counting up, as in light_under.
    for (var n = 1; n < CLOUD_LAYERS - i; n++) {
        let j = CLOUD_LAYERS - n;
        light = mix(light, shed(j, light), cloud_layer(j).w);
    }
    return light;
}

/// How much of the sun's light, or the moon's, reaches layer `i`'s top on average.
fn sun_onto(i: i32, rise: f32) -> f32 {
    var light = 1.0;
    for (var j = i + 1; j < CLOUD_LAYERS; j++) {
        light *= average_light(cloud_layer(j).w, rise);
    }
    return light;
}

/// The light layer `i`'s base sheds, with `sky` coming down onto its top besides the sun and moon:
/// `deck_light`'s, less the lamps'.
fn shed(i: i32, sky: vec3f) -> vec3f {
    let mu = normalize(view.sun_local.xyz).z;
    let top = BOTTOM + max(cloud_layer(i).y, 0.0) / 1000.0;
    let sun = transmittance(top, mu) * max(mu, 0.0) * view.sun_ecef.w * sun_onto(i, mu);
    let moon = moonlight(top) * max(view.moon.z, 0.0) * sun_onto(i, view.moon.z);
    return (sun + moon + sky) * CLOUD_DIFFUSE;
}

/// The light the layer's base sheds down on a surface at `world` under it, where it covers the
/// sky (`sky_light`'s, at full cover): `CLOUD_DIFFUSE` of what falls on its top, and at night over
/// a town what it gives back of the lamps' light from below. Spread evenly over the sky, its
/// radiance is this over pi: what a mirror under the deck shows of it (`reflected`).
fn deck_light(clear: vec3f, world: vec3f) -> vec3f {
    if (layered()) {
        // What the layers in view shed between them: the light under them all, less the clear sky's
        // through the gaps they share.
        let covered = overcast(world);
        return (light_under(clear, world) - clear * (1.0 - covered)) / max(covered, 1e-4);
    }
    let mu = normalize(view.sun_local.xyz).z;
    let top = BOTTOM + max(cloud_shadow.layer.y, 0.0) / 1000.0;
    // The sun's and the moon's light on the layer's top.
    let on_top = transmittance(top, mu) * max(mu, 0.0) * view.sun_ecef.w + moonlight(top) * max(view.moon.z, 0.0);
    let glow = cloud_glow(world) * (1.0 - CLOUD_DIFFUSE);
    return (on_top + clear) * CLOUD_DIFFUSE + glow;
}

// The low-visibility haze's single-scattering albedo: water droplets absorb almost nothing.
const FOG_ALBEDO: f32 = 0.9;
// Its phase function's asymmetry (Henyey-Greenstein): droplets throw light forward, so the haze
// glows towards the sun.
const FOG_FORWARD: f32 = 0.5;

/// Henyey-Greenstein phase function (spherical mean 1).
fn hg_phase(cosine: f32, g: f32) -> f32 {
    return (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * cosine, 1.5);
}

/// Light scattered at the eye per unit albedo for direct sunlight weighted by `phase`: the sky's
/// light (under the cloud layer, its light) plus the sun's (what still comes straight through the
/// haze above weighted by `phase`, and the rest the haze has already scattered, isotropic), over
/// pi. At night the moon's, as the sun's the haze has already scattered, from everywhere, and over
/// a town the lamps' light from below (haze_glow); elsewhere black but for the sky's glow.
fn air_light(phase: f32) -> vec3f {
    let r = BOTTOM + max(view.eye.x, 0.001);
    let sun = normalize(view.sun_local.xyz);
    let shadowed = ray_sphere(vec3f(0.0, 0.0, r + 0.001), sun, BOTTOM) > 0.0;
    let sun_e = select(transmittance(r, sun.z), vec3f(0.0), shadowed) * view.sun_ecef.w * cloud_light(vec3f(0.0));
    let straight = fog_through(normalize(view.sun_ecef.xyz) * 1.0e6);
    let sunlight = sun_e * (straight * phase + (1.0 - straight));
    let moon = moonlight(r) * (1.0 - overcast(vec3f(0.0)));
    return (sky_light(sky_irradiance.rgb, vec3f(0.0)) + sunlight + moon + haze_glow()) / PI;
}

/// The low-visibility haze's own light, looking along `towards` (ECEF): as a thick bright medium,
/// what lights it at the eye over pi, the sky's (under the cloud layer, its light) and the sun's.
/// Of the sun's, what still comes straight through the haze above is weighted by the phase
/// function towards it; the rest the haze has already scattered, and it comes from everywhere.
/// At night, over a town, the lamps' light from below (haze_glow); elsewhere black but for the
/// sky's glow.
fn fog_light(towards: vec3f) -> vec3f {
    let c = dot(towards, normalize(view.sun_ecef.xyz));
    return FOG_ALBEDO * air_light(hg_phase(c, FOG_FORWARD));
}
