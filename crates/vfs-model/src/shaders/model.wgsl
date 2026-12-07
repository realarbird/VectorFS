// Articulated glTF 2.0 PBR geometry pass writing into the deferred G-buffer.
// Prepended with vfs_render::VIEW_WGSL.

@group(0) @binding(0) var<uniform> view: View;

struct MaterialUniform {
    base_color_factor: vec4f,
    // xyz: emissive factor (linear), w: metallic factor
    emissive_metallic: vec4f,
    // x: roughness factor, y: normal scale, z: occlusion strength, w: alpha cutoff
    roughness_normal_occ_cutoff: vec4f,
    // xy: UV offset, zw: UV scale (default [0.0, 0.0, 1.0, 1.0])
    uv_remap: vec4f,
    // xy: UV clamp min [u0, v0], zw: UV clamp max [u1, v1] (default [0.0, 0.0, 1.0, 1.0])
    uv_clamp_rect: vec4f,
    // x: alpha_mode (0 = opaque, 1 = mask, 2 = blend),
    // y: double_sided,
    // z: is_panel_atlas (1 = live cockpit panel atlas in Rgba8Unorm),
    // w: unused
    flags: vec4u,
}

@group(1) @binding(0) var<uniform> material: MaterialUniform;
@group(1) @binding(1) var mat_sampler: sampler;
@group(1) @binding(2) var base_color_tex: texture_2d<f32>;
@group(1) @binding(3) var mr_tex: texture_2d<f32>;
@group(1) @binding(4) var occlusion_tex: texture_2d<f32>;
@group(1) @binding(5) var normal_tex: texture_2d<f32>;
@group(1) @binding(6) var emissive_tex: texture_2d<f32>;

struct DrawUniform {
    curr_world: mat4x4f,
    prev_world: mat4x4f,
    normal_matrix: mat4x4f,
    // x: emitted radiance per unit emissive factor, y: emitted radiance of white on a panel face,
    // z: propeller blur, w: rain mode (0 = off, 1 = glass + drops, 2 = drops only from inside).
    emission: vec4f,
    // xyz: pane fixed unit tangent e1 in node-local axes; w: flow velocity along e1 (m/s).
    rain_e1: vec4f,
    // xyz: pane fixed unit tangent e2 in node-local axes; w: flow velocity along e2 (m/s).
    rain_e2: vec4f,
    // xy: pane integrated 2D flow offset in (e1, e2) (metres, mod 64); z: lifecycle clock (s,
    // mod 600); w: per-pane hash seed.
    rain_state: vec4f,
    // Curved-pane arc-length unwrap (0 radius = flat): x: mean wrap radius (m), y: min vertex
    // projection onto pane normal (m), z: centre projection onto e2 (m). w: on opaque draws, 1
    // where the model stands out in the weather (an airport's structures; never the aircraft or
    // its cockpit); on glass draws, drying fraction 0..1 (0 in steady rain, >0 while drying).
    rain_wrap: vec4f,
}

@group(2) @binding(0) var<uniform> draw: DrawUniform;

struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) tangent: vec4f,
}

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) world_pos: vec3f,
    @location(1) normal: vec3f,
    @location(2) tangent: vec3f,
    @location(3) tangent_sign: f32,
    @location(4) uv: vec2f,
    @location(5) current: vec4f,
    @location(6) previous: vec4f,
    @location(7) local_pos: vec3f,
}

struct GBuffer {
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}

fn model_clip(position: vec3f) -> vec4f {
    let world_curr = (draw.curr_world * vec4f(position, 1.0)).xyz;
    return view.view_proj * vec4f(world_curr, 1.0);
}

@vertex
fn vs_main(vertex: Vertex) -> Varyings {
    var out: Varyings;
    let world_curr = (draw.curr_world * vec4f(vertex.position, 1.0)).xyz;
    let world_prev = (draw.prev_world * vec4f(vertex.position, 1.0)).xyz;
    out.clip = model_clip(vertex.position);
    out.world_pos = world_curr;
    out.normal = (draw.normal_matrix * vec4f(vertex.normal, 0.0)).xyz;
    out.tangent = (draw.normal_matrix * vec4f(vertex.tangent.xyz, 0.0)).xyz;
    out.tangent_sign = vertex.tangent.w;
    out.uv = vertex.uv;
    out.current = out.clip;
    out.previous = view.prev_view_proj * vec4f(world_prev, 1.0);
    out.local_pos = vertex.position;
    return out;
}

