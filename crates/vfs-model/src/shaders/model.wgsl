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
    // x: emitted radiance per unit emissive factor, y: emitted radiance of white on a panel face.
    emission: vec4f,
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
}

struct GBuffer {
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}

@vertex
fn vs_main(vertex: Vertex) -> Varyings {
    var out: Varyings;
    let world_curr = (draw.curr_world * vec4f(vertex.position, 1.0)).xyz;
    let world_prev = (draw.prev_world * vec4f(vertex.position, 1.0)).xyz;
    out.clip = view.view_proj * vec4f(world_curr, 1.0);
    out.world_pos = world_curr;
    out.normal = (draw.normal_matrix * vec4f(vertex.normal, 0.0)).xyz;
    out.tangent = (draw.normal_matrix * vec4f(vertex.tangent.xyz, 0.0)).xyz;
    out.tangent_sign = vertex.tangent.w;
    out.uv = vertex.uv;
    out.current = out.clip;
    out.previous = view.prev_view_proj * vec4f(world_prev, 1.0);
    return out;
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
    let roughness = clamp(material.roughness_normal_occ_cutoff.x * mr_sample.g, 0.04, 1.0);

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

    var out: GBuffer;
    out.albedo = vec4f(final_albedo, occlusion);
    out.normal = vec4f(ecef_normal, roughness);
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    out.emissive = vec4f(max(emitted, vec3f(0.0)), 0.0);
    return out;
}

/// Glass over the lit frame, premultiplied. The pane reflects the sky by Schlick's Fresnel and
/// glints where it mirrors the sun; its tint dims what's behind it and scatters a little light.
@fragment
fn fs_glass(in: Varyings, @builtin(front_facing) front_facing: bool) -> @location(0) vec4f {
    let base_color = material.base_color_factor * textureSample(base_color_tex, mat_sampler, in.uv);
    var n = normalize(in.normal);
    if (!front_facing) {
        n = -n;
    }
    let to_eye = normalize(-in.world_pos);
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
    let pane = vec4f(fresnel * sky + glint * sun + scattered, alpha) * fog_through(in.world_pos);
    return vec4f(pane.rgb * view.eye.y, pane.a);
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
