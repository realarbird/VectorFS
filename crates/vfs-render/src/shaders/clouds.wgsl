// One cumulus layer, ray marched at reduced resolution and composited over the resolved frame.
// Prepended with atmosphere.wgsl and view.wgsl. A port of the web build's cloud pass: a shell
// between the layer's base and top on a sphere the Earth's size, density from tiling Worley and
// value noise, a short march towards the sun for self-shadowing, and a two-lobe phase function.
// The start of each march is dithered per pixel and per frame; the temporal pass averages it out.
//
// Several layers (fs_march_above and the rest named so) share one march's steps between them, each
// writing a target of its own, which the composite lays over the frame nearest first: a mountain
// can stand between two (docs/design/m8-cloud-drawing.md). One layer keeps its own entry points.

/// What one layer above the lowest adds to an eye-relative point in the noise's lookups.
struct Offsets {
    // w: how many of the shape noise's tiles lie in SHAPE_SCALE, 1 or a middle layer's.
    shape: vec4f,
    detail: vec4f,
    coverage: vec4f,
}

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
    // x: full-size pixels across one march pixel; for the entry points of several layers, y: how
    // many times a 1 500 m layer's density the lowest has, z: the shortest step, metres, w: how many
    // of the shape noise's tiles lie in SHAPE_SCALE for the lowest.
    march: vec4f,
    // xyz: where the eye's point falls in the cirrus noise; w: the cirrus cover, 0 to 1.
    cirrus_offset: vec4f,
    // Rows of the matrix taking an eye-relative point into the cirrus noise; the first's w: the
    // sheet's height above the ellipsoid, metres.
    cirrus_x: vec4f,
    cirrus_y: vec4f,
    cirrus_z: vec4f,
    // The layers above the lowest: with several alone.
    above: array<Offsets, 2>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> clouds: Clouds;
@group(0) @binding(2) var noise: texture_3d<f32>;
@group(0) @binding(3) var noise_sampler: sampler;
@group(0) @binding(4) var depth_tex: texture_depth_2d;
@group(0) @binding(5) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(6) var lut_sampler: sampler;
@group(0) @binding(7) var<storage, read> sky_irradiance: vec4f;
@group(0) @binding(8) var march_tex_0: texture_2d<f32>;
@group(0) @binding(9) var march_sampler: sampler;
@group(0) @binding(10) var<uniform> cloud_shadow: CloudShadow;
// What the haze's light (haze_light.wgsl) needs of the shadow map: the composite's, and the march's
// of several layers, where one shades another.
@group(0) @binding(11) var cloud_shadow_map: texture_2d<f32>;
@group(0) @binding(12) var cloud_shadow_sampler: sampler;
// The light the lamps below send up onto the base (haze_light.wgsl's cloud_glow): the march's and
// the composite's.
@group(0) @binding(13) var cloud_glow_map: texture_2d<f32>;
// The marches of the layers above the lowest: the composite's of several layers.
@group(0) @binding(14) var march_tex_1: texture_2d<f32>;
@group(0) @binding(15) var march_tex_2: texture_2d<f32>;

const EARTH_RADIUS: f32 = 6371000.0;
const SHAPE_SCALE: f32 = 5200.0;
const DETAIL_SCALE: f32 = 610.0;
const COVERAGE_SCALE: f32 = 46000.0;
const LONGEST_MARCH: f32 = 42000.0;
// How far the coverage noise moves a middle layer's lookup in the shape noise where it's 1, in tiles
// along each axis. Without it finer cells come back every 2 km, and from above that's wallpaper.
const FINER_MOVED: vec3f = vec3f(3.0, 2.1, -2.4);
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

/// A layer to march.
struct Layer {
    // Which it is, the lowest 0.
    index: i32,
    // Metres above the ellipsoid.
    base: f32,
    top: f32,
    cover: f32,
    // Times a 1 500 m layer's density: a thinner one at the same density would be see-through.
    dense: f32,
    // How many of the shape noise's tiles lie in SHAPE_SCALE: 1, or more in a middle layer, whose cells
    // are that much smaller.
    finer: f32,
    // What its lookups in the shape, detail and coverage noise add to the eye-relative point. Each
    // layer's are its own, or two layers' gaps would line up.
    shape: vec3f,
    detail: vec3f,
    coverage: vec3f,
}

