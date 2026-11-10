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

/// The sun subtends 0.53 degrees.
const SUN_COS_RADIUS: f32 = 0.99998918;
/// Sun disk radiance relative to the illuminance scale, chosen so the disk blooms rather than clips.
const SUN_DISK_RADIANCE: f32 = 2.0e4;
// The moon's albedo, as a Lambertian grey: about its geometric albedo.
const MOON_ALBEDO: f32 = 0.12;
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

fn transmittance(r: f32, mu: f32) -> vec3f {
    return textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(max(r, BOTTOM + 1e-4), mu), 0.0).rgb;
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

/// What a surface at `height` reflects along local direction `r`: the sky above the horizon, the
/// lit ground below it, and for a rough surface the average of both, which is the irradiance.
fn reflected(r: vec3f, height: f32, roughness: f32, sky_e: vec3f) -> vec3f {
    // A metre above the ground sphere: from on or inside it every ray would meet it.
    let above = max(height, BOTTOM) + 0.001;
    let ground = ray_sphere(vec3f(0.0, 0.0, above), r, BOTTOM) >= 0.0;
    let sharp = select(
        textureSampleLevel(sky_view_lut, sky_view_sampler, sky_view_uv(r, above), 0.0).rgb,
        sky_e * GROUND_BOUNCE_ALBEDO / PI,
        ground,
    );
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

/// How much of the sun gets through the cloud layer to `world` (eye-relative ECEF): looked up
/// in the cloud shadow map where the ray towards the sun meets the layer's base. Above the layer,
/// lit; inside it, eased towards lit by how far up it is; off the map, lit, fading in over its
/// outer tenth so the map has no edge.
fn cloud_light(world: vec3f) -> f32 {
    let reach = cloud_shadow.layer.z;
    if (reach <= 0.0) {
        return 1.0;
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

// Of the light on a thick cloud layer's top, the share that leaves its base as diffuse light:
// an estimate of the right order for a kilometre or more of cumulus or stratus.
const CLOUD_DIFFUSE: f32 = 0.3;

/// The sky's light on a surface at `world` (eye-relative ECEF) under the cloud layer: `clear`,
/// the cloudless sky's, giving way by the layer's coverage to the light the layer scatters down:
/// `CLOUD_DIFFUSE` of what falls on its top, the sun through the atmosphere above it and the
/// clear sky's light, near white rather than the sky's blue. Above the layer the sky is clear.
fn sky_light(clear: vec3f, world: vec3f) -> vec3f {
    let coverage = cloud_shadow.layer.w;
    if (cloud_shadow.layer.z <= 0.0 || coverage <= 0.0) {
        return clear;
    }
    let up = cloud_shadow.up.xyz;
    let height = cloud_shadow.up.w + dot(world, up) + dot(world, world) / (2.0 * 6371000.0);
    let below = 1.0 - smoothstep(cloud_shadow.layer.x, cloud_shadow.layer.y, height);
    let mu = normalize(view.sun_local.xyz).z;
    let top = BOTTOM + max(cloud_shadow.layer.y, 0.0) / 1000.0;
    let on_top = transmittance(top, mu) * max(mu, 0.0) * view.sun_ecef.w;
    return mix(clear, (on_top + clear) * CLOUD_DIFFUSE, coverage * below);
}

/// How much of the sunlit sky's haze the air between the eye and a surface keeps under the cloud
/// layer: the share of sunlight that reaches it, the clear sky's by coverage, and of the covered
/// part what the layer lets through (`CLOUD_DIFFUSE`). Applies by how far below the layer the eye
/// is, as the air it looks through is mostly near it; above the layer the haze is the clear sky's.
fn haze_light() -> f32 {
    let coverage = cloud_shadow.layer.w;
    if (cloud_shadow.layer.z <= 0.0 || coverage <= 0.0) {
        return 1.0;
    }
    let below = 1.0 - smoothstep(cloud_shadow.layer.x, cloud_shadow.layer.y, cloud_shadow.up.w);
    return mix(1.0, 1.0 - coverage * (1.0 - CLOUD_DIFFUSE), below);
}

// The low-visibility haze's single-scattering albedo: water droplets absorb almost nothing.
const FOG_ALBEDO: f32 = 0.9;
// Its phase function's asymmetry (Henyey-Greenstein): droplets throw light forward, so the haze
// glows towards the sun.
const FOG_FORWARD: f32 = 0.5;

/// The low-visibility haze's own light, looking along `towards` (ECEF): as a thick bright medium,
/// what lights it at the eye over pi, the sky's (under the cloud layer, its light) and the sun's.
/// Of the sun's, what still comes straight through the haze above is weighted by the phase
/// function towards it; the rest the haze has already scattered, and it comes from everywhere.
/// Black at night but for the sky's glow.
fn fog_light(towards: vec3f) -> vec3f {
    let r = BOTTOM + max(view.eye.x, 0.001);
    let sun = normalize(view.sun_local.xyz);
    let shadowed = ray_sphere(vec3f(0.0, 0.0, r + 0.001), sun, BOTTOM) > 0.0;
    let sun_e = select(transmittance(r, sun.z), vec3f(0.0), shadowed) * view.sun_ecef.w * cloud_light(vec3f(0.0));
    let g = FOG_FORWARD;
    let c = dot(towards, normalize(view.sun_ecef.xyz));
    let phase = (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * c, 1.5);
    let straight = fog_through(normalize(view.sun_ecef.xyz) * 1.0e6);
    let sunlight = sun_e * (straight * phase + (1.0 - straight));
    return FOG_ALBEDO * (sky_light(sky_irradiance.rgb, vec3f(0.0)) + sunlight) / PI;
}

// The illuminance the lamps give a surface at the eye-relative `world` position facing
// `normal` (ECEF axes), in frame units. `Lamp::irradiance` computes the same on the CPU.
fn lamp_light(world: vec3f, normal: vec3f) -> vec3f {
    var total = vec3f(0.0);
    for (var i = 0u; i < min(lamps.count.x, 8u); i++) {
        let lamp = lamps.lamps[i];
        let to_lamp = lamp.position.xyz - world;
        let d2 = max(dot(to_lamp, to_lamp), 0.01);
        let l = to_lamp * inverseSqrt(d2);
        let cone = smoothstep(lamp.direction.w, lamp.colour.w, dot(-l, lamp.direction.xyz));
        total += lamp.colour.rgb * (lamp.position.w * cone * max(dot(normal, l), 0.0) / d2);
    }
    return total;
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4f {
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


    // Direct sun, attenuated by the atmosphere between the surface and the sun.
    let lifted = position + up * 0.001;
    let shadowed = ray_sphere(lifted, sun, BOTTOM) > 0.0;
    let to_sun = select(transmittance(r, dot(sun, up)), vec3f(0.0), shadowed)
        * min(sun_visibility(world.xyz / world.w, normal_ecef), terrain_visibility(world.xyz / world.w, normal_ecef))
        * cloud_light(world.xyz / world.w);
    var direct = albedo / PI * to_sun * max(dot(normal, sun), 0.0) * view.sun_ecef.w
        + albedo / PI * lamp_light(world.xyz / world.w, normal_ecef);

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
            + occlusion * environment * reflected(reflect(-to_eye, normal), r, roughness, sky_e);
    }

    // Aerial perspective between the eye and the surface.
    let w = sqrt(clamp(length(offset_km) / AERIAL_MAX_KM, 0.0, 1.0));
    let aerial = textureSampleLevel(aerial_lut, lut_sampler, vec3f(in.position.xy * view.viewport.zw, w), 0.0);
    // The first froxel centre sits half a slice out; fade in from the eye.
    let near_fade = clamp(w * f32(textureDimensions(aerial_lut).z) * 2.0, 0.0, 1.0);
    let in_scatter = aerial.rgb * near_fade * haze_light();
    let through = mix(1.0, aerial.a, near_fade);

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