@vertex
fn vs_shadow(@location(0) position: vec3f) -> @builtin(position) vec4f {
    return model_clip(position);
}

fn srgb_to_linear(c: vec3f) -> vec3f {
    let cutoff = c <= vec3f(0.04045);
    let low = c / 12.92;
    let high = pow((c + vec3f(0.055)) / 1.055, vec3f(2.4));
    return select(high, low, cutoff);
}

@fragment
fn fs_main(in: Varyings, @builtin(front_facing) front_facing: bool) -> GBuffer {
    let is_panel_atlas = material.flags.z != 0u;
    let mapped_uv = in.uv * material.uv_remap.zw + material.uv_remap.xy;
    // A panel face samples one rect of a shared, mipmapped atlas. Its level of detail is chosen here
    // rather than by the hardware, so the clamp can keep the bilinear footprint of both levels that
    // trilinear filtering blends inside the rect: half a texel of the coarser level. The atlas puts
    // every rect edge on a texel boundary at every level.
    let atlas_size = vec2f(textureDimensions(base_color_tex));
    let footprint = max(length(dpdx(mapped_uv * atlas_size)), length(dpdy(mapped_uv * atlas_size)));
    let panel_lod = clamp(log2(max(footprint, 1e-6)), 0.0, f32(textureNumLevels(base_color_tex) - 1u));
    let guard = 0.5 * exp2(ceil(panel_lod)) / atlas_size;
    let rect = material.uv_clamp_rect;
    let middle = 0.5 * (rect.xy + rect.zw);
    let clamped_uv = clamp(mapped_uv, min(rect.xy + guard, middle), max(rect.zw - guard, middle));
    let sample_uv = select(in.uv, clamped_uv, vec2<bool>(is_panel_atlas, is_panel_atlas));

    let panel_texel = textureSampleLevel(base_color_tex, mat_sampler, sample_uv, panel_lod);
    let material_texel = textureSample(base_color_tex, mat_sampler, sample_uv);
    let tex_color = select(
        material_texel,
        vec4f(srgb_to_linear(panel_texel.rgb), panel_texel.a),
        is_panel_atlas,
    );
    let base_color = material.base_color_factor * tex_color;
    let alpha_mode = material.flags.x;
    let alpha_cutoff = material.roughness_normal_occ_cutoff.w;

    if (alpha_mode == 1u && base_color.a < alpha_cutoff) {
        discard;
    }

    let mr_sample = textureSample(mr_tex, mat_sampler, sample_uv);
    let metallic = clamp(material.emissive_metallic.w * mr_sample.b, 0.0, 1.0);
    var roughness = clamp(material.roughness_normal_occ_cutoff.x * mr_sample.g, 0.04, 1.0);

    let occ_sample = textureSample(occlusion_tex, mat_sampler, sample_uv).r;
    let occ_strength = material.roughness_normal_occ_cutoff.z;
    let occlusion = clamp(mix(1.0, occ_sample, occ_strength), 0.0, 1.0);

    var n = normalize(in.normal);
    if (!front_facing) {
        n = -n;
    }
    let normal_scale = material.roughness_normal_occ_cutoff.y;
    var ecef_normal = n;
    if (normal_scale > 0.0001) {
        let t_raw = in.tangent - n * dot(n, in.tangent);
        let t_len = length(t_raw);
        if (t_len > 1e-5) {
            let t = t_raw / t_len;
            let b = cross(n, t) * in.tangent_sign;
            let n_sample = textureSample(normal_tex, mat_sampler, sample_uv).xyz * 2.0 - 1.0;
            let n_ts = vec3f(n_sample.xy * normal_scale, max(n_sample.z, 1e-3));
            ecef_normal = normalize(t * n_ts.x + b * n_ts.y + n * n_ts.z);
        }
    }

    let view_dir = normalize(-in.world_pos);
    let ndotv = clamp(abs(dot(ecef_normal, view_dir)), 0.0, 1.0);

    var final_albedo = base_color.rgb;
    if (alpha_mode == 2u) {
        // Smoked aviation glass: dark interior core with Schlick Fresnel sky-tinted rim reflection.
        let fresnel = pow(1.0 - ndotv, 3.0);
        let cabin_core = vec3f(0.024, 0.030, 0.040);
        let glass_reflection = base_color.rgb * 0.44;
        let glass_mix = clamp(base_color.a * 0.42 + fresnel * 0.68, 0.0, 1.0);
        final_albedo = mix(cabin_core, glass_reflection, glass_mix);
    } else if (metallic > 0.01) {
        // Metallic-roughness conductor sheen Modulation for G-buffer albedo.
        let spec_lobe = pow(ndotv, mix(6.0, 1.5, roughness));
        let metal_sheen = mix(0.62, 1.18, spec_lobe);
        final_albedo = base_color.rgb * mix(1.0, metal_sheen, metallic);
    }

    // Lamps and backlit signs emit their authored emissive colour modulated by any emissiveTexture,
    // scaled by what the app says they give off. A panel face emits the square of its own linear
    // colour, so its legends glow and its dial stays dark.
    let emissive_sample = textureSample(emissive_tex, mat_sampler, sample_uv).rgb;
    var emitted = material.emissive_metallic.xyz * emissive_sample * draw.emission.x;
    if (is_panel_atlas) {
        emitted += base_color.rgb * base_color.rgb * draw.emission.y;
    }

    // The weather on a structure out in it (`draw.rain_wrap.w`), never on glass. Rain darkens and
    // smooths it as it does the scenery's roofs and walls (view.wgsl's `wet_albedo`, `wet_share`),
    // but not bare metal, which takes no water in. Snow lies on it as on the ground: by the face's
    // slope, so walls stay bare and roofs whiten, evenly rather than in the ground's patches; the
    // weather's snow or the day's map's (snow_map.wgsl). Dry with no snow, or on the aircraft,
    // nothing here runs.
    if ((view.detail.y > 0.0 || snow_possible()) && draw.rain_wrap.w > 0.5 && alpha_mode != 2u) {
        let up = vec3f(view.ecef_to_local[0].z, view.ecef_to_local[1].z, view.ecef_to_local[2].z);
        let wet = clamp(view.detail.y, 0.0, 1.0) * wet_share(dot(n, up));
        final_albedo = wet_albedo(final_albedo, wet * (1.0 - metallic));
        roughness = wet_roughness(roughness, wet);
        let snow = snow_lying(snow_cover_at(in.world_pos), 0.5) * snow_holds(dot(n, up));
        final_albedo = mix(final_albedo, SNOW_ALBEDO, snow);
        roughness = mix(roughness, SNOW_ROUGHNESS, snow);
    }

    var out: GBuffer;
    out.albedo = vec4f(final_albedo, occlusion);
    out.normal = vec4f(ecef_normal, roughness);
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    out.emissive = vec4f(max(emitted, vec3f(0.0)), 0.0);
    return out;
}

