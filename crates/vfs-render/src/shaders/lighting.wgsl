// Deferred resolve: lights every G-buffer pixel with the sun and sky, adds aerial perspective, and
// draws the sky and sun disk where nothing was drawn. Prepended with atmosphere.wgsl and view.wgsl.

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var lut_sampler: sampler;
@group(0) @binding(2) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(3) var sky_view_lut: texture_2d<f32>;
@group(0) @binding(4) var sky_view_sampler: sampler;
@group(0) @binding(5) var aerial_lut: texture_3d<f32>;
@group(0) @binding(6) var<storage, read> sky_irradiance: vec4f;

// Spot lamps, such as landing lights. Matches `LampsUniform` in lamps.rs.
struct Lamp {
    // xyz: eye-relative position, metres; w: intensity, frame irradiance units at 1 m.
    position: vec4f,
    // xyz: unit beam axis; w: cosine of the outer half-angle.
    direction: vec4f,
    // rgb: colour; w: cosine of the inner half-angle.
    colour: vec4f,
    // xyz: unit normal of the plane the light stops at, or zero for none; w: its distance from
    // the lamp, metres.
    hood: vec4f,
}
struct Lamps {
    count: vec4u,
    lamps: array<Lamp, 8>,
}
@group(0) @binding(7) var<uniform> lamps: Lamps;

@group(1) @binding(0) var albedo_tex: texture_2d<f32>;
@group(1) @binding(1) var normal_tex: texture_2d<f32>;
@group(1) @binding(2) var depth_tex: texture_depth_2d;
@group(1) @binding(3) var emissive_tex: texture_2d<f32>;
@group(1) @binding(4) var shadow_tex: texture_depth_2d;
@group(1) @binding(5) var shadow_sampler: sampler_comparison;
@group(1) @binding(6) var cascade_tex: texture_depth_2d_array;
// How much of the sky each pixel sees past nearby geometry, from occlusion.wgsl.
@group(1) @binding(7) var occlusion_tex: texture_2d<f32>;
@group(1) @binding(8) var<uniform> cloud_shadow: CloudShadow;
@group(1) @binding(9) var cloud_shadow_map: texture_2d<f32>;
@group(1) @binding(10) var cloud_shadow_sampler: sampler;
@group(1) @binding(11) var cloud_glow_map: texture_2d<f32>;

/// The sun subtends 0.53 degrees.
const SUN_COS_RADIUS: f32 = 0.99998918;
/// Sun disk radiance relative to the illuminance scale, chosen so the disk blooms rather than clips.
const SUN_DISK_RADIANCE: f32 = 2.0e4;
// MOON_ALBEDO, the moon's albedo, is in haze_light.wgsl, whose moonlight shares it.
/// Light bounced off the ground onto downward-facing surfaces.
const GROUND_BOUNCE_ALBEDO: f32 = 0.15;
/// Reflectance at normal incidence of dielectrics: paint, rock, soil, asphalt, vegetation.
const DIELECTRIC_F0: f32 = 0.04;