/// The one layer, or the lowest of several.
fn lowest(dense: f32, finer: f32) -> Layer {
    let c = clouds.layer;
    return Layer(0, c.x, c.y, c.w, dense, finer, clouds.shape_offset.xyz, clouds.detail_offset.xyz, clouds.cover_offset.xyz);
}

/// Layer `i` of several.
fn layer_at(i: i32) -> Layer {
    if (i == 0) {
        return lowest(clouds.march.y, clouds.march.w);
    }
    let c = cloud_layer(i);
    let offsets = clouds.above[i - 1];
    return Layer(i, c.x, c.y, c.w, c.z, offsets.shape.w, offsets.shape.xyz, offsets.detail.xyz, offsets.coverage.xyz);
}

fn density(layer: Layer, p: vec3f, detailed: bool) -> f32 {
    let base = layer.base;
    let top = layer.top;
    let fraction = clamp((altitude_at(p) - base) / (top - base), 0.0, 1.0);
    let profile = smoothstep(0.0, 0.1, fraction) * (1.0 - smoothstep(0.45, 1.0, fraction));
    let cover = textureSampleLevel(noise, noise_sampler, (p + layer.coverage) / COVERAGE_SCALE, 0.0).r;
    let amount = clamp(layer.cover * 1.3 + (cover - 0.5) * 0.8, 0.0, 1.0);
    var at = (p + layer.shape) / SHAPE_SCALE;
    if (layer.finer > 1.0) {
        at = at * layer.finer + cover * FINER_MOVED;
    }
    let shape = textureSampleLevel(noise, noise_sampler, at, 0.0).rg;
    let body = clamp(remap(shape.r * 0.72 + shape.g * 0.28, 1.0 - amount, 1.0, 0.0, 1.0), 0.0, 1.0) * profile;
    if (body <= 0.0 || !detailed) {
        return body;
    }
    let fine = textureSampleLevel(noise, noise_sampler, (p + layer.detail) / DETAIL_SCALE, 0.0).rg;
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
fn light_march(layer: Layer, start: vec3f, sun: vec3f) -> f32 {
    var p = start;
    var optical = 0.0;
    var stride = 70.0;
    for (var i = 0; i < 5; i++) {
        p += sun * stride;
        optical += density(layer, p, false) * stride;
        stride *= 1.5;
    }
    let rise = dot(sun, clouds.up.xyz);
    let rest = min((layer.top - altitude_at(p)) / max(rise, 0.05), LONGEST_MARCH);
    if (rest > 0.0) {
        optical += density(layer, p + sun * (0.5 * rest), false) * rest;
    }
    return exp(-optical * EXTINCTION * layer.dense);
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
fn entry(layer: Layer, mu: f32) -> f32 {
    let height = clouds.up.w;
    if (height < layer.base) {
        return shell(layer.base, mu).y;
    }
    if (height > layer.top) {
        return shell(layer.top, mu).x;
    }
    return 0.0;
}

/// Where the view ray first enters and leaves the layer, metres; the second no farther than the
/// first when it misses it.
fn crossing(layer: Layer, mu: f32) -> vec2f {
    let lower = shell(layer.base, mu);
    let upper = shell(layer.top, mu);
    let height = clouds.up.w;
    if (height < layer.base) {
        return select(vec2f(0.0), vec2f(lower.y, upper.y), lower.y >= 0.0);
    }
    let out = select(upper.y, lower.x, lower.x > 0.0);
    if (height > layer.top) {
        return select(vec2f(0.0), vec2f(upper.x, out), upper.x >= 0.0);
    }
    return vec2f(0.0, out);
}

// How much of the sky's light a cloud in the Earth's shadow gives back (fs_march). An estimate.
const SKY_ALONE: f32 = 0.6;

/// How far the march may go for this pixel. Stop at the farthest surface in its footprint of the
/// full-size depth, or go on past it where any of the footprint is sky. The composite takes the
/// cloud off each full-size pixel whose surface is nearer than the layer. Stopping at the nearest
/// surface instead left the footprint's sky pixels without their cloud: a band of clear sky along
/// the horizon and around every silhouette, bright towards a low sun.
fn march_limit(in: Varyings, mu: f32) -> f32 {
    let full = vec2i(textureDimensions(depth_tex));
    let footprint = i32(clouds.march.x);
    let corner = vec2i(floor(in.position.xy)) * footprint;
    var farthest = 1.0;
    for (var y = 0; y < footprint; y++) {
        for (var x = 0; x < footprint; x++) {
            farthest = min(farthest, textureLoad(depth_tex, clamp(corner + vec2i(x, y), vec2i(0), full - 1), 0));
        }
    }
    if (farthest <= 0.0) {
        return 1.0e30;
    }
    let surface = view.inv_view_proj * vec4f(in.clip, farthest, 1.0);
    // Rays stop at the ground under the eye too, where no terrain is drawn. Not where the
    // footprint holds sky: along the horizon its centre ray dips under the ground while the
    // sky pixels above it look on into the deck.
    let terrain = shell(clouds.layer.z, mu);
    let far = length(surface.xyz / surface.w);
    return select(far, min(far, terrain.x), terrain.x > 0.0);
}

/// Where in its step each pixel's march starts, this frame.
fn march_dither(pixel: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715))) + clouds.detail_offset.w * 0.61803399);
}