fn rain_hash3(cell: vec2f, seed: f32) -> vec3f {
    var p = fract(vec3f(cell.x, cell.y, cell.x + cell.y) * vec3f(0.1031, 0.1030, 0.0973) + seed);
    p += dot(p, p.yzx + 33.33);
    return fract((p.xxy + p.yzz) * p.zyx);
}

// Fine scratches in the windshield from wiping it in circles: swirls about centres scattered
// SCRATCH_SWIRL_M apart, each reaching 0.6 to 1.2 of that, its rings SCRATCH_RING_M apart and
// SCRATCH_SHARE of them scratched. A scratch is a thin groove: it scatters the sun's light into a
// cone round itself, so it lights where the eye's ray makes the same angle with it as the sun's
// does, within SCRATCH_LOBE (in the cosines), most near the sun's direction (SCRATCH_CONE). Swirls
// so draw arcs about the sun. SCRATCH_GAIN scales the sunlight they pass on. Estimates.
const SCRATCH_SWIRL_M: f32 = 0.18;
const SCRATCH_RING_M: f32 = 0.0015;
const SCRATCH_SHARE: f32 = 0.08;
const SCRATCH_LOBE: f32 = 0.02;
const SCRATCH_CONE: f32 = 0.35;
const SCRATCH_GAIN: f32 = 0.2;