struct Varyings {
    @builtin(position) position: vec4f,
    @location(0) clip: vec2f,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Varyings {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.clip = uv * 2.0 - 1.0;
    out.position = vec4f(out.clip, 0.0, 1.0);
    return out;
}

fn local_direction(ecef: vec3f) -> vec3f {
    return (view.ecef_to_local * vec4f(ecef, 0.0)).xyz;
}

fn sky(clip: vec2f, height: f32) -> vec3f {
    // Reversed Z with an infinite far plane: depth 1 is the near plane, so unproject that.
    let near = view.inv_view_proj * vec4f(clip, 1.0, 1.0);
    let direction = normalize(local_direction(near.xyz / near.w));
    var colour = textureSampleLevel(sky_view_lut, sky_view_sampler, sky_view_uv(direction, height), 0.0).rgb;
    let sun = normalize(view.sun_local.xyz);
    let cos_sun = dot(direction, sun);
    if (cos_sun > SUN_COS_RADIUS && ray_sphere(vec3f(0.0, 0.0, height), direction, BOTTOM) < 0.0) {
        // Limb darkening, Neckel and Labs with u = 0.6.
        let edge = clamp((cos_sun - SUN_COS_RADIUS) / (1.0 - SUN_COS_RADIUS), 0.0, 1.0);
        let darkening = 1.0 - 0.6 * (1.0 - sqrt(edge));
        colour += transmittance(height, direction.z) * SUN_DISK_RADIANCE * darkening * view.sun_ecef.w;
    }
    // The moon: a grey sphere lit by the sun, seen as a disc of its angular radius, so its phase
    // and terminator follow the sun's direction. Each point of the disc gives off
    // MOON_ALBEDO / pi of the sunlight falling on it there; earthshine is left out.
    let moon = view.moon;
    let cos_moon = dot(direction, moon.xyz);
    if (moon.w > 0.0 && cos_moon > cos(moon.w) && ray_sphere(vec3f(0.0, 0.0, height), direction, BOTTOM) < 0.0) {
        let across = (direction - moon.xyz * cos_moon) / sin(moon.w);
        let facing = across - moon.xyz * sqrt(max(1.0 - dot(across, across), 0.0));
        let lit = max(dot(normalize(facing), sun), 0.0);
        colour += transmittance(height, direction.z) * (MOON_ALBEDO / PI) * lit * view.sun_ecef.w;
    }
    return colour;
}

/// GGX (Trowbridge-Reitz) distribution of microfacet normals, for `a2` the squared alpha.
fn ggx(n_dot_h: f32, a2: f32) -> f32 {
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

/// Height-correlated Smith visibility: the shadowing-masking term over `4 NoL NoV`.
fn smith_visibility(n_dot_l: f32, n_dot_v: f32, a2: f32) -> f32 {
    let along_v = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let along_l = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / max(along_v + along_l, 1e-5);
}

fn schlick(f0: vec3f, cosine: f32) -> vec3f {
    return f0 + (1.0 - f0) * pow(1.0 - clamp(cosine, 0.0, 1.0), 5.0);
}

/// The split-sum environment BRDF, integrated over a GGX lobe: Karis' analytic fit (2014).
fn environment_brdf(f0: vec3f, roughness: f32, n_dot_v: f32) -> vec3f {
    let r = roughness * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    let scale_bias = vec2f(-1.04, 1.04) * a004 + r.zw;
    return f0 * scale_bias.x + scale_bias.y;
}

/// What a surface at `height` (with `normal_up = dot(normal, up)`) reflects along local direction
/// `r`: the sky above the horizon, the lit ground below it, and for a rough surface the average of
/// both, which is the irradiance. Horizontal surfaces (water, wet pavement) only see the upper
/// hemisphere and keep a crisp horizon; vertical and tilted ones (building glass, curved fuselages)
/// blend across the horizon over a width that grows with roughness so eye-level glass has no hard
/// dark/bright seam and clears the grazing twilight rim at astronomical night. Under the cloud
/// layer, at `world` (eye-relative ECEF), the sky gives way by its cover to the deck's base, so a
/// calm mirror under an overcast shows grey, not the clear sky's blue.
fn reflected(r: vec3f, normal_up: f32, height: f32, roughness: f32, sky_e: vec3f, world: vec3f) -> vec3f {
    // A metre above the ground sphere: from on or inside it every ray would meet it.
    let above = max(height, BOTTOM) + 0.001;
    let ground_colour = sky_e * GROUND_BOUNCE_ALBEDO / PI;
    let covered = overcast(world);
    var deck = vec3f(0.0);
    if (covered > 0.0) {
        deck = deck_light(sky_irradiance.rgb, world) / PI;
    }
    let vertical = 1.0 - smoothstep(0.5, 0.85, normal_up);
    let band = vertical * clamp(roughness * 1.1, 0.05, 0.5);
    var sharp: vec3f;
    if (band <= 0.0) {
        // Off a level surface only a wave's face, tilted away, sends a ray under the horizon, and
        // that ray meets the next wave and goes on to the sky over the horizon: so it takes the
        // sky there, not the ground. As ground, a rough sea at a grazing view was strewn with
        // single dark pixels, which the temporal pass smeared into rows of specks (KBOS 04R in a
        // 25 kt wind; Antigravity found them). A flat surface's rays never dip under it.
        let horizon_z = -sqrt(max(0.0, above * above - BOTTOM * BOTTOM)) / above;
        let z = max(r.z, horizon_z + 0.002);
        let xy_len = length(r.xy);
        let r_sky = select(
            vec3f(0.0, 0.0, 1.0),
            vec3f(r.xy * (sqrt(max(0.0, 1.0 - z * z)) / max(xy_len, 1e-6)), z),
            xy_len > 1e-6,
        );
        let sky_colour = textureSampleLevel(sky_view_lut, sky_view_sampler, sky_view_uv(r_sky, above), 0.0).rgb;
        sharp = mix(sky_colour, deck, covered);
    } else {
        let horizon_z = -sqrt(max(0.0, above * above - BOTTOM * BOTTOM)) / above;
        let above_horizon = r.z - horizon_z;
        // Kept off zero for the lift's exponent, as the tilt nears level and the band closes.
        let lift = max(band * 0.45, 0.002);
        let a = max(above_horizon, 0.0);
        // Smoothly lift the sky lookup above the geometric horizon (C^1 at a = 0), keeping the
        // sky sample continuous across the blend and clearing the thin grazing twilight band at
        // astronomical night.
        let sky_z = clamp(horizon_z + a + lift * exp(-a / lift), -1.0, 1.0);
        let xy_len = length(r.xy);
        let xy_scale = sqrt(max(0.0, 1.0 - sky_z * sky_z)) / max(xy_len, 1e-6);
        let r_sky = select(vec3f(0.0, 0.0, sign(sky_z)), vec3f(r.xy * xy_scale, sky_z), xy_len > 1e-6);
        let clear_colour = textureSampleLevel(sky_view_lut, sky_view_sampler, sky_view_uv(r_sky, above), 0.0).rgb;
        let sky_colour = mix(clear_colour, deck, covered);
        // Nearing level, a ray under the horizon goes on to the sky as off a level surface, so
        // the sky's share runs to it smoothly and a curved glossy face (a fuselage, a cowling)
        // has no seam where it turns level (Antigravity found it).
        let sky_share = mix(1.0, smoothstep(-band, band, above_horizon), vertical);
        sharp = mix(ground_colour, sky_colour, sky_share);
    }
    return mix(sharp, sky_e / PI, roughness * roughness);
}

/// How much of the sun reaches `world` (eye-relative ECEF) past the aircraft's shadow casters:
/// a 3x3 filtered compare, after moving the point off its surface by a texel and a half along the
/// normal so a surface doesn't shadow itself. Outside the map everything is lit.
fn sun_visibility(world: vec3f, normal_ecef: vec3f) -> f32 {
    if (view.shadow_params.x < 0.5) {
        return 1.0;
    }
    let lifted = world + normal_ecef * (1.5 * view.shadow_params.y);
    let clip = view.shadow * vec4f(lifted, 1.0);
    let ndc = clip.xyz / clip.w;
    let uv = vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (any(uv <= vec2f(0.0)) || any(uv >= vec2f(1.0)) || ndc.z <= 0.0 || ndc.z >= 1.0) {
        return 1.0;
    }
    let texel = 1.0 / vec2f(textureDimensions(shadow_tex));
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2f(f32(x), f32(y)) * texel, ndc.z);
        }
    }
    return lit / 9.0;
}