/// Marches `layer` along `ray` from `start` to `finish` in `steps`, premultiplied and pre-exposed.
/// Not always a whole number of them, so the samples slide along the ray as it changes, not jump.
/// `sky_onto_top` is the sky's light coming down onto its top and `sun_onto_top` the share of the
/// sun's that does on average, less than all under other layers.
fn march(layer: Layer, ray: vec3f, start: f32, finish: f32, steps: f32, dither: f32, sky_onto_top: vec3f, sun_onto_top: f32) -> vec4f {
    let up = clouds.up.xyz;
    let base = layer.base;
    let top = layer.top;
    let stride = (finish - start) / steps;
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
    let sky_radiance = sky_onto_top / 3.14159265;
    let sun_at_top = sunlight(top, dot(sun, up)) * sun_onto_top;
    let scattered = clamp(dot(sun_at_top, luma) / max(dot(sky_onto_top, luma), 1e-12), 0.0, 1.0);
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
    let moon_on_top = moonlight(BOTTOM + top / 1000.0) * max(view.moon.z, 0.0) * sun_onto_top;
    let let_out = (sunlight(top, rise) * rise * sun_onto_top + sky_onto_top + moon_on_top) * CLOUD_DIFFUSE / 3.14159265;
    let low = mix(sky * 0.45, let_out, layer.cover);
    var light = vec3f(0.0);
    for (var i = 0; i < i32(ceil(steps)); i++) {
        // The last of a broken number of steps can fall past the end.
        if (transmittance <= 0.015 || (t > finish && f32(i) + 1.0 > steps)) {
            break;
        }
        let p = ray * t;
        t += stride;
        var d = density(layer, p, false);
        if (d <= 0.0) {
            continue;
        }
        d = density(layer, p, true);
        if (d <= 0.0) {
            continue;
        }
        let altitude = altitude_at(p);
        var direct = light_march(layer, p, sun);
        if (layered()) {
            direct *= cloud_light_above(p, layer.index);
        }
        let powder = 1.0 - exp(-d * 9.0);
        let absorbed = exp(-d * stride * 0.014 * layer.dense);
        let fraction = clamp((altitude - base) / (top - base), 0.0, 1.0);
        // At night over a town the lamps' light from below: at the base what the layer gives back
        // of it, 1 - CLOUD_DIFFUSE, and higher up what it lets through.
        let glow = select(vec3f(0.0), cloud_glow(p), layer.index == 0) / 3.14159265 * mix(1.0 - CLOUD_DIFFUSE, CLOUD_DIFFUSE, fraction);
        let energy = sunlight(altitude, dot(sun, up)) * direct * scatter * 7.5 * mix(0.55, 1.0, powder)
            + mix(low, sky, fraction) + glow;
        light += transmittance * (1.0 - absorbed) * energy;
        transmittance *= absorbed;
    }
    // Distant cloud dissolves into the sky behind it, standing in for the air between: broken
    // cloud fades towards the horizon. Under a covering layer every ray from beneath meets the
    // deck, and its far base and the air under it take the same light the deck sheds, so the
    // deck runs on to the horizon; faded, it opened a band of clear sky there.
    let cover = layer.cover;
    let fade = mix(exp(-start / max(clouds.shape_offset.w * 2.2, 500.0)), 1.0, cover * cover);
    // The march stops once 1.5% of the light behind still gets through. That 1.5% of the sun's
    // disc would outshine the cloud, so cloud that dense is opaque.
    let opacity = select(1.0 - transmittance, 1.0, transmittance <= 0.015);
    // Pre-exposed, as the frame it lies over (view.wgsl's eye.y).
    return vec4f(light * view.eye.y, opacity) * fade;
}

