// Screen-space reflections. Where a surface asks for a mirror (the emissive alpha: water, glass,
// wet pavement and roads), its reflected ray is marched across the screen through the depth
// buffer. Where the ray meets something on screen, that thing's light, as the lit frame holds it,
// takes the place of the sky or ground `reflected` gave the resolve. The mirror is weighed as the
// resolve weighs it. Appended to the resolve's sources (lighting.wgsl and what it takes) and
// sharing its bindings at groups 0 and 1; the lit frame, copied after the lamp light, is at
// group 2. Pixels whose reflection doesn't change are discarded, so they keep the frame's value.

@group(2) @binding(0) var lit_tex: texture_2d<f32>;

/// The projection's near plane, metres: renderer.rs's NEAR_PLANE_M. Depth is this over the
/// distance along the view axis (an infinite reversed projection).
const REFLECTION_NEAR_M: f32 = 0.05;
/// Steps along the ray on screen, closer together near the surface, then halvings to the crossing.
const REFLECTION_STEPS: u32 = 32u;
const REFLECTION_HALVINGS: u32 = 5u;
/// From this roughness to the next, the reflection found fades back to the resolve's: past it the
/// lobe is too wide for one ray to stand for it.
const REFLECTION_SHARP: f32 = 0.15;
const REFLECTION_BLURRED: f32 = 0.35;
/// A ray more than this share of the distance (and a metre) behind the surface on screen, past
/// what its own step covers, has gone behind it rather than met it.
const REFLECTION_THICKNESS: f32 = 0.03;
/// The cosines of 1.2 and 0.6 degrees from the sun, over which the sky's reflection gives way to
/// the resolve's near the sun's disc, which the resolve's glint stands for.
const REFLECTION_SUN_COS: vec2f = vec2f(0.99978068, 0.99994517);
/// A hit within this share of the screen's edge fades out, so a reflection doesn't end in a line
/// where what it shows leaves the screen.
const REFLECTION_EDGE: f32 = 0.06;

/// Where an eye-relative world point falls: pixel x and y, and its depth.
fn on_screen(world: vec3f) -> vec3f {
    let clip = view.view_proj * vec4f(world, 1.0);
    let ndc = clip.xyz / clip.w;
    return vec3f((ndc.x * 0.5 + 0.5) * view.viewport.x, (0.5 - ndc.y * 0.5) * view.viewport.y, ndc.z);
}

/// Interleaved gradient noise (Jimenez 2014), turned on each frame, in [0, 1).
fn reflection_noise(coord: vec2i) -> f32 {
    let p = vec2f(coord);
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715))) + view.eye.z * 0.618034);
}

/// Whether the ray at depth `ray` has met the surface the depth buffer holds at `pixel`: behind
/// it, by no more than `span` metres (the depths the ray's step covered) and the slack. Deeper,
/// it went behind something nearer, such as a foreground roof, rather than meeting it.
fn meets(pixel: vec2f, ray: f32, span: f32) -> bool {
    let scene = textureLoad(depth_tex, vec2i(pixel), 0);
    if (scene <= 0.0 || ray >= scene) {
        return false;
    }
    let ray_m = REFLECTION_NEAR_M / ray;
    let scene_m = REFLECTION_NEAR_M / scene;
    return ray_m - scene_m < span + scene_m * REFLECTION_THICKNESS + 1.0;
}

/// The ray's distance along the view axis where its depth is `depth`.
fn depth_m(depth: f32) -> f32 {
    return REFLECTION_NEAR_M / max(depth, 1e-30);
}

