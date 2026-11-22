// Automatic exposure, like an eye adapting: a histogram of log luminance over the HDR frame, then a
// single workgroup that averages it and eases the exposure toward the result.

struct Settings {
    // x: lowest EV in the histogram, y: EV span, z: compensation in EV, w: adaptation fraction (0..1).
    range: vec4f,
    // x: fixed exposure when > 0 (disables adaptation), y: darkest adapted EV, z: brightest adapted EV,
    // w: the frame's pre-exposure (view.wgsl's eye.y), divided out of what it reads.
    limits: vec4f,
}

struct Exposure {
    // Multiplier applied before tone mapping.
    value: f32,
    // Adapted scene EV, eased over frames.
    ev: f32,
    initialised: f32,
    pad: f32,
}

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> histogram: array<atomic<u32>, 64>;
@group(0) @binding(2) var<storage, read_write> exposure: Exposure;
@group(0) @binding(3) var<uniform> settings: Settings;

const BINS: u32 = 64u;
/// Middle grey: the log-average scene luminance maps here before tone mapping.
const KEY: f32 = 0.18;

var<workgroup> local_bins: array<atomic<u32>, 64>;
var<workgroup> weighted: array<f32, 64>;
var<workgroup> counts: array<f32, 64>;

fn bin_of(luminance: f32) -> u32 {
    // Bin 0 holds black pixels, which say nothing about scene brightness.
    if (luminance < 1e-8) {
        return 0u;
    }
    let t = clamp((log2(luminance) - settings.range.x) / settings.range.y, 0.0, 1.0);
    return 1u + u32(t * f32(BINS - 2u));
}

@compute @workgroup_size(16, 16)
fn build(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) index: u32) {
    if (index < BINS) {
        atomicStore(&local_bins[index], 0u);
    }
    workgroupBarrier();
    let size = textureDimensions(hdr);
    // Every second pixel each way is plenty for an average and quarters the cost.
    let coord = id.xy * 2u;
    if (all(coord < size)) {
        let colour = textureLoad(hdr, coord, 0).rgb;
        let luminance = dot(colour, vec3f(0.2126, 0.7152, 0.0722)) / settings.limits.w;
        atomicAdd(&local_bins[bin_of(luminance)], 1u);
    }
    workgroupBarrier();
    if (index < BINS) {
        atomicAdd(&histogram[index], atomicLoad(&local_bins[index]));
    }
}

@compute @workgroup_size(64)
fn average(@builtin(local_invocation_index) index: u32) {
    let count = f32(atomicExchange(&histogram[index], 0u));
    let skip_black = select(1.0, 0.0, index == 0u);
    counts[index] = count * skip_black;
    weighted[index] = count * skip_black * (f32(index) - 0.5);
    workgroupBarrier();
    for (var stride = 32u; stride > 0u; stride >>= 1u) {
        if (index < stride) {
            counts[index] += counts[index + stride];
            weighted[index] += weighted[index + stride];
        }
        workgroupBarrier();
    }
    if (index != 0u) {
        return;
    }
    if (settings.limits.x > 0.0) {
        exposure.value = settings.limits.x;
        return;
    }
    var target_ev = exposure.ev;
    if (counts[0] > 0.0) {
        let mean_bin = weighted[0] / counts[0];
        target_ev = settings.range.x + mean_bin / f32(BINS - 2u) * settings.range.y;
    }
    target_ev = clamp(target_ev, settings.limits.y, settings.limits.z);
    var ev = target_ev;
    if (exposure.initialised > 0.5) {
        ev = mix(exposure.ev, target_ev, settings.range.w);
    }
    exposure.ev = ev;
    exposure.initialised = 1.0;
    exposure.value = KEY / exp2(ev) * exp2(settings.range.z);
}