@fragment
fn fs_march(in: Varyings) -> @location(0) vec4f {
    // Cirrus alone: no cumulus to march.
    if (clouds.layer.w <= 0.0) {
        return vec4f(0.0);
    }
    let near = view.inv_view_proj * vec4f(in.clip, 1.0, 1.0);
    let ray = normalize(near.xyz / near.w);
    let mu = dot(ray, clouds.up.xyz);
    let layer = lowest(1.0, 1.0);
    let along = crossing(layer, mu);
    let finish = min(min(along.y, march_limit(in, mu)), along.x + LONGEST_MARCH);
    if (finish <= along.x) {
        return vec4f(0.0);
    }
    let steps = max(clouds.cover_offset.w, 1.0);
    return march(layer, ray, along.x, finish, steps, march_dither(in.position.xy), sky_irradiance.rgb, 1.0);
}

struct Marched {
    @location(0) lowest: vec4f,
    @location(1) second: vec4f,
    @location(2) third: vec4f,
}

// Steps a ray has for each layer it meets past the first, on top of one layer's: all of them once it
// has this far to go in it, metres, and fewer before, or they'd all change at once as the eye
// passed a layer's edge.
const MORE_STEPS: f32 = 16.0;
const MORE_OVER: f32 = 1000.0;
// The fewest a layer it meets gets, where the shortest step doesn't ask for fewer.
const FEWEST_STEPS: f32 = 16.0;
// The most a ray takes in all its layers together, times what they share: 80 steps for two layers and
// 100 for three, with today's 48 for one. Rounding adds at most one a layer.
const MOST_STEPS: f32 = 1.25;

