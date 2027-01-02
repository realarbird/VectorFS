//! `--cloud-layers`: a report's cloud as the layers it gives, up to three and a cirrus sheet, where
//! the app otherwise draws one (docs/design/m8-cloud-drawing.md). A capture flight's and the bench
//! suite's only, until it's been timed on a Mac and the user has seen it. Look only: the
//! simulation reads neither.

use vfs_core::geodesy::Geodetic;
use vfs_core::types::Weather;
use vfs_render::{CloudAbove, CloudLayer, Renderer};
use vfs_world::clouds::{Sky, over_station};
use vfs_world::metar::MetarObservation;

use crate::{cloud_layer, dev};

/// The layers over a station at `elevation` by its report alone: no forecast fills in what it
/// can't see yet.
pub fn sky(report: &MetarObservation, elevation: f64) -> Sky {
    over_station(report, elevation, None)
}

/// Draws the clouds from the next frame on: `sky`'s, or without one the weather's one layer.
/// Returns the lowest.
pub fn show(
    renderer: &mut Renderer,
    look: &Weather,
    elevation: f64,
    at: Geodetic,
    cirrus: dev::Cirrus,
    sky: Option<&Sky>,
) -> Option<CloudLayer> {
    let (lowest, above) = match sky {
        Some(sky) => stack(sky, look, elevation, at),
        None => (cloud_layer(look, elevation, at, cirrus), None),
    };
    renderer.set_clouds(lowest);
    let middle = sky.and_then(|sky| sky.layers.first()).is_some_and(|l| l.middle);
    renderer.set_clouds_above(above.as_deref(), middle);
    lowest
}

