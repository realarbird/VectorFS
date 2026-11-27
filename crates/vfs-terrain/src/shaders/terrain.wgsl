// Streamed terrain into the G-buffer. Prepended with view.wgsl. Each node is drawn relative to its
// own centre, which arrives eye-relative per draw, so positions stay precise at any distance.

@group(0) @binding(0) var<uniform> view: View;

struct Draw {
    // xyz: node centre minus eye, metres.
    origin: vec4f,
    // Maps node texture coordinates into the imagery tile: xy scale, zw offset.
    imagery: vec4f,
    // xyz: node centre, ECEF modulo DETAIL_PERIOD_M; w: the imagery's texel, metres.
    detail: vec4f,
}
@group(1) @binding(0) var<uniform> draw: Draw;
@group(2) @binding(0) var imagery: texture_2d<f32>;
@group(2) @binding(1) var imagery_sampler: sampler;

struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
}

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) uv: vec2f,
    @location(2) current: vec4f,
    @location(3) previous: vec4f,
    // The point in ECEF modulo DETAIL_PERIOD_M, metres, and the imagery's texel there.
    @location(4) detail: vec3f,
    @location(5) @interpolate(flat) texel: f32,
}

struct GBuffer {
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}

@vertex
fn vs_main(vertex: Vertex) -> Varyings {
    let world = draw.origin.xyz + vertex.position;
    var out: Varyings;
    out.clip = view.view_proj * vec4f(world, 1.0);
    out.current = out.clip;
    out.previous = view.prev_view_proj * vec4f(world, 1.0);
    out.normal = vertex.normal;
    out.uv = vertex.uv * draw.imagery.xy + draw.imagery.zw;
    out.detail = draw.detail.xyz + vertex.position;
    out.texel = draw.detail.w;
    return out;
}

// Satellite photos carry the haze and exposure of the day they were taken. A slight lift in
// saturation and gain brings them back toward surface albedo before the sun lights them; more
// turns irrigated fields neon under a low sun.
const IMAGERY_GAIN: f32 = 1.03;
const IMAGERY_SATURATION: f32 = 1.06;
// Photos already hold the shadows of the day they were taken, and the sun darkens shaded slopes
// again. The darkest texels move part of the way up to a floor (linear), keeping their hue.
const SHADOW_FLOOR: f32 = 0.03;
const SHADOW_LIFT: f32 = 0.5;
// Clouds baked into the photos would otherwise light up like snowfields.
const ALBEDO_CEILING: f32 = 0.8;

// Near the ground the photo runs out: its texels are half a metre across at best, and grass, soil
// and stones vary far finer. Value noise in octaves from DETAIL_LONGEST_M down to a sixteenth of a
// metre stands for that, modulating the photo's albedo by DETAIL_CONTRAST per octave. An octave
// shows only where the photo's texels are too coarse to hold it, fading out between one and four
// texels, and where the pixels are fine enough to show it, fading in between 1.5 and 3 pixels a
// wavelength: so the photo is never textured over, and nothing finer than a pixel shimmers. The
// noise is in ECEF, wrapped every DETAIL_PERIOD_M (lib.rs) so it stays precise in single floats,
// and continuous across nodes. Estimates, standing for the land-class detail sets the plan names.
const DETAIL_PERIOD_M: f32 = 4096.0;
const DETAIL_LONGEST_M: f32 = 4.0;
const DETAIL_OCTAVES: i32 = 7;
const DETAIL_CONTRAST: f32 = 0.2;
// The same octaves as relief: a bump this share of its wavelength high, tilting the shading
// normal by the bumps' slope across the pixel, so a low sun picks out the ground's unevenness.
// An estimate; it moves nothing, as the ground stays where physics has it.
const DETAIL_RELIEF: f32 = 0.02;

// A value from -1 to 1 for lattice point `c`, its octave `octave`, the lattice wrapping every
// `cells`.
fn detail_lattice(c: vec3i, cells: i32, octave: i32) -> f32 {
    let w = vec3u(((c % cells) + cells) % cells);
    var h = (w.x * 0x8da6b343u) ^ (w.y * 0xd8163841u) ^ (w.z * 0xcb1ab31fu) ^ (u32(octave) * 0x9e3779b9u);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 8388608.0 - 1.0;
}

