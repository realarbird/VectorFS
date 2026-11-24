// The night sky's stars: each a sprite two pixels across giving off the star's illuminance at the
// eye, dimmed by the atmosphere along its line of sight, drawn where nothing nearer was (the sky)
// and added to the resolved frame before the clouds lie over it. Prepended with atmosphere.wgsl
// and view.wgsl; SPRITE_PROFILE is written in ahead of this file from stars.rs.

struct Stars {
    // x, y: cosine and sine of the Earth's turn from the stars (Greenwich sidereal time); z: one
    // pixel's angle at the frame's centre, radians; w: unused.
    turn: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> stars: Stars;
@group(1) @binding(1) var transmittance_lut: texture_2d<f32>;
@group(1) @binding(2) var lut_sampler: sampler;

struct StarIn {
    // Towards the star in J2000 equatorial axes: x to the vernal equinox, z to the north pole.
    @location(0) direction: vec3f,
    // Its illuminance at the top of the atmosphere in frame units, coloured.
    @location(1) light: vec3f,
}

struct StarOut {
    @builtin(position) clip: vec4f,
    @location(0) corner: vec2f,
    @location(1) colour: vec3f,
}

@vertex
fn vs_star(@builtin(vertex_index) index: u32, star: StarIn) -> StarOut {
    let corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
        vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0),
    );
    let corner = corners[index % 6u];
    // Into ECEF axes: the Earth turns east under the stars by the sidereal angle.
    let c = stars.turn.x;
    let s = stars.turn.y;
    let d = star.direction;
    let towards = vec3f(d.x * c + d.y * s, d.y * c - d.x * s, d.z);
    let side = normalize(cross(towards, select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(towards.z) > 0.9)));
    let up = cross(side, towards);
    let half = stars.turn.z;
    var out: StarOut;
    // A direction, at infinite distance: depth 0, behind everything drawn.
    out.clip = view.view_proj * vec4f(towards + (side * corner.x + up * corner.y) * half, 0.0);
    out.corner = corner;
    // Through the atmosphere from the eye; none below the horizon, where the ground is.
    let eye_up = vec3f(view.ecef_to_local[0].z, view.ecef_to_local[1].z, view.ecef_to_local[2].z);
    let r = BOTTOM + max(view.eye.x, 0.001);
    let mu = dot(towards, eye_up);
    let horizon = -sqrt(max(1.0 - (BOTTOM / r) * (BOTTOM / r), 0.0));
    var through = vec3f(0.0);
    if (mu > horizon) {
        through = textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(r, mu), 0.0).rgb;
    }
    // And behind whatever low-visibility haze lies along the way.
    out.colour = star.light * through * fog_through(towards * 1.0e6) / (SPRITE_PROFILE * half * half);
    return out;
}

@fragment
fn fs_star(in: StarOut) -> @location(0) vec4f {
    let core = 1.0 - smoothstep(0.0, 1.0, length(in.corner));
    return vec4f(in.colour * core * core * view.eye.y, 0.0);
}