/// How much of the sun reaches `world` past the terrain: the nearest cascade that covers it, a 3x3
/// filtered compare after a normal offset of a texel and a half. Beyond the last cascade, lit.
/// Cascades are chosen by depth along the view axis, the metric `shadow::cascade` fits each to: a
/// point's radial distance can pass a split while its depth is still inside the nearer slice, off
/// the farther map. A lifted point that still leaves its map falls through to the next cascade.
fn terrain_visibility(world: vec3f, normal_ecef: vec3f) -> f32 {
    if (view.cascade_splits.w < 0.5) {
        return 1.0;
    }
    // Clip w is the depth along the view axis; the jitter only shears x and y.
    let depth = (view.view_proj * vec4f(world, 1.0)).w;
    var first = 3;
    for (var i = 2; i >= 0; i--) {
        if (depth < view.cascade_splits[i]) {
            first = i;
        }
    }
    // The far cascade fades out over its last tenth instead of ending at a line.
    let fade = smoothstep(0.9, 1.0, depth / view.cascade_splits.z);
    let texel = 1.0 / vec2f(textureDimensions(cascade_tex));
    for (var index = first; index < 3; index++) {
        let lifted = world + normal_ecef * (1.5 * view.cascade_texels[index]);
        let clip = view.cascades[index] * vec4f(lifted, 1.0);
        let ndc = clip.xyz / clip.w;
        let uv = vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (any(uv <= vec2f(0.0)) || any(uv >= vec2f(1.0)) || ndc.z <= 0.0 || ndc.z >= 1.0) {
            continue;
        }
        var lit = 0.0;
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                lit += textureSampleCompareLevel(cascade_tex, shadow_sampler, uv + vec2f(f32(x), f32(y)) * texel, index, ndc.z);
            }
        }
        return mix(lit / 9.0, 1.0, fade);
    }
    return 1.0;
}