// The share of the sun's irradiance the pane's scratches send to the eye at the node-local point
// `local`, the pane's normal `n_eye` facing the eye, `to_eye` towards it; a pixel spans `m_per_px`
// of the pane. None unless the sun shines on the pane from outside, nearly ahead of the eye.
fn windshield_scratches(local: vec3f, n_eye: vec3f, to_eye: vec3f, m_per_px: f32) -> f32 {
    let sun_dir = normalize(view.sun_ecef.xyz);
    let ray = -to_eye;
    let through = max(dot(sun_dir, -n_eye), 0.0);
    let off_sun = acos(clamp(dot(ray, sun_dir), -1.0, 1.0)) / SCRATCH_CONE;
    let forward = exp(-0.5 * off_sun * off_sun);
    if (through * forward < 1e-3) {
        return 0.0;
    }
    let e1w = normalize((draw.curr_world * vec4f(draw.rain_e1.xyz, 0.0)).xyz);
    let e2w = normalize((draw.curr_world * vec4f(draw.rain_e2.xyz, 0.0)).xyz);
    let p = vec2f(dot(local, draw.rain_e1.xyz), dot(local, draw.rain_e2.xyz)) / SCRATCH_SWIRL_M;
    let cell = floor(p);
    // Once a pixel spans several rings, their mean.
    let fine = smoothstep(0.5, 2.0, m_per_px / SCRATCH_RING_M);
    var glare = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let c = cell + vec2f(f32(dx), f32(dy));
            let h = rain_hash3(c, 0.41 + draw.rain_state.w);
            let d = (p - c - h.xy) * SCRATCH_SWIRL_M;
            let r = length(d);
            let reach = SCRATCH_SWIRL_M * (0.6 + 0.6 * h.z);
            if (r < 1e-4 || r > reach) {
                continue;
            }
            let t2 = vec2f(-d.y, d.x) / r;
            let t = e1w * t2.x + e2w * t2.y;
            let miss = (dot(ray, t) - dot(sun_dir, t)) / SCRATCH_LOBE;
            let ring = floor(r / SCRATCH_RING_M);
            let crisp = select(0.0, 1.0, rain_hash3(vec2f(ring, c.x * 31.0 + c.y), 0.77).x < SCRATCH_SHARE);
            let rings = mix(crisp, SCRATCH_SHARE, fine);
            glare += exp(-miss * miss) * rings * (1.0 - smoothstep(0.7 * reach, reach, r));
        }
    }
    return glare * through * forward * SCRATCH_GAIN;
}

