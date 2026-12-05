// One cumulus layer, ray marched at reduced resolution and composited over the resolved frame.
// Prepended with atmosphere.wgsl and view.wgsl. A port of the web build's cloud pass: a shell
// between the layer's base and top on a sphere the Earth's size, density from tiling Worley and
// value noise, a short march towards the sun for self-shadowing, and a two-lobe phase function.
// The start of each march is dithered per pixel and per frame; the temporal pass averages it out.

struct Clouds {
    // xyz: up at the eye in ECEF axes, w: the eye's height above the ellipsoid, metres.
    up: vec4f,
    // Base, top and the ground under the eye, metres above the ellipsoid; w: coverage, 0 to 1.
    layer: vec4f,
    // xyz: wind drift of the shape noise, metres; w: visibility, metres.
    shape_offset: vec4f,
    // xyz: drift of the detail noise; w: frame index.
    detail_offset: vec4f,
    // xyz: drift of the coverage noise; w: march steps.
    cover_offset: vec4f,
    // x: full-size pixels across one march pixel.
    march: vec4f,
    // xyz: where the eye's point falls in the cirrus noise; w: the cirrus cover, 0 to 1.
    cirrus_offset: vec4f,
    // Rows of the matrix taking an eye-relative point into the cirrus noise; the first's w: the
    // sheet's height above the ellipsoid, metres.
    cirrus_x: vec4f,
    cirrus_y: vec4f,
    cirrus_z: vec4f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> clouds: Clouds;
@group(0) @binding(2) var noise: texture_3d<f32>;
@group(0) @binding(3) var noise_sampler: sampler;
@group(0) @binding(4) var depth_tex: texture_depth_2d;
@group(0) @binding(5) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(6) var lut_sampler: sampler;
@group(0) @binding(7) var<storage, read> sky_irradiance: vec4f;
@group(0) @binding(8) var march_tex: texture_2d<f32>;
@group(0) @binding(9) var march_sampler: sampler;
@group(0) @binding(10) var<uniform> cloud_shadow: CloudShadow;
// The composite's alone: what the haze's light (haze_light.wgsl) needs of the shadow map.
@group(0) @binding(11) var cloud_shadow_map: texture_2d<f32>;
@group(0) @binding(12) var cloud_shadow_sampler: sampler;
// The light the lamps below send up onto the base (haze_light.wgsl's cloud_glow): the march's and
// the composite's.
@group(0) @binding(13) var cloud_glow_map: texture_2d<f32>;

const EARTH_RADIUS: f32 = 6371000.0;
const SHAPE_SCALE: f32 = 5200.0;
const DETAIL_SCALE: f32 = 610.0;
const COVERAGE_SCALE: f32 = 46000.0;
const LONGEST_MARCH: f32 = 42000.0;
// Extinction per metre at full density, for light crossing the layer.
const EXTINCTION: f32 = 0.012;
// Steps through the layer towards the sun for each texel of the shadow map.
const SHADOW_STEPS: i32 = 16;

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

fn altitude_at(p: vec3f) -> f32 {
    return clouds.up.w + dot(p, clouds.up.xyz) + dot(p, p) / (2.0 * EARTH_RADIUS);
}

/// Distances along a ray with up-component `mu` where the altitude reaches `a`, in a stable
/// small-curvature expansion; negative when it never does.
fn shell(a: f32, mu: f32) -> vec2f {
    let d = mu * mu - 2.0 * (clouds.up.w - a) / EARTH_RADIUS;
    if (d < 0.0) {
        return vec2f(-1.0);
    }
    let root = sqrt(d);
    return EARTH_RADIUS * vec2f(-mu - root, -mu + root);
}

fn remap(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    return c + (x - a) * (d - c) / (b - a);
}

fn density(p: vec3f, detailed: bool) -> f32 {
    let base = clouds.layer.x;
    let top = clouds.layer.y;
    let fraction = clamp((altitude_at(p) - base) / (top - base), 0.0, 1.0);
    let profile = smoothstep(0.0, 0.1, fraction) * (1.0 - smoothstep(0.45, 1.0, fraction));
    let cover = textureSampleLevel(noise, noise_sampler, (p + clouds.cover_offset.xyz) / COVERAGE_SCALE, 0.0).r;
    let amount = clamp(clouds.layer.w * 1.3 + (cover - 0.5) * 0.8, 0.0, 1.0);
    let shape = textureSampleLevel(noise, noise_sampler, (p + clouds.shape_offset.xyz) / SHAPE_SCALE, 0.0).rg;
    let body = clamp(remap(shape.r * 0.72 + shape.g * 0.28, 1.0 - amount, 1.0, 0.0, 1.0), 0.0, 1.0) * profile;
    if (body <= 0.0 || !detailed) {
        return body;
    }
    let fine = textureSampleLevel(noise, noise_sampler, (p + clouds.detail_offset.xyz) / DETAIL_SCALE, 0.0).rg;
    return clamp(body - (1.0 - fine.g * 0.6 - fine.r * 0.4) * 0.34 * (1.0 - body), 0.0, 1.0);
}

fn phase(c: f32, g: f32) -> f32 {
    let h = g * g;
    return (1.0 - h) / (12.566 * pow(1.0 + h - 2.0 * g * c, 1.5));
}

/// How much sunlight reaches `start` through the layer: five widening steps for the nearby
/// shape (922 m), then one sample standing for the rest of the way to the layer's top. Without
/// it a point low in a deck under a low sun, with kilometres of cloud still towards the sun, was
/// lit as if 922 m of it were all.
fn light_march(start: vec3f, sun: vec3f) -> f32 {
    var p = start;
    var optical = 0.0;
    var stride = 70.0;
    for (var i = 0; i < 5; i++) {
        p += sun * stride;
        optical += density(p, false) * stride;
        stride *= 1.5;
    }
    let rise = dot(sun, clouds.up.xyz);
    let rest = min((clouds.layer.y - altitude_at(p)) / max(rise, 0.05), LONGEST_MARCH);
    if (rest > 0.0) {
        optical += density(p + sun * (0.5 * rest), false) * rest;
    }
    return exp(-optical * EXTINCTION);
}

/// Sunlight reaching altitude `height` metres, through the atmosphere above it, or none once the
/// sun has set below that altitude's horizon: the table is only defined above it.
fn sunlight(height: f32, cos_zenith: f32) -> vec3f {
    let r = BOTTOM + max(height, 1.0) / 1000.0;
    let horizon = -sqrt(max(1.0 - (BOTTOM / r) * (BOTTOM / r), 0.0));
    let above = smoothstep(horizon - 0.01, horizon + 0.01, cos_zenith);
    let uv = transmittance_uv(r, max(cos_zenith, horizon));
    return textureSampleLevel(transmittance_lut, lut_sampler, uv, 0.0).rgb * view.sun_ecef.w * above;
}

/// Where along the view ray the layer begins, metres; negative when the ray misses it.
fn entry(mu: f32) -> f32 {
    let height = clouds.up.w;
    if (height < clouds.layer.x) {
        return shell(clouds.layer.x, mu).y;
    }
    if (height > clouds.layer.y) {
        return shell(clouds.layer.y, mu).x;
    }
    return 0.0;
}

// How much of the sky's light a cloud in the Earth's shadow gives back (fs_march). An estimate.
const SKY_ALONE: f32 = 0.6;

@fragment
fn fs_march(in: Varyings) -> @location(0) vec4f {
    // Cirrus alone: no cumulus to march.
    if (clouds.layer.w <= 0.0) {
        return vec4f(0.0);
    }
    let near = view.inv_view_proj * vec4f(in.clip, 1.0, 1.0);
    let ray = normalize(near.xyz / near.w);
    let up = clouds.up.xyz;
    let mu = dot(ray, up);
    let base = clouds.layer.x;
    let top = clouds.layer.y;
    let lower = shell(base, mu);
    let upper = shell(top, mu);
    let height = clouds.up.w;
    var start = 0.0;
    var finish = 0.0;
    if (height < base) {
        if (lower.y < 0.0) {
            return vec4f(0.0);
        }
        start = lower.y;
        finish = upper.y;
    } else if (height > top) {
        if (upper.x < 0.0) {
            return vec4f(0.0);
        }
        start = upper.x;
        finish = select(upper.y, lower.x, lower.x > 0.0);
    } else {
        finish = select(upper.y, lower.x, lower.x > 0.0);
    }
    // Stop at the farthest surface in this pixel's footprint of the full-size depth, or go on
    // past it where any of the footprint is sky. The composite takes the cloud off each full-size
    // pixel whose surface is nearer than the layer. Stopping at the nearest surface instead left
    // the footprint's sky pixels without their cloud: a band of clear sky along the horizon and
    // around every silhouette, bright towards a low sun.
    let full = vec2i(textureDimensions(depth_tex));
    let footprint = i32(clouds.march.x);
    let corner = vec2i(floor(in.position.xy)) * footprint;
    var farthest = 1.0;
    for (var y = 0; y < footprint; y++) {
        for (var x = 0; x < footprint; x++) {
            farthest = min(farthest, textureLoad(depth_tex, clamp(corner + vec2i(x, y), vec2i(0), full - 1), 0));
        }
    }
    if (farthest > 0.0) {
        let surface = view.inv_view_proj * vec4f(in.clip, farthest, 1.0);
        finish = min(finish, length(surface.xyz / surface.w));
        // Rays stop at the ground under the eye too, where no terrain is drawn. Not where the
        // footprint holds sky: along the horizon its centre ray dips under the ground while the
        // sky pixels above it look on into the deck.
        let terrain = shell(clouds.layer.z, mu);
        if (terrain.x > 0.0) {
            finish = min(finish, terrain.x);
        }
    }
    finish = min(finish, start + LONGEST_MARCH);
    if (finish <= start) {
        return vec4f(0.0);
    }

    let steps = max(clouds.cover_offset.w, 1.0);
    let stride = (finish - start) / steps;
    let pixel = in.position.xy;
    let dither = fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715))) + clouds.detail_offset.w * 0.61803399);
    var t = start + stride * dither;
    var transmittance = 1.0;
    let sun = normalize(view.sun_ecef.xyz);
    let cosine = dot(ray, sun);
    let scatter = mix(phase(cosine, 0.72), phase(cosine, -0.2), 0.32);
    // Light inside a cloud has scattered many times, which whitens and brightens it; the sky's
    // light alone leaves cloud bases a dark blue. Raised 2.4 times and whitened, the sky term
    // stands in for the sunlight scattered so, so it goes with the sun: in proportion to the
    // sunlight reaching the layer's top, face on (a cumulus takes the sun on its sides too, so
    // a sunset still lights it), until that matches the sky's light, past that in full. Only as
    // the sun sets at the layer does it fade, and in the Earth's shadow the sky alone lights the
    // cloud: kept, the boost left dusk cumulus pale grey-white against the pink sky.
    let luma = vec3f(0.2126, 0.7152, 0.0722);
    let sky_radiance = sky_irradiance.rgb / 3.14159265;
    let sun_at_top = sunlight(top, dot(sun, up));
    let scattered = clamp(dot(sun_at_top, luma) / max(dot(sky_irradiance.rgb, luma), 1e-12), 0.0, 1.0);
    let boosted = mix(sky_radiance, vec3f(dot(sky_radiance, luma)), 0.6) * 2.4;
    // Lit by the sky alone, a cloud gives back less than a white surface under the whole sky: some
    // of the light goes out through its far sides and base onto the dark ground, and the sides
    // in view take only the half of the sky they face. SKY_ALONE of the sky's light, an estimate
    // the user judged against the dusk frames (they read pale against the sky at the full light).
    // Taken whole in full sun, so daylit cloud is drawn as before, to the bit.
    let sky = select(mix(sky_radiance * SKY_ALONE, boosted, scattered), boosted, scattered >= 1.0);
    // Low in a covering layer the light has come down through it: the light it lets out of its
    // base, CLOUD_DIFFUSE of the sun and sky on its top, the light the resolve gives the ground
    // under it (sky_light), so a deck seen from below is as bright as the light it sheds, and grey.
    let rise = max(dot(sun, up), 0.0);
    // At night the moon's light on its top too (haze_light.wgsl's moonlight).
    let moon_on_top = moonlight(BOTTOM + top / 1000.0) * max(view.moon.z, 0.0);
    let shed = (sunlight(top, rise) * rise + sky_irradiance.rgb + moon_on_top) * CLOUD_DIFFUSE / 3.14159265;
    let low = mix(sky * 0.45, shed, clouds.layer.w);
    var light = vec3f(0.0);
    for (var i = 0; i < i32(steps); i++) {
        if (transmittance <= 0.015) {
            break;
        }
        let p = ray * t;
        t += stride;
        var d = density(p, false);
        if (d <= 0.0) {
            continue;
        }
        d = density(p, true);
        if (d <= 0.0) {
            continue;
        }
        let altitude = altitude_at(p);
        let direct = light_march(p, sun);
        let powder = 1.0 - exp(-d * 9.0);
        let absorbed = exp(-d * stride * 0.014);
        let fraction = clamp((altitude - base) / (top - base), 0.0, 1.0);
        // At night over a town the lamps' light from below: at the base what the layer gives back
        // of it, 1 - CLOUD_DIFFUSE, and higher up what it lets through.
        let glow = cloud_glow(p) / 3.14159265 * mix(1.0 - CLOUD_DIFFUSE, CLOUD_DIFFUSE, fraction);
        let energy = sunlight(altitude, dot(sun, up)) * direct * scatter * 7.5 * mix(0.55, 1.0, powder)
            + mix(low, sky, fraction) + glow;
        light += transmittance * (1.0 - absorbed) * energy;
        transmittance *= absorbed;
    }
    // Distant cloud dissolves into the sky behind it, standing in for the air between: broken
    // cloud fades towards the horizon. Under a covering layer every ray from beneath meets the
    // deck, and its far base and the air under it take the same light the deck sheds, so the
    // deck runs on to the horizon; faded, it opened a band of clear sky there.
    let cover = clouds.layer.w;
    let fade = mix(exp(-start / max(clouds.shape_offset.w * 2.2, 500.0)), 1.0, cover * cover);
    // The march stops once 1.5% of the light behind still gets through. That 1.5% of the sun's
    // disc would outshine the cloud, so cloud that dense is opaque.
    let opacity = select(1.0 - transmittance, 1.0, transmittance <= 0.015);
    // Pre-exposed, as the frame it lies over (view.wgsl's eye.y).
    return vec4f(light * view.eye.y, opacity) * fade;
}

