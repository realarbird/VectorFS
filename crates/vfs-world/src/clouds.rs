//! What clouds stand over a place, as layers to draw: a station's report, and over what it can see
//! the GFS's (docs/design/m8-layered-weather.md). The simulation doesn't read them.

pub mod gfs;
pub mod grib;

use crate::metar::{CloudLayer, MetarObservation, observed};

/// The model's cloud of one class over a place, metres over the sea.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelLayer {
    /// How much of the sky it covers by itself, 0 to 1.
    pub cover: f64,
    pub base_m: f64,
    pub top_m: f64,
}

/// The model's low, middle and high cloud.
pub type Clouds = [Option<ModelLayer>; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Report,
    Model,
}

/// A layer to draw, metres over the sea.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub base_m: f64,
    pub top_m: f64,
    /// How much of the sky it covers by itself, 0 to 1.
    pub cover: f64,
    pub from: Source,
    /// Whether it's middle cloud, altocumulus and its like: small cells in a shallow layer.
    pub middle: bool,
}

/// The layers over a place, the lowest first, and the cirrus over them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sky {
    pub layers: Vec<Layer>,
    pub cirrus: Option<Layer>,
}

/// Where the model's low cloud ends and its middle, 642 and 350 mb in the standard atmosphere.
const CLASSES_M: [f64; 2] = [3_660.0, 8_117.0];
/// Layers this close are one, and none is thinner.
const LEAST_M: f64 = 150.0;
/// Clear air kept under the next layer.
const GAP_M: f64 = 100.0;
/// How deep a layer is where the model has none of its class.
const DEPTH_M: f64 = 1_500.0;
/// Cloud based this high over the station is middle cloud, as the cloud atlas has it, and this deep where
/// the model has none of its class.
const MIDDLE_M: f64 = 2_000.0;
const MIDDLE_DEPTH_M: f64 = 500.0;
/// Less cover than this is no layer.
const LEAST_COVER: f64 = 0.02;
/// Cloud based this high over the station is drawn as cirrus.
pub const CIRRUS_M: f64 = 6_000.0;
const MOST_LAYERS: usize = 3;
/// How far up an automated station sees, and one that says only that no cloud matters.
const AUTOMATED_M: f64 = 12_000.0 * 0.3048;
const SIGNIFICANT_M: f64 = 5_000.0 * 0.3048;
/// The highest base a report's three digits are taken for.
const HIGHEST_M: f64 = 20_000.0;

/// A report's layers, the lowest first, each with the cover it adds to those under it. Their tops
/// aren't known yet: they're at their bases.
fn reported(clouds: &[CloudLayer], station_m: f64) -> Vec<Layer> {
    let mut stated: Vec<(f64, f64)> =
        clouds.iter().map(|l| (l.base_agl.min(HIGHEST_M), l.coverage)).collect();
    stated.sort_by(|a, b| a.0.total_cmp(&b.0));
    // A report's cover is of all the cloud up to there.
    let mut strips: Vec<(f64, f64)> = Vec::new();
    for (base, cover) in stated {
        match strips.last_mut() {
            Some(last) if base - last.0 < LEAST_M => last.1 = last.1.max(cover),
            _ => strips.push((base, cover)),
        }
    }
    let mut under = 0.0_f64;
    let mut layers = Vec::new();
    for (base, stated) in strips {
        // Over a full layer the sum can't say, so it's as stated.
        let cover = if under < 1.0 { 1.0 - (1.0 - stated.max(under)) / (1.0 - under) } else { stated };
        under = under.max(stated);
        if cover >= LEAST_COVER {
            let base_m = station_m + base;
            layers.push(Layer { base_m, top_m: base_m, cover, from: Source::Report, middle: false });
        }
    }
    layers
}

/// How high over the sea a station's report tells of cloud. `CLR` is an automated station's word,
/// with `AUTO` or without; an observer's is `SKC`.
fn sees_to(report: &str, clouds: &[CloudLayer], station_m: f64) -> f64 {
    let says = |word: &str| report.split_whitespace().any(|w| w.trim_end_matches('=') == word);
    let highest = clouds.iter().map(|l| l.base_agl).fold(f64::NEG_INFINITY, f64::max);
    station_m
        + if says("AUTO") || says("CLR") {
            AUTOMATED_M.max(highest)
        } else if highest.is_finite() {
            highest
        } else if says("SKC") {
            f64::INFINITY
        } else {
            SIGNIFICANT_M
        }
}

/// The clouds over a station by its report, and by the model's over it where there is one: the
/// middle and high cloud above what the station can see, and how deep the report's layers are.
pub fn over_station(report: &MetarObservation, station_m: f64, model: Option<&Clouds>) -> Sky {
    let mut layers = reported(&report.cloud_layers, station_m);
    let model = model.copied().unwrap_or_default();
    let sees = sees_to(observed(&report.raw), &report.cloud_layers, station_m);
    for layer in model[1..].iter().flatten().filter(|l| l.cover >= LEAST_COVER && l.base_m >= sees) {
        if layers.last().is_none_or(|last| layer.base_m - last.base_m >= LEAST_M) {
            let ModelLayer { cover, base_m, top_m } = *layer;
            layers.push(Layer { base_m, top_m, cover, from: Source::Model, middle: false });
        }
    }

    let (mut layers, mut high): (Vec<Layer>, Vec<Layer>) =
        layers.into_iter().partition(|l| l.base_m - station_m < CIRRUS_M);
    // One sheet for all the high cloud: the report's, where it has any.
    if high.iter().any(|l| l.from == Source::Report) {
        high.retain(|l| l.from == Source::Report);
    }
    let cover = 1.0 - high.iter().map(|l| 1.0 - l.cover).product::<f64>();
    let most =
        high.into_iter().max_by(|a, b| a.cover.total_cmp(&b.cover).then(b.base_m.total_cmp(&a.base_m)));
    let cirrus = most.map(|layer| Layer { cover, ..layer });
    while layers.len() > MOST_LAYERS {
        let least = (0..layers.len())
            .min_by(|a, b| layers[*a].cover.total_cmp(&layers[*b].cover).then(b.cmp(a)))
            .expect("there are some");
        layers.remove(least);
    }
    layers.iter_mut().for_each(|l| l.middle = l.base_m - station_m >= MIDDLE_M);

    let depth = |layer: &Layer| {
        let class = CLASSES_M.iter().take_while(|over| layer.base_m >= **over).count();
        match (layer.from, model[class]) {
            (Source::Model, _) => layer.top_m - layer.base_m,
            (Source::Report, Some(known)) => known.top_m - known.base_m,
            (Source::Report, None) if layer.middle => MIDDLE_DEPTH_M,
            (Source::Report, None) => DEPTH_M,
        }
    };
    let all: Vec<Layer> = layers.into_iter().chain(cirrus).collect();
    let mut topped = all.iter().enumerate().map(|(k, layer)| {
        let room = all.get(k + 1).map_or(f64::INFINITY, |next| next.base_m - GAP_M);
        let top_m = (layer.base_m + depth(layer)).min(room).max(layer.base_m + LEAST_M);
        Layer { top_m, ..*layer }
    });
    let layers = topped.by_ref().take(all.len() - usize::from(cirrus.is_some())).collect();
    Sky { layers, cirrus: topped.next() }
}