@fragment
fn fs_reflections(in: Varyings) -> @location(0) vec4f {
    let coord = vec2i(in.position.xy);
    let depth = textureLoad(depth_tex, coord, 0);
    let emissive = textureLoad(emissive_tex, coord, 0);
    let strength = clamp(emissive.a, 0.0, 1.0);
    // The lit frame's alpha is what shows of the pixel past any cloud in front of it (the cloud
    // composite keeps it): from above a deck, the water under it shows none.
    let lit = textureLoad(lit_tex, coord, 0);
    if (depth <= 0.0 || strength <= 0.0 || lit.a <= 0.0) {
        discard;
    }
    let normal_rough = textureLoad(normal_tex, coord, 0);
    let roughness = clamp(normal_rough.w, 0.045, 1.0);
    let sharpness = 1.0 - smoothstep(REFLECTION_SHARP, REFLECTION_BLURRED, roughness);
    let world_h = view.inv_view_proj * vec4f(in.clip, depth, 1.0);
    let world = world_h.xyz / world_h.w;
    let normal_ecef = normalize(normal_rough.xyz);
    let to_eye_ecef = normalize(-world);
    if (sharpness <= 0.0 || dot(normal_ecef, to_eye_ecef) <= 0.0) {
        discard;
    }
    let ray = reflect(-to_eye_ecef, normal_ecef);

    // The ray on screen, from the surface to where it leaves the screen: far along it, or, heading
    // towards the eye, where it has come most of the way to the eye's plane.
    let start = view.view_proj * vec4f(world, 1.0);
    let heading = view.view_proj * vec4f(ray, 0.0);
    var reach = 1.0e5;
    if (heading.w < 0.0) {
        reach = min(reach, 0.9 * (start.w - REFLECTION_NEAR_M) / -heading.w);
    }
    // At the near plane rounding could leave none, and the ray would run backwards.
    if (reach <= 0.0) {
        discard;
    }
    let origin = on_screen(world);
    let finish = on_screen(world + ray * reach);
    let across = finish.xy - origin.xy;
    var end = 1.0;
    if (across.x > 0.0) { end = min(end, (view.viewport.x - 0.5 - origin.x) / across.x); }
    if (across.x < 0.0) { end = min(end, (0.5 - origin.x) / across.x); }
    if (across.y > 0.0) { end = min(end, (view.viewport.y - 0.5 - origin.y) / across.y); }
    if (across.y < 0.0) { end = min(end, (0.5 - origin.y) / across.y); }
    let pixels = length(across) * end;
    if (end <= 0.0 || pixels < 2.0) {
        discard;
    }

    // March: the depth along the ray is linear on screen, so each step's is exact. Steps lie
    // closer near the surface, where contact needs them, and at least a pixel and a half apart;
    // the last lies at the end, whatever the jitter.
    let steps = min(REFLECTION_STEPS, u32(pixels));
    let jitter = reflection_noise(coord);
    // The last sample, and whether it was in front of the surface there (not behind it, nor sky).
    var last = 0.0;
    var in_front = true;
    var hit = -1.0;
    for (var i = 0u; i < steps; i++) {
        let s = (f32(i) + jitter) / f32(steps - 1u);
        let t = end * max(min(s * s, 1.0), (1.5 * f32(i + 1u)) / pixels);
        if (t > end) {
            break;
        }
        let pixel = origin.xy + across * t;
        let ray_depth = mix(origin.z, finish.z, t);
        let scene = textureLoad(depth_tex, vec2i(pixel), 0);
        // The depths this step's ray covered.
        let span = abs(depth_m(ray_depth) - depth_m(mix(origin.z, finish.z, last)));
        if (scene > 0.0 && ray_depth < scene) {
            // Behind the surface: met it if the surface lies within those depths, and a little
            // more.
            if (meets(pixel, ray_depth, span)) {
                hit = t;
                break;
            }
            in_front = false;
        } else if (scene <= 0.0 && in_front) {
            // From in front of a surface to the sky in one step: the ray may have gone behind the
            // surface's edge between, as it does meeting a wall just under its top.
            // Behind something there that it didn't meet (a nearer roof), it has met nothing.
            var lo = last;
            var hi = t;
            for (var k = 0u; k < REFLECTION_HALVINGS; k++) {
                let mid = 0.5 * (lo + hi);
                let at_mid = origin.xy + across * mid;
                let depth_mid = mix(origin.z, finish.z, mid);
                let edge = textureLoad(depth_tex, vec2i(at_mid), 0);
                if (edge <= 0.0) {
                    hi = mid;
                } else if (depth_mid < edge) {
                    if (meets(at_mid, depth_mid, span)) {
                        hit = mid;
                    }
                    break;
                } else {
                    lo = mid;
                }
            }
            if (hit >= 0.0) {
                last = lo;
                break;
            }
            in_front = false;
        } else {
            in_front = scene > 0.0;
        }
        last = t;
    }
    // What the mirror shows: the surface met, or where none is, the sky the frame shows in the
    // ray's direction, clouds and stars and all.
    var met_coord = vec2i(0);
    var trust = 0.0;
    var sky = false;
    if (hit < 0.0) {
        // The sky towards the ray lies on screen where the ray's direction's vanishing point falls,
        // if it is ahead of the eye. Where the frame shows something else there, or the sun's disc
        // (the resolve draws the sun's glint itself), the resolve's sky stands.
        if (heading.w <= 0.0) {
            discard;
        }
        let sky_at = vec2f(
            (heading.x / heading.w * 0.5 + 0.5) * view.viewport.x,
            (0.5 - heading.y / heading.w * 0.5) * view.viewport.y,
        );
        let uv = sky_at * view.viewport.zw;
        if (any(sky_at < vec2f(0.0)) || any(sky_at >= view.viewport.xy) || textureLoad(depth_tex, vec2i(sky_at), 0) > 0.0) {
            discard;
        }
        let sun = 1.0 - smoothstep(REFLECTION_SUN_COS.x, REFLECTION_SUN_COS.y, dot(ray, view.sun_ecef.xyz));
        let edge = smoothstep(0.0, REFLECTION_EDGE, min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y)));
        trust = sharpness * sun * edge;
        met_coord = vec2i(sky_at);
        sky = true;
    } else {
        // Halve the last step to where the ray crosses the surface, counting only where it meets
        // it, so a nearer surface within the step can't take the crossing; the crossing found meets
        // the surface, as each `far_t` does.
        var near_t = last;
        var far_t = hit;
        let hit_span = abs(depth_m(mix(origin.z, finish.z, hit)) - depth_m(mix(origin.z, finish.z, last)));
        for (var i = 0u; i < REFLECTION_HALVINGS; i++) {
            let mid = 0.5 * (near_t + far_t);
            if (meets(origin.xy + across * mid, mix(origin.z, finish.z, mid), hit_span)) {
                far_t = mid;
            } else {
                near_t = mid;
            }
        }
        let at = origin.xy + across * far_t;
        let hit_coord = vec2i(at);

        // How much to trust it: not where it shows a surface from behind (a ray meeting the side of a
        // surface the screen doesn't see), and not at the screen's edges.
        let hit_raw = textureLoad(normal_tex, hit_coord, 0).xyz;
        if (dot(hit_raw, hit_raw) < 1e-8) {
            discard;
        }
        let hit_normal = normalize(hit_raw);
        let facing = clamp(1.0 - 5.0 * dot(hit_normal, ray), 0.0, 1.0);
        let uv = at * view.viewport.zw;
        let edge = smoothstep(0.0, REFLECTION_EDGE, min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y)));
        trust = sharpness * facing * edge;
        met_coord = hit_coord;
    }
    if (trust <= 0.0) {
        discard;
    }

    // The mirror's weight, as the resolve's: its environment term, behind the air and the haze.
    let height = BOTTOM + max(view.eye.x, 0.001);
    let offset_km = local_direction(world) / 1000.0;
    let position = vec3f(0.0, 0.0, height) + offset_km;
    let r = length(position);
    let up = position / r;
    let normal = normalize(local_direction(normal_ecef));
    let to_eye = normalize(local_direction(-world));
    let n_dot_v = max(dot(normal, to_eye), 1e-4);
    let environment = strength * environment_brdf(vec3f(DIELECTRIC_F0), roughness, n_dot_v);
    let occlusion = textureLoad(albedo_tex, coord, 0).a * textureLoad(occlusion_tex, coord, 0).r;
    let sky_e = sky_light(sky_irradiance.rgb, world);
    let resolved_mirror = occlusion * reflected(reflect(-to_eye, normal), dot(normal, up), r, roughness, sky_e, world);
    let w = sqrt(clamp(length(offset_km) / AERIAL_MAX_KM, 0.0, 1.0));
    let aerial = textureSampleLevel(aerial_lut, lut_sampler, vec3f(in.position.xy * view.viewport.zw, w), 0.0);
    let near_fade = clamp(w * f32(textureDimensions(aerial_lut).z) * 2.0, 0.0, 1.0);
    var through = mix(1.0, aerial.a, near_fade);
    if (view.fog.x > 0.0) {
        through *= fog_through(world);
    }

    // What the surface met, in place of what the resolve gave it: the lit frame is pre-exposed,
    // the resolve's sky not yet. Nearby geometry's occlusion of the sky doesn't dim what it shows;
    // the sky it does, as it does the resolve's.
    let met = textureLoad(lit_tex, met_coord, 0).rgb * select(1.0, occlusion, sky);
    let change = environment * through * trust * lit.a * (met - resolved_mirror * view.eye.y);
    return vec4f(max(lit.rgb + change, vec3f(0.0)), lit.a);
}