/// Whether the reduced march left texel `texel` empty because all of its footprint is a surface
/// nearer than where `ray` (with `mu` and `starts` from it) meets the layer, as fs_march decides.
fn blocked(texel: vec2i, clip: vec2f, mu: f32, starts: f32) -> bool {
    let full = vec2i(textureDimensions(depth_tex));
    let footprint = i32(clouds.march.x);
    let corner = texel * footprint;
    var farthest = 1.0;
    for (var y = 0; y < footprint; y++) {
        for (var x = 0; x < footprint; x++) {
            farthest = min(farthest, textureLoad(depth_tex, clamp(corner + vec2i(x, y), vec2i(0), full - 1), 0));
        }
    }
    if (farthest <= 0.0) {
        return false;
    }
    let surface = view.inv_view_proj * vec4f(clip, farthest, 1.0);
    let terrain = shell(clouds.layer.z, mu);
    return length(surface.xyz / surface.w) <= starts || (terrain.x > 0.0 && terrain.x <= starts);
}

/// The reduced march's cloud at this full-size pixel: filtered as the sampler does, except that a
/// texel the march left empty for a nearer surface takes no share. Filtering one in left the sky
/// pixels beside a silhouette, or along an odd row's horizon, with a quarter of their cloud
/// missing: a rim of the clear sky behind it, bright towards a low sun. Only where some of the
/// four texels are empty and some aren't does it look further than the sampler.
fn reduced_cloud(position: vec2f, clip: vec2f, mu: f32, starts: f32) -> vec4f {
    let uv = position * view.viewport.zw;
    let filtered = textureSampleLevel(march_tex, march_sampler, uv, 0.0);
    let alphas = textureGather(3, march_tex, march_sampler, uv);
    let empty = alphas <= vec4f(0.0);
    if (all(empty) || !any(empty)) {
        return filtered;
    }
    let size = vec2i(textureDimensions(march_tex));
    let at = uv * vec2f(size) - 0.5;
    let first = vec2i(floor(at));
    let f = at - floor(at);
    var sum = vec4f(0.0);
    var weights = 0.0;
    for (var i = 0; i < 4; i++) {
        let step = vec2i(i & 1, i >> 1u);
        let texel = clamp(first + step, vec2i(0), size - 1);
        let cloud = textureLoad(march_tex, texel, 0);
        if (cloud.a <= 0.0 && blocked(texel, clip, mu, starts)) {
            continue;
        }
        let w = select(1.0 - f.x, f.x, step.x == 1) * select(1.0 - f.y, f.y, step.y == 1);
        sum += cloud * w;
        weights += w;
    }
    return select(filtered, sum / weights, weights > 0.0);
}