/// Up to three layers in one march, from the nearest on. They share its steps by the length of ray
/// in each, but what's beyond a layer counts only as far as its cover leaves it in view on average:
/// by length alone a far layer, mostly hidden, took half the steps of the one in front of it. Of its
/// share a farther one takes less as the nearer hide it along this ray, and none once they hide it
/// all; so more than the ray's steps are taken only where the nearer is mostly gap, and cheap, and
/// never more than MOST_STEPS lets it. A middle layer's step is as much shorter as its cells are, where
/// the shortest step lets it be: near the horizon, where half as many a cell showed as grain.
@fragment
fn fs_march_above(in: Varyings) -> Marched {
    let near = view.inv_view_proj * vec4f(in.clip, 1.0, 1.0);
    let ray = normalize(near.xyz / near.w);
    let mu = dot(ray, clouds.up.xyz);
    let limit = march_limit(in, mu);
    let one = max(clouds.cover_offset.w, 1.0);
    var starts = array<f32, 3>(0.0, 0.0, 0.0);
    var lengths = array<f32, 3>(0.0, 0.0, 0.0);
    var total = 0.0;
    var met = 0.0;
    var most = 0.0;
    for (var i = 0; i < CLOUD_LAYERS; i++) {
        let layer = layer_at(i);
        // Right at the base and looking down there's none of it ahead, but the ray's lengths, to a
        // centimetre or so, can't tell, and it would take the others' steps for that one frame.
        if (layer.cover <= 0.0 || (mu < 0.0 && abs(clouds.up.w - layer.base) < 0.01)) {
            continue;
        }
        let along = crossing(layer, mu);
        starts[i] = along.x;
        lengths[i] = max(min(min(along.y, limit), along.x + LONGEST_MARCH) - along.x, 0.0);
        total += lengths[i];
        let full = min(lengths[i] / MORE_OVER, 1.0);
        met += full;
        most = max(most, full);
    }
    let budget = one + MORE_STEPS * (met - most);
    var left = MOST_STEPS * budget;
    // Metres of ray in the layers up to this one, and in those beyond it.
    var before = 0.0;
    var beyond = total;
    var out = array<vec4f, 3>(vec4f(0.0), vec4f(0.0), vec4f(0.0));
    var shows = 1.0;
    for (var n = 0; n < CLOUD_LAYERS; n++) {
        var i = -1;
        for (var j = 0; j < CLOUD_LAYERS; j++) {
            if (lengths[j] > 0.0 && (i < 0 || starts[j] < starts[i])) {
                i = j;
            }
        }
        if (i < 0 || shows <= 0.015) {
            break;
        }
        let layer = layer_at(i);
        before += lengths[i];
        beyond = max(beyond - lengths[i], 0.0);
        let part = budget * lengths[i] / (before + beyond * (1.0 - min(layer.cover, 1.0)));
        let share = clamp(part, min(FEWEST_STEPS, one), one);
        let useful = lengths[i] / max(clouds.march.z, 1e-3);
        let steps = max(min(min(share * layer.finer, useful) * max(shows, 1.0 / 3.0), left * layer.finer), 1.0);
        left -= steps / layer.finer;
        let sky = sky_onto(i, sky_irradiance.rgb);
        let sun = sun_onto(i, dot(normalize(view.sun_ecef.xyz), clouds.up.xyz));
        out[i] = march(layer, ray, starts[i], starts[i] + lengths[i], steps, march_dither(in.position.xy), sky, sun);
        shows *= 1.0 - out[i].a;
        lengths[i] = 0.0;
    }
    return Marched(out[0], out[1], out[2]);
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
fn reduced_cloud(march_tex: texture_2d<f32>, position: vec2f, clip: vec2f, mu: f32, starts: f32) -> vec4f {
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
    let starts = entry(lowest(1.0, 1.0), mu);
    if (depth > 0.0) {
        let surface = view.inv_view_proj * vec4f(in.clip, depth, 1.0);
        if (starts < 0.0 || length(surface.xyz / surface.w) < starts) {
            return vec4f(0.0);
        }
    }
    let cloud = reduced_cloud(march_tex_0, in.position.xy, in.clip, mu, starts);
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

/// Lays several layers' marches over the frame, nearest first, each as `fs_composite` lays the one:
/// cut by the surface in front of it, and behind the haze before it.
@fragment
fn fs_composite_above(in: Varyings) -> @location(0) vec4f {
    let coord = vec2i(in.position.xy);
    let depth = textureLoad(depth_tex, coord, 0);
    let near = view.inv_view_proj * vec4f(in.clip, 1.0, 1.0);
    let ray = normalize(near.xyz / near.w);
    let mu = dot(ray, clouds.up.xyz);
    var surface = 1.0e30;
    if (depth > 0.0) {
        let at = view.inv_view_proj * vec4f(in.clip, depth, 1.0);
        surface = length(at.xyz / at.w);
    }
    let hazy = view.fog.x > 0.0;
    var haze = vec3f(0.0);
    if (hazy) {
        haze = fog_light(ray) * view.eye.y;
    }
    var starts = array<f32, 3>(-1.0, -1.0, -1.0);
    var order = array<f32, 3>(2.0e30, 2.0e30, 2.0e30);
    for (var i = 0; i < CLOUD_LAYERS; i++) {
        let layer = layer_at(i);
        if (layer.cover > 0.0) {
            starts[i] = entry(layer, mu);
            // A ray that misses it is beyond it: over the sky its neighbours' cloud still filters in.
            order[i] = select(1.0e30, starts[i], starts[i] >= 0.0);
        }
    }
    var sum = vec4f(0.0);
    for (var n = 0; n < CLOUD_LAYERS; n++) {
        var i = 0;
        for (var j = 1; j < CLOUD_LAYERS; j++) {
            if (order[j] < order[i]) {
                i = j;
            }
        }
        let far = order[i];
        order[i] = 3.0e30;
        if (far > 1.0e30 || (depth > 0.0 && surface < far)) {
            break;
        }
        var cloud: vec4f;
        switch (i) {
            case 0: {
                cloud = reduced_cloud(march_tex_0, in.position.xy, in.clip, mu, starts[i]);
            }
            case 1: {
                cloud = reduced_cloud(march_tex_1, in.position.xy, in.clip, mu, starts[i]);
            }
            default: {
                cloud = reduced_cloud(march_tex_2, in.position.xy, in.clip, mu, starts[i]);
            }
        }
        if (hazy) {
            let through = fog_through(ray * min(far, 1.0e6));
            cloud = vec4f(cloud.rgb * through + cloud.a * (1.0 - through) * haze, cloud.a);
        }
        sum += (1.0 - sum.a) * cloud;
    }
    if (depth <= 0.0) {
        var high = cirrus(ray);
        if (hazy) {
            let beyond = fog_through(ray * 1.0e6);
            high = vec4f(high.rgb * beyond + high.a * (1.0 - beyond) * haze, high.a);
        }
        sum += (1.0 - sum.a) * high;
    }
    return sum;
}

/// How much sunlight gets through `layer` to the shadow map's texel at `clip`, marched towards the
/// sun from the layer's base to its top.
fn shadow_through(layer: Layer, clip: vec2f) -> f32 {
    let reach = cloud_shadow.layer.z;
    let uv = vec2f(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5);
    let east = (uv.x - 0.5) * 2.0 * reach - cloud_shadow.east.w;
    let north = (0.5 - uv.y) * 2.0 * reach - cloud_shadow.north.w;
    var start = cloud_shadow.east.xyz * east + cloud_shadow.north.xyz * north;
    // Onto the base, along up: the plane leaves the curved shell over the map's reach.
    start += clouds.up.xyz * (layer.base - altitude_at(start));
    let sun = view.sun_ecef.xyz;
    let rise = max(dot(sun, clouds.up.xyz), 0.05);
    let step = (layer.top - layer.base) / rise / f32(SHADOW_STEPS);
    var optical = 0.0;
    for (var i = 0; i < SHADOW_STEPS; i++) {
        optical += density(layer, start + sun * ((f32(i) + 0.5) * step), false) * step;
    }
    return exp(-optical * EXTINCTION * layer.dense);
}

/// The cloud shadow map: for each texel, on the layer's base under it, how much sunlight gets
/// through the layer above.
@fragment
fn fs_shadow(in: Varyings) -> @location(0) vec4f {
    return vec4f(shadow_through(lowest(1.0, 1.0), in.clip), 0.0, 0.0, 1.0);
}

/// The same for several layers, a channel each, on each one's own base.
@fragment
fn fs_shadow_above(in: Varyings) -> @location(0) vec4f {
    var through = vec4f(1.0);
    for (var i = 0; i < CLOUD_LAYERS; i++) {
        let layer = layer_at(i);
        if (layer.cover > 0.0) {
            through[i] = shadow_through(layer, in.clip);
        }
    }
    return through;
}