/// The renderer's layers for `sky`: the lowest, in `look`'s wind and visibility and with the
/// cirrus, and those above it.
fn stack(
    sky: &Sky,
    look: &Weather,
    elevation: f64,
    at: Geodetic,
) -> (Option<CloudLayer>, Option<Vec<CloudAbove>>) {
    let first = sky.layers.first();
    let cirrus = sky.cirrus.map_or(dev::Cirrus::default(), |sheet| dev::Cirrus {
        cover: sheet.cover as f32,
        base_agl: (sheet.base_m - elevation) as f32,
    });
    let look = Weather {
        cloud_coverage: first.map_or(0.0, |l| l.cover),
        cloud_base: first.map_or(look.cloud_base, |l| l.base_m - elevation),
        ..*look
    };
    let mut lowest = cloud_layer(&look, elevation, at, cirrus);
    if let (Some(drawn), Some(first)) = (&mut lowest, first) {
        drawn.top_m = first.top_m as f32;
    }
    let above = sky.layers.iter().skip(1).map(|l| CloudAbove {
        base_m: l.base_m as f32,
        top_m: l.top_m as f32,
        coverage: l.cover as f32,
        finer: l.middle,
    });
    (lowest, Some(above.collect()))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use vfs_core::math::KNOT;
    use vfs_core::systems::SystemsInitialCondition;
    use vfs_core::types::{Controls, EnvironmentSnapshot};
    use vfs_sim::terrain::AnalyticTerrain;
    use vfs_sim::trim::InitialCondition;

    use super::*;
    use crate::{Chase, flight};

    const ELEVATION: f64 = 1_966.0;

    fn read(clouds: &str) -> (Sky, Weather, dev::Cirrus) {
        let raw = format!("KJAC 151853Z 24012KT 10SM {clouds} 12/04 A3012");
        let report = vfs_world::metar::parse_metar(&raw, Weather::default(), 0, ELEVATION).expect("reads");
        (sky(&report, ELEVATION), dev::weather_from_metar(&report), dev::cirrus_from_metar(&report))
    }

    fn at() -> Geodetic {
        Geodetic { lat: 0.76, lon: -1.93, altitude: 2_300.0 }
    }

    #[test]
    fn a_report_s_layers_reach_the_renderer_lowest_first() {
        let (sky, look, _) = read("FEW020 SCT045 BKN080 OVC250");
        let (lowest, above) = stack(&sky, &look, ELEVATION, at());
        let (lowest, above) = (lowest.expect("a layer"), above.expect("layers"));
        let feet = |agl: f64| (ELEVATION + agl * 0.3048) as f32;
        assert!((lowest.base_m - feet(2_000.0)).abs() < 0.5, "{lowest:?}");
        assert_eq!(lowest.ground_m, ELEVATION as f32);
        assert!(lowest.wind_ecef.length() > 5.0 && lowest.cirrus > 0.0, "{lowest:?}");
        assert_eq!(above.len(), 2, "{above:?}");
        assert!(
            (above[0].base_m - feet(4_500.0)).abs() < 0.5 && (above[1].base_m - feet(8_000.0)).abs() < 0.5
        );
        // Each stops short of the next.
        assert!(lowest.top_m < above[0].base_m && above[0].top_m < above[1].base_m, "{lowest:?} {above:?}");
        // The third is middle cloud, based 2,438 m up: small cells and shallow. The others aren't.
        assert!((above[1].top_m - above[1].base_m - 500.0).abs() < 0.5, "{above:?}");
        assert_eq!([sky.layers[0].middle, above[0].finer, above[1].finer], [false, false, true]);
    }

    /// The drawing note's gate 8: the same flight, its frames drawn with a report's layers and
    /// without, records the same bytes.
    #[test]
    fn a_flight_records_the_same_bytes_with_the_layers_and_without() {
        let (sky, look, cirrus) = read("FEW020 SCT045 BKN080 OVC250");
        let fly = |sky: Option<&Sky>| {
            let mut capture = vfs_render::Capture::for_test(64, 36)?;
            let start = InitialCondition {
                lat: 0.76,
                lon: -1.93,
                altitude_msl: 2_600.0,
                airspeed: 95.0 * KNOT,
                ..InitialCondition::default()
            };
            let environment = EnvironmentSnapshot {
                terrain: Arc::new(AnalyticTerrain::new(start.lat, start.lon, ELEVATION)),
                weather: look,
                utc: flight::afternoon_utc(),
                turbulence_seed: 1,
            };
            let (mut engine, _) =
                flight::engine(environment, &start, SystemsInitialCondition::Running, flight::Model::Systems)
                    .expect("engine");
            let mut drawn = None;
            for tick in 0..240 {
                if tick == 120 {
                    let controls = Controls { throttle: 0.4, aileron: 0.1, ..engine.controls };
                    engine.set_controls(controls).expect("controls");
                }
                let snapshot = engine.step().expect("step");
                if tick % 60 == 0 {
                    let at = snapshot.sensors.location;
                    show(capture.renderer_mut(), &look, ELEVATION, at, cirrus, sky);
                    let inputs = Chase::default().inputs(&snapshot, 1.0 / 60.0);
                    drawn = Some(capture.frame(&inputs).expect("frame"));
                }
            }
            Some((engine.recording().expect("recording").to_bytes().expect("bytes"), drawn))
        };
        let (Some((with, layers)), Some((without, one))) = (fly(Some(&sky)), fly(None)) else { return };
        assert!(layers != one, "the layers aren't drawn");
        assert_eq!(with, without);
    }

    /// One layer is handed over as it is without the flag, so it's drawn as it is without it.
    #[test]
    fn one_layer_is_the_one_drawn_without_the_flag() {
        for clouds in ["OVC020", "SCT035", "BKN004", "FEW250", "CLR", "BKN040 OVC280"] {
            let (sky, look, cirrus) = read(clouds);
            let (lowest, above) = stack(&sky, &look, ELEVATION, at());
            assert_eq!(lowest, cloud_layer(&look, ELEVATION, at(), cirrus), "{clouds}");
            assert_eq!(above.as_deref(), Some(&[][..]), "{clouds}");
        }
    }
}