// Cirrus: a thin sheet of ice streaks (clouds.rs's CirrusAnchor has their direction and drift).
// The densest streaks have an optical depth of CIRRUS_DEPTH straight up, a veil the blue shows
// through, and more along a slant, up to CIRRUS_SLANT times as much towards the horizon (at 0.3 a
// broken sheet whitened the whole sky, cumulus and all). Their ice
// scatters mostly forward, so they brighten towards the sun, but at every angle too, and light
// scatters many times among the crystals: CIRRUS_SCATTER of the sun's light goes into the
// forward lobe, the rest evenly, and CIRRUS_BOUNCES stands for the light scattered more than once.
// Without them a sheet away from the sun showed darker than the sky behind it. They fade into the
// sky's haze over CIRRUS_FADE_M towards the horizon, some hundreds of kilometres off. Estimates.
const CIRRUS_DEPTH: f32 = 0.12;
const CIRRUS_SLANT: f32 = 4.0;
const CIRRUS_SCATTER: f32 = 0.5;
const CIRRUS_BOUNCES: f32 = 1.5;
const CIRRUS_FADE_M: f32 = 100000.0;

/// The cirrus sheet along view `ray`, premultiplied and pre-exposed, as the march is: none where
/// the ray never meets it, nor where there is none.
fn cirrus(ray: vec3f) -> vec4f {
    let cover = clouds.cirrus_offset.w;
    if (cover <= 0.0) {
        return vec4f(0.0);
    }
    let height = clouds.cirrus_x.w;
    let mu = dot(ray, clouds.up.xyz);
    let d = mu * mu - 2.0 * (clouds.up.w - height) / EARTH_RADIUS;
    if (d < 0.0) {
        return vec4f(0.0);
    }
    // Where the ray meets it, from below or above, and the ray's up-component there.
    let root = sqrt(d);
    let crossings = EARTH_RADIUS * vec2f(-mu - root, -mu + root);
    let t = select(crossings.y, crossings.x, crossings.x > 0.0);
    if (t <= 0.0) {
        return vec4f(0.0);
    }
    let p = ray * t;
    let q = clouds.cirrus_offset.xyz + vec3f(dot(clouds.cirrus_x.xyz, p), dot(clouds.cirrus_y.xyz, p), dot(clouds.cirrus_z.xyz, p));
    // Bent by a coarser lookup, so the streaks hook and comb out as cirrus fibres do rather
    // than lie in straight banks.
    let bend = textureSampleLevel(noise, noise_sampler, q * 0.5 + vec3f(0.37, 0.11, 0.73), 0.0).rgb - 0.5;
    let warped = q + bend * 0.35;
    let coarse = textureSampleLevel(noise, noise_sampler, warped, 0.0);
    let fine = textureSampleLevel(noise, noise_sampler, warped * 2.0 + bend.zxy * 0.2, 0.0).r;
    let streaks = coarse.g * 0.65 + coarse.r * 0.2 + fine * 0.15;
    let density = smoothstep(1.0 - cover, 1.0 - cover + 0.3, streaks);
    if (density <= 0.0) {
        return vec4f(0.0);
    }
    // It fades with distance as the cumulus does (`fs_march`), so it never shows more plainly
    // through a distant cumulus than that cumulus does: faded, a cumulus lets what lies behind
    // show, and the streaks had shown through it as dark lines.
    let fade = exp(-t / min(CIRRUS_FADE_M, max(clouds.shape_offset.w * 2.2, 500.0)));
    let opacity = (1.0 - exp(-CIRRUS_DEPTH * density * min(1.0 / max(root, 1e-3), CIRRUS_SLANT))) * fade;
    let sun = normalize(view.sun_ecef.xyz);
    let scatter = mix(phase(dot(ray, sun), 0.0), phase(dot(ray, sun), 0.8), CIRRUS_SCATTER) * CIRRUS_BOUNCES;
    let light = sunlight(height, dot(sun, clouds.up.xyz)) * scatter + sky_irradiance.rgb / 3.14159265;
    return vec4f(light * opacity * view.eye.y, opacity);
}