// Evaluates a single sliding raindrop / aerodynamic streak layer in metric pane space.
// Returns (dome_u, dome_v, bead_cov, trail_cov) where (dome_u, dome_v) is the local hemispherical
// dome slope in (e1, e2) coordinates (|dome| <= ~0.95 inside a bead).
fn eval_sliding_drops(
    pane_uv: vec2f,
    disp: vec2f,
    flow_dir: vec2f,
    flow_perp: vec2f,
    cells_per_m: f32,
    seed: f32,
    rain_amount: f32,
    stretch: f32,
    time_s: f32,
    m_per_px: f32,
    drying: f32,
) -> vec4f {
    let grid = (pane_uv - disp) * cells_per_m;
    let base_cell = floor(grid);
    let local = fract(grid);

    let spawn_prob = mix(0.24, 0.92, rain_amount);
    let ramp_w = 0.12 * drying;
    let aa_base = m_per_px * cells_per_m * 1.5;

    var best_dome = vec2f(0.0);
    var best_cov = 0.0;
    var best_trail = 0.0;

    for (var ox = -1; ox <= 1; ox = ox + 1) {
        for (var oy = -1; oy <= 1; oy = oy + 1) {
            let offset = vec2f(f32(ox), f32(oy));
            let id = base_cell + offset;
            let h = rain_hash3(id, seed);
            var drop_fade = 1.0;
            if (ramp_w < 1e-4) {
                if (h.z > spawn_prob) {
                    continue;
                }
            } else {
                drop_fade = smoothstep(0.0, ramp_w, spawn_prob - h.z);
                if (drop_fade <= 1e-4) {
                    continue;
                }
            }
            // Organic center jitter plus gentle cross-flow meander as drops slide.
            let wobble = sin(time_s * 1.2 + h.x * 19.7 + dot(id, vec2f(1.3, 2.1))) * 0.06;
            let center = vec2f(0.5) + (h.xy - 0.5) * 0.62 + flow_perp * wobble;
            let d = (local - offset) - center;
            let d_along = dot(d, flow_dir);
            let d_perp = dot(d, flow_perp);

            var r_cell = mix(0.058, 0.116, h.x) * mix(0.85, 1.15, rain_amount);
            if (ramp_w >= 1e-4) {
                r_cell = r_cell * mix(0.35, 1.0, drop_fade);
            }
            // Volume-conserving aerodynamic flattening/stretching with airspeed.
            let rx = r_cell / sqrt(stretch);
            let ry_front = r_cell * (1.0 + 0.35 * (stretch - 1.0));
            let ry_back = r_cell * stretch;
            let ry_eff = select(ry_back, ry_front, d_along >= 0.0);
            let taper = select(
                clamp(1.0 + 0.38 * (d_along / max(ry_back, 1e-4)), 0.42, 1.0),
                1.0,
                d_along >= 0.0,
            );
            let nx = d_perp / max(rx * taper, 1e-4);
            let ny = d_along / max(ry_eff, 1e-4);
            let dist = sqrt(nx * nx + ny * ny);
            let aa = clamp(aa_base / max(rx, 1e-4), 0.04, 0.38);
            var cov = 1.0 - smoothstep(1.0 - aa, 1.0 + aa, dist);
            if (ramp_w >= 1e-4) {
                cov = cov * drop_fade;
            }

            if (cov > best_cov) {
                // Contact-angle ~72 deg hemisphere slope (sin 72 deg ≈ 0.95).
                let g_perp = nx * 0.95;
                let g_along = ny * 0.82;
                best_dome = flow_perp * g_perp + flow_dir * g_along;
                best_cov = cov;
            }

            // Thin damp wake trailing behind moving drops (d_along < 0).
            let trail_len = ry_back * (1.4 + 0.9 * stretch);
            if (d_along < 0.0 && d_along > -trail_len) {
                let t = clamp(-d_along / max(trail_len, 1e-4), 0.0, 1.0);
                let trail_half_w = rx * mix(0.48, 0.18, t);
                let tw = abs(d_perp) / max(trail_half_w, 1e-4);
                let trail_aa = clamp(aa_base / max(trail_half_w, 1e-4), 0.08, 0.5);
                var trail_profile = (1.0 - smoothstep(1.0 - trail_aa, 1.0 + trail_aa, tw)) * (1.0 - t) * (1.0 - t);
                if (ramp_w >= 1e-4) {
                    trail_profile = trail_profile * drop_fade;
                }
                if (trail_profile > best_trail) {
                    best_trail = trail_profile;
                    if (best_cov < 0.15) {
                        let g_trail = (d_perp / max(trail_half_w, 1e-4)) * 0.42 * trail_profile;
                        best_dome = mix(best_dome, flow_perp * g_trail, trail_profile);
                    }
                }
            }
        }
    }

    return vec4f(best_dome, best_cov, best_trail);
}

// Fine stationary/clinging micro-beads held on the glass by surface tension.
fn eval_micro_drops(
    pane_uv: vec2f,
    cells_per_m: f32,
    seed: f32,
    rain_amount: f32,
    speed_clear: f32,
    time_s: f32,
    m_per_px: f32,
    drying: f32,
) -> vec3f {
    let grid = pane_uv * cells_per_m;
    let id = floor(grid);
    let local = fract(grid);
    let h = rain_hash3(id, seed);
    let spawn_prob = mix(0.14, 0.45, rain_amount) * speed_clear;
    let ramp_w = 0.10 * drying;
    var drop_fade = 1.0;
    if (ramp_w < 1e-4) {
        if (h.z > spawn_prob) {
            return vec3f(0.0);
        }
    } else {
        drop_fade = smoothstep(0.0, ramp_w, spawn_prob - h.z);
        if (drop_fade <= 1e-4) {
            return vec3f(0.0);
        }
    }
    // Smooth droplet splash-and-evaporate lifecycle (exact integer cycles per 600 s).
    let life = fract(time_s * (30.0 / 600.0) + h.z * 7.13);
    let pulse = pow(sin(life * 3.14159265), 0.45);
    let center = vec2f(0.5) + (h.xy - 0.5) * 0.52;
    let d = local - center;
    var r = mix(0.05, 0.11, h.x) * pulse * mix(0.8, 1.05, rain_amount);
    if (ramp_w >= 1e-4) {
        r = r * mix(0.35, 1.0, drop_fade);
    }
    if (r < 0.015) {
        return vec3f(0.0);
    }
    let aa = clamp((m_per_px * cells_per_m * 1.5) / max(r, 1e-4), 0.06, 0.42);
    let dist = length(d) / r;
    var cov = (1.0 - smoothstep(1.0 - aa, 1.0 + aa, dist)) * pulse * 0.75;
    if (ramp_w >= 1e-4) {
        cov = cov * drop_fade;
    }
    let dome = (d / r) * 0.65;
    return vec3f(dome, cov);
}