// Value noise at `p`, in lattice cells, smoothly interpolated, wrapping every `cells`.
fn detail_noise(p: vec3f, cells: i32, octave: i32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let c = vec3i(i);
    let n = cells;
    let a = mix(detail_lattice(c, n, octave), detail_lattice(c + vec3i(1, 0, 0), n, octave), u.x);
    let b = mix(detail_lattice(c + vec3i(0, 1, 0), n, octave), detail_lattice(c + vec3i(1, 1, 0), n, octave), u.x);
    let d = mix(detail_lattice(c + vec3i(0, 0, 1), n, octave), detail_lattice(c + vec3i(1, 0, 1), n, octave), u.x);
    let e = mix(detail_lattice(c + vec3i(0, 1, 1), n, octave), detail_lattice(c + vec3i(1, 1, 1), n, octave), u.x);
    return mix(mix(a, b, u.y), mix(d, e, u.y), u.z);
}

// The factor on the photo's albedo at `p` (wrapped ECEF, metres) where its texels are `texel`
// metres and a pixel covers `footprint` metres, and the bumps' height there, metres.
fn ground_detail(p: vec3f, texel: f32, footprint: f32) -> vec2f {
    var sum = 0.0;
    var height = 0.0;
    var wavelength = DETAIL_LONGEST_M;
    for (var octave = 0; octave < DETAIL_OCTAVES; octave++) {
        let shown = smoothstep(1.5, 3.0, wavelength / footprint)
            * (1.0 - smoothstep(texel, 4.0 * texel, wavelength));
        if (shown > 0.0) {
            let cells = i32(round(DETAIL_PERIOD_M / wavelength));
            let n = shown * detail_noise(p / wavelength, cells, octave);
            sum += n;
            height += n * DETAIL_RELIEF * wavelength;
        }
        wavelength *= 0.5;
    }
    return vec2f(clamp(1.0 + DETAIL_CONTRAST * sum, 0.5, 1.5), height);
}

// `normal` tilted by the slope of a bump `height` that changes across the pixel by `dhx` and
// `dhy`, the surface moving `dpx` and `dpy` (Mikkelsen's surface gradient).
fn bumped(normal: vec3f, dpx: vec3f, dpy: vec3f, dhx: f32, dhy: f32) -> vec3f {
    let r1 = cross(dpy, normal);
    let r2 = cross(normal, dpx);
    let det = dot(dpx, r1);
    if (abs(det) < 1e-12) {
        return normal;
    }
    return normalize(abs(det) * normal - sign(det) * (dhx * r1 + dhy * r2));
}

@fragment
fn fs_main(in: Varyings) -> GBuffer {
    // Taken first, in uniform control flow.
    let dpx = dpdx(in.detail);
    let dpy = dpdy(in.detail);
    let footprint = max(length(dpx), length(dpy));
    var photo: vec3f;
    if (view.detail.x != 0.0) {
        // Upscaled: sample as sharp as the output shows the ground, not the smaller render.
        photo = textureSampleBias(imagery, imagery_sampler, in.uv, view.detail.x).rgb;
    } else {
        photo = textureSample(imagery, imagery_sampler, in.uv).rgb;
    }
    let luma = dot(photo, vec3f(0.2126, 0.7152, 0.0722));
    let lifted = mix(luma, max(luma, SHADOW_FLOOR), SHADOW_LIFT);
    let shade = photo * (lifted / max(luma, 1e-4));
    let graded = mix(vec3f(lifted), shade, IMAGERY_SATURATION) * IMAGERY_GAIN;
    let detail = ground_detail(in.detail, in.texel, max(footprint, 1e-4));
    let albedo = clamp(graded * detail.x, vec3f(0.0), vec3f(ALBEDO_CEILING));
    // In uniform control flow: `view` is uniform, and nothing above branches per pixel.
    let normal = bumped(normalize(in.normal), dpx, dpy, dpdx(detail.y), dpdy(detail.y));
    var out: GBuffer;
    out.albedo = vec4f(albedo, 1.0);
    out.normal = vec4f(normal, 0.92);
    out.motion = in.current.xy / in.current.w - in.previous.xy / in.previous.w;
    out.emissive = vec4f(0.0);
    return out;
}