/// Lays the marched clouds over the frame, except in front of nearer surfaces: the reduced march
/// goes on past a surface where any of its footprint is sky, and this keeps a cloud from bleeding
/// over an edge in front of it.
@fragment
fn fs_composite(in: Varyings) -> @location(0) vec4f {
    let coord = vec2i(in.position.xy);
    let depth = textureLoad(depth_tex, coord, 0);
    let near = view.inv_view_proj * vec4f(in.clip, 1.0, 1.0);
    let mu = dot(normalize(near.xyz / near.w), clouds.up.xyz);
    let starts = entry(mu);
    if (depth > 0.0) {
        let surface = view.inv_view_proj * vec4f(in.clip, depth, 1.0);
        if (starts < 0.0 || length(surface.xyz / surface.w) < starts) {
            return vec4f(0.0);
        }
    }
    let cloud = reduced_cloud(in.position.xy, in.clip, mu, starts);
    let ray = normalize(near.xyz / near.w);
    // Over the sky, the cumulus lies in front of the cirrus above it.
    var high = vec4f(0.0);
    if (depth <= 0.0) {
        high = cirrus(ray);
    }
    if (view.fog.x <= 0.0) {
        return cloud + (1.0 - cloud.a) * high;
    }
    // Cirrus lies above the haze, beyond it as the sky is: what of the haze lies along the whole
    // ray hides it, and the haze's own light takes the place of what it hides, as the low layer's
    // below. Its alpha stays, as it hides the sky behind it whatever the haze: the frame behind
    // already holds that sky through the haze and the haze's light, so the sum is the haze over
    // the cirrus over the sky (scaling the alpha too dimmed the haze's light behind the cirrus
    // and let the sky show through it; Antigravity's review).
    let beyond = fog_through(ray * 1.0e6);
    high = vec4f(high.rgb * beyond + high.a * (1.0 - beyond) * fog_light(ray) * view.eye.y, high.a);
    // The layer lies above any low-visibility haze. What of the haze lies between the eye and
    // where the ray meets the layer hides the cloud, and the haze's own light takes the place of
    // what it hides, as in front of the sky (lighting.wgsl): a deck seen through haze is the
    // haze's light, not the clear sky's behind the deck. Above the layer the haze lies beyond it.
    let through = fog_through(ray * select(1.0e6, starts, starts >= 0.0));
    let low = vec4f(cloud.rgb * through + cloud.a * (1.0 - through) * fog_light(ray) * view.eye.y, cloud.a);
    return low + (1.0 - low.a) * high;
}