/// Glass over the lit frame, premultiplied. The pane reflects the sky by Schlick's Fresnel and
/// glints where it mirrors the sun; its tint dims what's behind it and scatters a little light.
/// When exterior windshield rain is enabled and precipitation is active, drops and airflow-driven
/// streaks refract `forward_lit` with curved-dome Fresnel and sun specular highlights. In interior
/// drops-only mode (`draw.emission.w > 1.5`), dry areas add only the light of scratches the sun
/// catches (`windshield_scratches`), and none elsewhere, so cockpit views take no sky reflection or
/// tint.
@fragment
fn fs_glass(in: Varyings, @builtin(front_facing) front_facing: bool) -> @location(0) vec4f {
    // Compute metric pixel footprint in uniform control flow before any rain early-out.
    let m_per_px = max(length(dpdx(in.local_pos)), length(dpdy(in.local_pos)));

    let base_color = material.base_color_factor * textureSample(base_color_tex, mat_sampler, in.uv);
    let rain_mode = draw.emission.w;
    let drops_only = rain_mode > 1.5;
    let rain = clamp(view.detail.z, 0.0, 1.0);
    let eye_dist = length(in.world_pos);
    let dist_fade = 1.0 - smoothstep(4.5, 10.0, eye_dist);

    var n = normalize(in.normal);
    if (!front_facing) {
        n = -n;
    }
    let to_eye = normalize(-in.world_pos);
    // From the seat, the windshield's scratches catch the sun ahead (`windshield_scratches`),
    // added to the frame; with none lit the pane is as before, nothing at all.
    var scratched = vec3f(0.0);
    if (drops_only) {
        scratched = windshield_scratches(in.local_pos, n, to_eye, m_per_px) * forward_light.sun.rgb;
    }
    let scratch_shows = max(scratched.r, max(scratched.g, scratched.b)) > 0.0;
    if (drops_only && (rain <= 1e-4 || dist_fade <= 1e-4)) {
        if (!scratch_shows) {
            discard;
        }
        return vec4f(scratched * fog_through(in.world_pos) * view.eye.y, 0.0);
    }
    let ndotv = clamp(abs(dot(n, to_eye)), 0.0, 1.0);
    let fresnel = 0.04 + 0.96 * pow(1.0 - ndotv, 5.0);
    let sky = forward_light.sky.rgb / 3.14159265;
    let sun = forward_light.sun.rgb;
    let half_way = normalize(normalize(view.sun_ecef.xyz) + to_eye);
    let glint = pow(max(abs(dot(n, half_way)), 0.0), 1200.0) * 80.0 * fresnel;
    let tint = clamp(base_color.a, 0.0, 1.0) * 0.35;
    let scattered = base_color.rgb * tint * (0.6 * sky + 0.02 * sun);
    let alpha = clamp(tint + fresnel, 0.0, 1.0);
    // Behind low-visibility haze the pane fades into it: what's behind is already hazed.
    // Pre-exposed, as the frame it lies over (view.wgsl's eye.y).
    let fog = fog_through(in.world_pos);
    let pane = vec4f(fresnel * sky + glint * sun + scattered, alpha) * fog;
    let dry_out = select(vec4f(pane.rgb * view.eye.y, pane.a), vec4f(scratched * fog * view.eye.y, 0.0), drops_only);

    if (rain_mode < 0.5 || rain <= 1e-4 || dist_fade <= 1e-4) {
        return dry_out;
    }

    // Per-pane fixed orthonormal tangent frame (e1, e2) derived from the pane's own local normal,
    // plus its CPU-integrated 2D displacement so speed changes never rotate or jump the pattern.
    // Curved wrap-around panes (draw.rain_wrap.x > 0) unwrap arc length around (e2, pane_n) so
    // drops stay round across curved side corners with no hard-coded constants.
    let e1 = draw.rain_e1.xyz;
    let e2 = draw.rain_e2.xyz;
    let wrap_r = draw.rain_wrap.x;
    var pane_v = dot(in.local_pos, e2);
    if (wrap_r > 1e-4) {
        let pane_n = cross(e1, e2);
        let dn = max(dot(in.local_pos, pane_n) - draw.rain_wrap.y, 0.02);
        let de2 = pane_v - draw.rain_wrap.z;
        pane_v = atan2(de2, dn) * wrap_r + draw.rain_wrap.z;
    }
    let pane_uv = vec2f(dot(in.local_pos, e1), pane_v);
    let vel = vec2f(draw.rain_e1.w, draw.rain_e2.w);
    let disp = draw.rain_state.xy;
    let time_s = draw.rain_state.z;
    let pane_seed = draw.rain_state.w;
    let drying = clamp(draw.rain_wrap.w, 0.0, 1.0);

    let speed = length(vel);
    let flow_dir = select(vec2f(1.0, 0.0), vel / speed, speed > 1e-4);
    let flow_perp = vec2f(-flow_dir.y, flow_dir.x);
    let stretch = 1.0 + clamp(speed * 2.2, 0.0, 3.6);

    // Layer 1: primary sliding beads / cruise streaks (16 cells/m = 6.25 cm pitch).
    let l1 = eval_sliding_drops(
        pane_uv,
        disp,
        flow_dir,
        flow_perp,
        16.0,
        0.17 + pane_seed,
        rain,
        stretch,
        time_s,
        m_per_px,
        drying,
    );
    // Layer 2: secondary smaller beads moving at 0.75x speed (24 cells/m = 4.17 cm pitch).
    let l2 = eval_sliding_drops(
        pane_uv + vec2f(0.31, 0.47),
        disp * 0.75,
        flow_dir,
        flow_perp,
        24.0,
        0.63 + pane_seed,
        rain,
        1.0 + (stretch - 1.0) * 0.75,
        time_s,
        m_per_px,
        drying,
    );
    // Layer 3: fine surface-tension micro-beads (48 cells/m = 2.08 cm pitch), thinning at high speed.
    let speed_clear = mix(1.0, 0.50, clamp((speed - 0.25) / 1.0, 0.0, 1.0));
    let l3 = eval_micro_drops(
        pane_uv + vec2f(0.19, 0.73),
        48.0,
        0.89 + pane_seed,
        rain,
        speed_clear,
        time_s,
        m_per_px,
        drying,
    );

    // Combine layers smoothly without doubling slopes where drops overlap.
    var dome = l1.xy;
    var bead_cov = l1.z;
    if (l2.z > bead_cov) {
        dome = mix(dome, l2.xy, l2.z);
        bead_cov = l2.z;
    }
    if (l3.z > bead_cov) {
        dome = mix(dome, l3.xy, l3.z);
        bead_cov = l3.z;
    }
    let trail_cov = max(l1.w, l2.w * 0.85);
    let alpha_edge = select(0.06, mix(0.06, 0.14, drying), drying >= 1e-4);
    let rain_alpha_scale = dist_fade * smoothstep(0.0, alpha_edge, rain);
    let drop_cov = clamp(bead_cov + trail_cov * 0.38, 0.0, 1.0) * rain_alpha_scale;

    if (drop_cov <= 1e-4) {
        if (drops_only && !scratch_shows) {
            discard;
        }
        return dry_out;
    }

    // Build an orthonormal tangent frame at the pixel's true normal (stays unit-length even at
    // 90-degree wrap-around corners) and construct the curved hemisphere normal of the water bead.
    let raw_u = (draw.curr_world * vec4f(e1, 0.0)).xyz;
    let proj_u = raw_u - n * dot(n, raw_u);
    let world_u = select(normalize(raw_u), normalize(proj_u), length(proj_u) > 1e-4);
    let outward_n = select(-n, n, front_facing);
    let world_v = normalize(cross(outward_n, world_u));
    let dome_r2 = min(dot(dome, dome), 0.94);
    let dome_z = sqrt(max(1.0 - dome_r2, 0.06));
    let tangent_delta = world_u * dome.x + world_v * dome.y;
    let n_drop = normalize(n * dome_z + tangent_delta);

    // Converging water lens refraction of the pre-exposed lit HDR frame behind the glass.
    let base_uv = in.clip.xy * view.viewport.zw;
    let refract_dist = select(0.012, 0.036, bead_cov > 0.15);
    let shifted_clip = view.view_proj * vec4f(in.world_pos - tangent_delta * refract_dist, 1.0);
    let shifted_w = max(shifted_clip.w, 1e-4);
    let shifted_uv = vec2f(
        shifted_clip.x / shifted_w * 0.5 + 0.5,
        0.5 - shifted_clip.y / shifted_w * 0.5,
    );
    let uv_delta = clamp(shifted_uv - base_uv, vec2f(-0.045), vec2f(0.045));
    let sample_uv = clamp(base_uv + uv_delta, vec2f(0.002), vec2f(0.998));
    let refracted_hdr = textureSampleLevel(forward_lit, forward_sampler, sample_uv, 0.0).rgb;

    // Water Fresnel (F0 = 0.02), hemisphere sky reflection, internal meniscus rim darkening,
    // and crisp sun specular highlight.
    let drop_ndotv = clamp(abs(dot(n_drop, to_eye)), 0.0, 1.0);
    let drop_fresnel = 0.02 + 0.98 * pow(1.0 - drop_ndotv, 5.0);
    let up_ecef = vec3f(view.ecef_to_local[0].z, view.ecef_to_local[1].z, view.ecef_to_local[2].z);
    let sky_hemi = mix(0.10, 1.0, clamp(dot(n_drop, up_ecef) * 0.5 + 0.5, 0.0, 1.0));
    let drop_glint = pow(max(dot(n_drop, half_way), 0.0), 180.0) * 16.0 * drop_fresnel;
    let meniscus_rim = smoothstep(0.55, 0.96, sqrt(dome_r2)) * bead_cov;
    let pane_tint = select(tint, 0.0, drops_only);
    let drop_trans = (1.0 - drop_fresnel) * (1.0 - pane_tint) * mix(1.0, 0.62, meniscus_rim);
    let drop_spec = (drop_fresnel * sky * sky_hemi + drop_glint * sun) * fog * view.eye.y;
    let drop_rgb = refracted_hdr * drop_trans + drop_spec;

    // Exact premultiplied blend between dry glass (transparent 0 in drops_only mode) and drop.
    return vec4f(mix(dry_out.rgb, drop_rgb, drop_cov), mix(dry_out.a, 1.0, drop_cov));
}

