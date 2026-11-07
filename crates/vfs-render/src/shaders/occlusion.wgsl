// Ground-truth ambient occlusion (Jimenez et al. 2016): how much of each pixel's cosine-weighted
// hemisphere sees past nearby geometry. Two slices through the view direction per pixel, each
// marched both ways for its highest horizon, the visible arc integrated in closed form. A 4×4
// pattern rotates the slices from pixel to pixel and the blur averages it out. Prepended with
// view.wgsl.

struct Occlusion {
    // The camera's axes in ECEF: right, up and forward.
    right: vec4f,
    up: vec4f,
    forward: vec4f,
    // x: radius in metres, y: largest radius in pixels, z: pixels per radian, w: frame index.
    params: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> occlusion: Occlusion;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var normal_tex: texture_2d<f32>;

const PI: f32 = 3.14159265;
const HALF_PI: f32 = 1.57079633;
const SLICES: u32 = 2u;
const STEPS: u32 = 6u;

struct Varyings {
    @builtin(position) position: vec4f,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Varyings {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Varyings;
    out.position = vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

/// A pixel's position in camera space: x right, y up, z forward, metres from the eye.
fn camera_position(coord: vec2i, depth: f32) -> vec3f {
    let ndc = vec2f(
        (f32(coord.x) + 0.5) * view.viewport.z * 2.0 - 1.0,
        1.0 - (f32(coord.y) + 0.5) * view.viewport.w * 2.0,
    );
    let world = view.inv_view_proj * vec4f(ndc, depth, 1.0);
    let p = world.xyz / world.w;
    return vec3f(dot(p, occlusion.right.xyz), dot(p, occlusion.up.xyz), dot(p, occlusion.forward.xyz));
}

/// A 4×4 ordered pattern in [0, 1): every value once in any 4×4 block.
fn bayer(coord: vec2i) -> f32 {
    var pattern = array<u32, 16>(0u, 8u, 2u, 10u, 12u, 4u, 14u, 6u, 3u, 11u, 1u, 9u, 15u, 7u, 13u, 5u);
    return f32(pattern[u32(coord.x & 3) + 4u * u32(coord.y & 3)]) / 16.0;
}

/// The cosine-weighted part of a slice between the view direction and horizon `h`, for a normal
/// at angle `n` in the slice.
fn arc(h: f32, n: f32) -> f32 {
    return 0.25 * (cos(n) + 2.0 * h * sin(n) - cos(2.0 * h - n));
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4f {
    let coord = vec2i(in.position.xy);
    let depth = textureLoad(depth_tex, coord, 0);
    if (depth <= 0.0) {
        return vec4f(1.0);
    }
    let p = camera_position(coord, depth);
    let distance = length(p);
    // The radius on screen, capped; under a pixel there is nothing to find.
    let radius_px = min(occlusion.params.x / distance * occlusion.params.z, occlusion.params.y);
    if (radius_px < 1.0) {
        return vec4f(1.0);
    }
    let radius = radius_px * distance / occlusion.params.z;
    let ecef_normal = normalize(textureLoad(normal_tex, coord, 0).xyz);
    let n = vec3f(
        dot(ecef_normal, occlusion.right.xyz),
        dot(ecef_normal, occlusion.up.xyz),
        dot(ecef_normal, occlusion.forward.xyz),
    );
    let v = -p / distance;
    let size = vec2i(textureDimensions(depth_tex));
    let rotation = fract(bayer(coord) + occlusion.params.w * 0.618034);
    let jitter = fract(bayer(coord.yx + vec2i(1, 2)) + occlusion.params.w * 0.754878);

    var visible = 0.0;
    for (var slice = 0u; slice < SLICES; slice++) {
        let phi = (f32(slice) + rotation) * PI / f32(SLICES);
        let direction = vec2f(cos(phi), sin(phi));
        let axis = normalize(cross(vec3f(direction, 0.0), v));
        let projected = n - axis * dot(n, axis);
        let projected_length = length(projected);
        if (projected_length < 1e-4) {
            continue;
        }
        let ortho = vec3f(direction, 0.0) - dot(vec3f(direction, 0.0), v) * v;
        let normal_angle = sign(dot(ortho, projected)) * acos(clamp(dot(projected, v) / projected_length, -1.0, 1.0));
        // Cosines of the highest horizons against -direction and +direction.
        var horizons = vec2f(-1.0);
        for (var side = 0u; side < 2u; side++) {
            let towards = select(-1.0, 1.0, side == 1u);
            for (var k = 0u; k < STEPS; k++) {
                let t = (f32(k) + jitter) / f32(STEPS);
                let offset = max(t * t * radius_px, f32(k) + 1.0);
                let sample_coord = coord + vec2i(round(vec2f(direction.x, -direction.y) * towards * offset));
                if (any(sample_coord < vec2i(0)) || any(sample_coord >= size)) {
                    break;
                }
                let sample_depth = textureLoad(depth_tex, sample_coord, 0);
                if (sample_depth <= 0.0) {
                    continue;
                }
                let h = camera_position(sample_coord, sample_depth) - p;
                let reach = length(h);
                // Geometry beyond the radius fades out rather than casting a hard edge.
                let weight = clamp((radius - reach) / (0.4 * radius), 0.0, 1.0);
                let cos_h = mix(-1.0, dot(h / max(reach, 1e-6), v), weight);
                horizons[side] = max(horizons[side], cos_h);
            }
        }
        let h0 = normal_angle + max(-acos(clamp(horizons.x, -1.0, 1.0)) - normal_angle, -HALF_PI);
        let h1 = normal_angle + min(acos(clamp(horizons.y, -1.0, 1.0)) - normal_angle, HALF_PI);
        visible += projected_length * (arc(h0, normal_angle) + arc(h1, normal_angle));
    }
    // One slice can exceed one; the blur's average over the pattern does not.
    return vec4f(visible / f32(SLICES));
}