/// The cloud shadow map: for each texel, on the layer's base under it, how much sunlight gets
/// through the layer above, marched towards the sun from the base to the top.
@fragment
fn fs_shadow(in: Varyings) -> @location(0) vec4f {
    let reach = cloud_shadow.layer.z;
    let uv = vec2f(in.clip.x * 0.5 + 0.5, 0.5 - in.clip.y * 0.5);
    let east = (uv.x - 0.5) * 2.0 * reach - cloud_shadow.east.w;
    let north = (0.5 - uv.y) * 2.0 * reach - cloud_shadow.north.w;
    var start = cloud_shadow.east.xyz * east + cloud_shadow.north.xyz * north;
    // Onto the base, along up: the plane leaves the curved shell over the map's reach.
    start += clouds.up.xyz * (clouds.layer.x - altitude_at(start));
    let sun = view.sun_ecef.xyz;
    let rise = max(dot(sun, clouds.up.xyz), 0.05);
    let step = (clouds.layer.y - clouds.layer.x) / rise / f32(SHADOW_STEPS);
    var optical = 0.0;
    for (var i = 0; i < SHADOW_STEPS; i++) {
        optical += density(start + sun * ((f32(i) + 0.5) * step), false) * step;
    }
    return vec4f(exp(-optical * EXTINCTION), 0.0, 0.0, 1.0);
}
