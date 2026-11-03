// Earth atmosphere after Hillaire, "A Scalable and Production Ready Sky and Atmosphere Rendering
// Technique" (EGSR 2020). Lengths are kilometres, coefficients per kilometre. Altitude is measured
// from a sphere of radius BOTTOM, so the LUTs are independent of where on the ellipsoid the eye is.

const PI: f32 = 3.14159265358979;
const BOTTOM: f32 = 6360.0;
const TOP: f32 = 6460.0;
const RAYLEIGH_SCATTERING: vec3f = vec3f(5.802e-3, 13.558e-3, 33.1e-3);
const RAYLEIGH_SCALE_HEIGHT: f32 = 8.0;
const MIE_SCATTERING: f32 = 3.996e-3;
const MIE_EXTINCTION: f32 = 4.44e-3;
const MIE_SCALE_HEIGHT: f32 = 1.2;
const MIE_G: f32 = 0.8;
const OZONE_ABSORPTION: vec3f = vec3f(0.650e-3, 1.881e-3, 0.085e-3);
const OZONE_CENTRE: f32 = 25.0;
const OZONE_HALF_WIDTH: f32 = 15.0;
const GROUND_ALBEDO: vec3f = vec3f(0.3);

struct Medium {
    rayleigh: vec3f,
    mie: vec3f,
    extinction: vec3f,
}

fn medium(height: f32) -> Medium {
    let h = max(height, 0.0);
    let rayleigh_density = exp(-h / RAYLEIGH_SCALE_HEIGHT);
    let mie_density = exp(-h / MIE_SCALE_HEIGHT);
    let ozone_density = max(0.0, 1.0 - abs(h - OZONE_CENTRE) / OZONE_HALF_WIDTH);
    var m: Medium;
    m.rayleigh = RAYLEIGH_SCATTERING * rayleigh_density;
    m.mie = vec3f(MIE_SCATTERING * mie_density);
    m.extinction = m.rayleigh + vec3f(MIE_EXTINCTION * mie_density) + OZONE_ABSORPTION * ozone_density;
    return m;
}

/// Distance along a unit ray from `origin` to the nearest forward hit on a centred sphere, or -1.
fn ray_sphere(origin: vec3f, direction: vec3f, radius: f32) -> f32 {
    let b = dot(origin, direction);
    let c = dot(origin, origin) - radius * radius;
    let discriminant = b * b - c;
    if (discriminant < 0.0) {
        return -1.0;
    }
    let root = sqrt(discriminant);
    let near = -b - root;
    let far = -b + root;
    if (near >= 0.0) {
        return near;
    }
    if (far >= 0.0) {
        return far;
    }
    return -1.0;
}

/// Distance to where the ray leaves the atmosphere or meets the ground, and whether it met the ground.
fn ray_extent(origin: vec3f, direction: vec3f) -> vec2f {
    let ground = ray_sphere(origin, direction, BOTTOM);
    if (ground > 0.0) {
        return vec2f(ground, 1.0);
    }
    return vec2f(max(ray_sphere(origin, direction, TOP), 0.0), 0.0);
}

/// Inverse of the sky-view LUT row mapping in atmosphere_luts.wgsl: rows are dense near the horizon.
/// Azimuth runs clockwise from north, so u wraps.
fn sky_view_uv(direction: vec3f, height: f32) -> vec2f {
    let horizon_cos = sqrt(max(0.0, height * height - BOTTOM * BOTTOM)) / height;
    let beta = acos(clamp(horizon_cos, -1.0, 1.0));
    let horizon_zenith = PI - beta;
    let zenith = acos(clamp(direction.z, -1.0, 1.0));
    var v: f32;
    if (zenith < horizon_zenith) {
        let c = sqrt(clamp(1.0 - zenith / horizon_zenith, 0.0, 1.0));
        v = 0.5 * (1.0 - c);
    } else {
        let c = sqrt(clamp((zenith - horizon_zenith) / beta, 0.0, 1.0));
        v = 0.5 * (1.0 + c);
    }
    var azimuth = atan2(direction.x, direction.y);
    if (azimuth < 0.0) {
        azimuth += 2.0 * PI;
    }
    return vec2f(azimuth / (2.0 * PI), v);
}

/// Aerial perspective froxels reach this far. Slices are spaced quadratically, so near slices are thin.
const AERIAL_MAX_KM: f32 = 400.0;

fn aerial_slice_distance(w: f32) -> f32 {
    return AERIAL_MAX_KM * w * w;
}

fn rayleigh_phase(cos_theta: f32) -> f32 {
    return 3.0 / (16.0 * PI) * (1.0 + cos_theta * cos_theta);
}

/// Cornette-Shanks, which keeps a little energy in the back lobe that Henyey-Greenstein loses.
fn mie_phase(cos_theta: f32) -> f32 {
    let g2 = MIE_G * MIE_G;
    let k = 3.0 / (8.0 * PI) * (1.0 - g2) / (2.0 + g2);
    return k * (1.0 + cos_theta * cos_theta) / pow(1.0 + g2 - 2.0 * MIE_G * cos_theta, 1.5);
}

// Bruneton's transmittance parametrization: uv.y is the horizon distance, uv.x the distance to the
// top of the atmosphere between its minimum and maximum for that height.
fn transmittance_uv(r: f32, mu: f32) -> vec2f {
    let h = sqrt(TOP * TOP - BOTTOM * BOTTOM);
    let rho = sqrt(max(0.0, r * r - BOTTOM * BOTTOM));
    let discriminant = r * r * (mu * mu - 1.0) + TOP * TOP;
    let d = max(0.0, -r * mu + sqrt(max(discriminant, 0.0)));
    let d_min = TOP - r;
    let d_max = rho + h;
    return vec2f((d - d_min) / (d_max - d_min), rho / h);
}

fn transmittance_r_mu(uv: vec2f) -> vec2f {
    let h = sqrt(TOP * TOP - BOTTOM * BOTTOM);
    let rho = h * uv.y;
    let r = sqrt(rho * rho + BOTTOM * BOTTOM);
    let d_min = TOP - r;
    let d_max = rho + h;
    let d = d_min + uv.x * (d_max - d_min);
    var mu = 1.0;
    if (d > 0.0) {
        mu = (h * h - rho * rho - d * d) / (2.0 * r * d);
    }
    return vec2f(r, clamp(mu, -1.0, 1.0));
}

/// Multiple scattering LUT: x is the cosine of the sun zenith angle, y the height fraction.
fn multiscattering_uv(r: f32, mu_sun: f32) -> vec2f {
    return vec2f(clamp(0.5 + 0.5 * mu_sun, 0.0, 1.0), clamp((r - BOTTOM) / (TOP - BOTTOM), 0.0, 1.0));
}