/// A spinning two-blade propeller as the disc it sweeps, premultiplied. At radius r a blade's
/// chord covers about chord / (pi r) of the ring, so the disc is denser near the hub; the painted
/// tips sweep a pale ring. `draw.emission.z` is how far the blades have blurred.
@fragment
fn fs_disc(in: Varyings, @builtin(front_facing) front_facing: bool) -> @location(0) vec4f {
    let r = clamp(in.uv.x, 0.0, 1.0);
    let coverage = clamp(0.055 / max(r, 0.12), 0.0, 0.45) * smoothstep(0.1, 0.18, r) * (1.0 - smoothstep(0.97, 1.0, r));
    let tip = smoothstep(0.88, 0.9, r) * (1.0 - smoothstep(0.96, 0.98, r));
    var n = normalize(in.normal);
    if (!front_facing) {
        n = -n;
    }
    let sun_direction = normalize(view.sun_ecef.xyz);
    let light = forward_light.sky.rgb / 3.14159265 + forward_light.sun.rgb * abs(dot(n, sun_direction)) / 3.14159265;
    let paint = mix(vec3f(0.035), vec3f(0.75, 0.7, 0.55), tip);
    let alpha = (coverage + tip * 0.08) * clamp(draw.emission.z, 0.0, 1.0);
    let disc = vec4f(paint * light * alpha, alpha) * fog_through(in.world_pos);
    return vec4f(disc.rgb * view.eye.y, disc.a);
}