/// How much of the air between the eye and a surface lies under the cloud layer, lit by its
/// diffuse light rather than the sun: its coverage, by how far below the layer the eye is, as the
/// air it looks through is mostly near it. Above the layer the haze is the clear sky's.
fn under_cover() -> f32 {
    let coverage = cloud_shadow.layer.w;
    if (cloud_shadow.layer.z <= 0.0 || coverage <= 0.0) {
        return 0.0;
    }
    if (layered()) {
        return overcast(vec3f(0.0));
    }
    return coverage * (1.0 - smoothstep(cloud_shadow.layer.x, cloud_shadow.layer.y, cloud_shadow.up.w));
}

/// The aerial perspective's in-scatter, `clear` with `through` of the surface's light getting
/// through, under the cloud layer. The covered share keeps `CLOUD_DIFFUSE` of the sunlit haze,
/// with its colour, as the light that reaches the air. But that air is lit by the layer's diffuse
/// light from above and the ground's from below, not by the sun, so it has no glow towards the
/// sun: it scatters no more than air lit evenly by that light, the share it takes from the line of
/// sight times the light's mean radiance. Merely dimmed, the clear sky's glow lay bright along the
/// horizon under an overcast towards a low sun.
fn haze_in_scatter(clear: vec3f, through: f32) -> vec3f {
    let cover = under_cover();
    if (cover <= 0.0) {
        return clear;
    }
    let shaded = clear * CLOUD_DIFFUSE;
    let air = sky_light(sky_irradiance.rgb, vec3f(0.0)) * (1.0 + GROUND_BOUNCE_ALBEDO) * 0.5 / PI;
    let luma = vec3f(0.2126, 0.7152, 0.0722);
    let even = (1.0 - through) * dot(air, luma);
    let capped = shaded * min(1.0, even / max(dot(shaded, luma), 1e-9));
    return mix(clear, capped, cover);
}

// The illuminance the lamps give a surface at the eye-relative `world` position facing
// `normal` (ECEF axes), in frame units. `Lamp::irradiance` computes the same on the CPU.
fn lamp_light(world: vec3f, normal: vec3f) -> vec3f {
    var total = vec3f(0.0);
    for (var i = 0u; i < min(lamps.count.x, 8u); i++) {
        let lamp = lamps.lamps[i];
        let to_lamp = lamp.position.xyz - world;
        if dot(-to_lamp, lamp.hood.xyz) > lamp.hood.w {
            continue;
        }
        let d2 = max(dot(to_lamp, to_lamp), 0.01);
        let l = to_lamp * inverseSqrt(d2);
        let cone = smoothstep(lamp.direction.w, lamp.colour.w, dot(-l, lamp.direction.xyz));
        total += lamp.colour.rgb * (lamp.position.w * cone * max(dot(normal, l), 0.0) / d2);
    }
    return total;
}

// The frame is written pre-exposed (view.wgsl's eye.y), so night stays inside half floats.
@fragment
fn fs_main(in: Varyings) -> @location(0) vec4f {
    let c = resolved(in);
    return vec4f(c.rgb * view.eye.y, c.a);
}

/// The light at this pixel: the sky's, or the surface's and the air's in front of it.
fn resolved(in: Varyings) -> vec4f {
    let coord = vec2i(in.position.xy);
    let height = BOTTOM + max(view.eye.x, 0.001);
    let depth = textureLoad(depth_tex, coord, 0);
    if (depth <= 0.0) {
        // The sky, behind however much of the haze lies along the way.
        let clear = sky(in.clip, height);
        if (view.fog.x <= 0.0) {
            return vec4f(clear, 1.0);
        }
        let far = view.inv_view_proj * vec4f(in.clip, 1.0, 1.0);
        let towards = normalize(far.xyz / far.w);
        return vec4f(mix(fog_light(towards), clear, fog_through(towards * 1.0e6)), 1.0);
    }

    let world = view.inv_view_proj * vec4f(in.clip, depth, 1.0);
    let offset_km = local_direction(world.xyz / world.w) / 1000.0;
    let position = vec3f(0.0, 0.0, height) + offset_km;
    let r = length(position);
    let up = position / r;
    let sun = normalize(view.sun_local.xyz);

    let surface = textureLoad(albedo_tex, coord, 0);
    let albedo = surface.rgb;
    // Baked occlusion from the surface, and what the screen-space pass found around it.
    let occlusion = surface.a * textureLoad(occlusion_tex, coord, 0).r;
    let normal_ecef = normalize(textureLoad(normal_tex, coord, 0).xyz);
    let normal = normalize(local_direction(normal_ecef));
    let emissive = textureLoad(emissive_tex, coord, 0);


    // Direct sun, attenuated by the atmosphere between the surface and the sun. Clamp surface
    // altitude at BOTTOM so negative-geoid ground (e.g. Boston at -28 m ellipsoidal) is never
    // treated as underground, and compare against the exact horizon dip without f32 cancellation
    // or a 0.0 > 0.0 night leak right at r == BOTTOM.
    let mu_sun = dot(sun, up);
    let h_above = max(r - BOTTOM, 0.0);
    let horizon_dip = sqrt(h_above * (2.0 * BOTTOM + h_above)) / (BOTTOM + h_above);
    let shadowed = mu_sun <= -horizon_dip;
    let to_sun = select(transmittance(r, mu_sun), vec3f(0.0), shadowed)
        * min(sun_visibility(world.xyz / world.w, normal_ecef), terrain_visibility(world.xyz / world.w, normal_ecef))
        * cloud_light(world.xyz / world.w);
    var direct = albedo / PI * to_sun * max(dot(normal, sun), 0.0) * view.sun_ecef.w
        + albedo / PI * lamp_light(world.xyz / world.w, normal_ecef)
        + albedo / PI * moonlight(r) * max(dot(normal, view.moon.xyz), 0.0) * (1.0 - overcast(world.xyz / world.w));

    // Sky light from above and ground bounce from below, split by how much the normal faces up.
    let sky_e = sky_light(sky_irradiance.rgb, world.xyz / world.w);
    let facing = dot(normal, up) * 0.5 + 0.5;
    var ambient = albedo / PI * occlusion * (sky_e * facing + sky_e * GROUND_BOUNCE_ALBEDO * (1.0 - facing));

    // Specular reflection, scaled by how much of it the surface asked for (the emissive alpha).
    // Photographed ground asks for none: its photos already hold the light that fell on it. Light
    // a surface reflects is light it no longer diffuses.
    var specular = vec3f(0.0);
    let strength = clamp(emissive.a, 0.0, 1.0);
    if (strength > 0.0) {
        let roughness = clamp(textureLoad(normal_tex, coord, 0).w, 0.045, 1.0);
        let a2 = max(roughness * roughness * roughness * roughness, 1e-6);
        let f0 = vec3f(DIELECTRIC_F0);
        let to_eye = normalize(local_direction(-world.xyz / world.w));
        let n_dot_v = max(dot(normal, to_eye), 1e-4);
        let n_dot_l = max(dot(normal, sun), 0.0);
        let half_way = normalize(sun + to_eye);
        let fresnel = strength * schlick(f0, dot(to_eye, half_way));
        let lobe = ggx(max(dot(normal, half_way), 0.0), a2) * smith_visibility(n_dot_l, n_dot_v, a2);
        let sunlight = to_sun * n_dot_l * view.sun_ecef.w;
        direct -= albedo / PI * sunlight * fresnel;
        let environment = strength * environment_brdf(f0, roughness, n_dot_v);
        ambient *= 1.0 - environment;
        specular = lobe * fresnel * sunlight
            + occlusion * environment * reflected(reflect(-to_eye, normal), dot(normal, up), r, roughness, sky_e, world.xyz / world.w);
    }

    // Aerial perspective between the eye and the surface.
    let w = sqrt(clamp(length(offset_km) / AERIAL_MAX_KM, 0.0, 1.0));
    let aerial = textureSampleLevel(aerial_lut, lut_sampler, vec3f(in.position.xy * view.viewport.zw, w), 0.0);
    // The first froxel centre sits half a slice out; fade in from the eye.
    let near_fade = clamp(w * f32(textureDimensions(aerial_lut).z) * 2.0, 0.0, 1.0);
    let through = mix(1.0, aerial.a, near_fade);
    let in_scatter = haze_in_scatter(aerial.rgb * near_fade, through);

    // Light the surface emits itself is dimmed by the same air as the light it reflects.
    let emitted = emissive.rgb;
    let seen = (direct + ambient + specular + emitted) * through + in_scatter;
    // Low visibility: the haze between takes its share and gives its own light.
    if (view.fog.x <= 0.0) {
        return vec4f(seen, 1.0);
    }
    let surface_at = world.xyz / world.w;
    return vec4f(mix(fog_light(normalize(surface_at)), seen, fog_through(surface_at)), 1.0);
}
