//! The layers to draw, against real reports, and the forecast's decoder, against ecCodes
//! (docs/design/m8-layered-weather.md). `scripts/clouds/reference.py` made what they're held to.
//! It counts allocations, so that a bad message can't ask for memory unseen.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

use vfs_core::types::Weather;
use vfs_world::clouds::gfs::{FIELDS, Forecast, blend, field, ranges};
use vfs_world::clouds::grib::{GribError, POINTS, decode};
use vfs_world::clouds::{Clouds, Layer, ModelLayer, Source, over_station};
use vfs_world::metar::parse_metar;

thread_local! {
    /// What this thread holds now, and the most it has held, bytes.
    static HELD: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

struct Counting;

fn count(bytes: isize) {
    let _ = HELD.try_with(|held| {
        let (now, most) = held.get();
        held.set((now + bytes, most.max(now + bytes)));
    });
}

// SAFETY: every call goes to the system's allocator as it came. Only the sizes are noted.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

const LOW_COVER: &[u8] = include_bytes!("fixtures/clouds/2026122500-3-LCDC_low_cloud_layer.grib2");
const MIDDLE_BASE: &[u8] =
    include_bytes!("fixtures/clouds/2026122500-3-PRES_middle_cloud_bottom_level.grib2");
const HEIGHT: &[u8] = include_bytes!("fixtures/clouds/2026122500-3-HGT_250_mb.grib2");

/// The sky `reference.py` puts the reports under.
const MODEL: Clouds = [
    Some(ModelLayer { cover: 0.5, base_m: 600.0, top_m: 1_000.0 }),
    Some(ModelLayer { cover: 0.4, base_m: 4_500.0, top_m: 5_600.0 }),
    Some(ModelLayer { cover: 0.7, base_m: 9_000.0, top_m: 11_000.0 }),
];

fn listed(text: &str) -> Vec<Layer> {
    let layers = text.split('|').filter(|layer| *layer != "-");
    let read = layers.map(|layer| {
        let [base, top, cover, from] = layer.split(',').collect::<Vec<_>>()[..] else { panic!("{layer}") };
        let number = |text: &str| text.parse::<f64>().unwrap();
        let from = if from == "r" { Source::Report } else { Source::Model };
        Layer { base_m: number(base), top_m: number(top), cover: number(cover), from, middle: false }
    });
    read.collect()
}

#[test]
fn gate_3_real_reports_give_the_layers_listed() {
    let mut reports = 0;
    for line in include_str!("fixtures/clouds/reports.tsv").lines() {
        let [raw, station, alone, cirrus, under, over] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        reports += 1;
        let station: f64 = station.parse().unwrap();
        let now = 1_798_164_000_000; // 25 December 2026, 02:00Z
        let report = parse_metar(raw, Weather::default(), now, station).unwrap();
        for (model, layers, cirrus) in [(None, alone, cirrus), (Some(&MODEL), under, over)] {
            let sky = over_station(&report, station, model);
            let found: Vec<Layer> = sky.layers.iter().chain(&sky.cirrus).copied().collect();
            let wanted: Vec<Layer> = listed(layers).into_iter().chain(listed(cirrus)).collect();
            assert_eq!(sky.layers.len(), listed(layers).len(), "{raw}");
            assert_eq!(found.len(), wanted.len(), "{raw}");
            for (found, wanted) in found.iter().zip(&wanted) {
                let close = |a: f64, b: f64, by: f64| (a - b).abs() <= by;
                assert!(
                    close(found.base_m, wanted.base_m, 0.002)
                        && close(found.top_m, wanted.top_m, 0.002)
                        && close(found.cover, wanted.cover, 1e-5)
                        && found.from == wanted.from,
                    "{raw}: {found:?}, not {wanted:?}"
                );
            }
            // Middle cloud is what's based 2,000 m over the station, and never the cirrus.
            let high = |l: &Layer| l.base_m - station >= 2_000.0;
            assert!(sky.layers.iter().all(|l| l.middle == high(l)), "{raw}: {found:?}");
            assert!(sky.cirrus.is_none_or(|l| !l.middle), "{raw}");
            // In order, apart, and none too thin.
            assert!(found.iter().all(|l| l.top_m - l.base_m >= 150.0 - 1e-9), "{raw}");
            assert!(found.windows(2).all(|w| w[0].top_m <= w[1].base_m), "{raw}: {found:?}");
        }
        // Together the report's own layers cover what it says.
        let sky = over_station(&report, station, None);
        let open: f64 = sky.layers.iter().chain(&sky.cirrus).map(|l| 1.0 - l.cover).product();
        let most = report.cloud_layers.iter().map(|l| l.coverage).fold(0.0, f64::max);
        assert!((1.0 - open - most).abs() <= 0.02, "{raw}: {open}, not {most}");
    }
    assert_eq!(reports, 42);
}

/// A field's packed whole numbers, by the reference value and the scales its message has, 2 to the
/// one and 10 to the other, summed up, and how many points have none.
fn digest(message: &[u8], reference: f64, two: f64, ten: f64) -> (usize, u64) {
    let field = decode(message).unwrap();
    assert_eq!(field.values.len(), POINTS);
    let holes = field.values.iter().filter(|v| v.is_nan()).count();
    let whole =
        field.values.iter().map(|v| if v.is_nan() { -1.0 } else { (f64::from(*v) * ten - reference) / two });
    let sum = whole.fold(0xcbf2_9ce4_8422_2325, |sum: u64, n| {
        assert!((n - n.round()).abs() < 0.05, "{n}");
        (sum ^ (n.round() as i64) as u64).wrapping_mul(0x0100_0000_01b3)
    });
    (holes, sum)
}

#[test]
fn gate_2_a_cover_a_base_with_a_bitmap_and_a_height_are_eccodes() {
    assert_eq!(digest(LOW_COVER, 0.0, 1.0, 10.0), (0, 0x2e59_5210_c8cf_8079));
    assert_eq!(digest(MIDDLE_BASE, 405_689.5, 8.0, 10.0), (30_354, 0x3aa8_36a3_ed4a_53a1));
    assert_eq!(digest(HEIGHT, 940_140.062_5, 4.0, 100.0), (0, 0x8d86_b86f_985d_ab10));
    let field = decode(MIDDLE_BASE).unwrap();
    // An average's hour is its end.
    assert_eq!((field.run, field.hours, field.surface.0), ([2026, 12, 25, 0], 3, 222));
    let field = decode(HEIGHT).unwrap();
    assert_eq!((field.parameter, field.surface), ([0, 3, 5], (100, 25_000.0)));
}

#[test]
fn gate_2_a_cut_a_longer_or_a_changed_message_is_never_more_than_refused() {
    let mut random = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = || {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        random as usize
    };
    let (mut refused, mut read) = (0, 0);
    // Each message's place among a forecast's, and what its values can be: a cover in percent, a
    // pressure in Pa that a cloud can be at, and the height of 250 mb.
    let kinds =
        [(LOW_COVER, 0, 0.0..=100.0), (MIDDLE_BASE, 4, 100.0..=110_000.0), (HEIGHT, 12, 8_000.0..=12_500.0)];
    for (message, which, can_be) in kinds {
        assert!(field(which, message).is_ok());
        let before = HELD.get().0;
        HELD.set((before, before));
        for cut in (0..220).chain((0..50).map(|_| next() % message.len())) {
            assert!(decode(&message[..cut]).is_err(), "cut at {cut}");
        }
        let longer = [message, b"7"].concat();
        assert!(decode(&longer).is_err());
        assert!(matches!(decode(&vec![0; 2 << 20]), Err(GribError::Form { what: "length", .. })));
        // A section, or a count, that claims four billion.
        for at in (0..300).step_by(3) {
            let mut changed = message.to_vec();
            changed[at..at + 4].fill(0xff);
            let _ = decode(&changed);
        }
        for k in 0..400 {
            let mut changed = message.to_vec();
            let at = if k % 3 == 0 { next() % message.len() } else { next() % 300 };
            changed[at] ^= (1 + next() % 255) as u8;
            match field(which, &changed) {
                Ok(field) => {
                    read += 1;
                    assert_eq!(field.values.len(), POINTS);
                    let missing = |v: &f32| which == 4 && v.is_nan();
                    assert!(field.values.iter().all(|v| can_be.contains(v) || missing(v)), "octet {at}");
                }
                Err(_) => refused += 1,
            }
        }
        let most = HELD.get().1 - before;
        assert!(most < 8 << 20, "{most} bytes held at once");
    }
    // Some changes only make another value, as the format can't tell.
    println!("{refused} refused, {read} read");
    assert!(refused > 300 && read > 50, "{refused} refused, {read} read");
}

#[test]
fn an_index_gives_each_field_s_place() {
    let index = include_str!("fixtures/clouds/index.txt");
    let found = ranges(index).unwrap();
    assert_eq!(found.iter().map(|r| r.end - r.start).sum::<u64>(), 1_020_483);
    assert_eq!(found[0].end - found[0].start, LOW_COVER.len() as u64);
    assert_eq!(found[4].end - found[4].start, MIDDLE_BASE.len() as u64);
    assert_eq!(found[12].end - found[12].start, HEIGHT.len() as u64);
    // Not there, there twice, cut after its line, and out of order.
    let low = index.lines().find(|l| l.contains(":LCDC:") && !l.contains("ave")).unwrap();
    assert!(ranges(&index.replace(low, "")).is_err());
    assert!(ranges(&index.replace(low, &format!("{low}\n{low}"))).is_err());
    assert!(ranges(&index[..index.find(low).unwrap() + low.len()]).is_err());
    let first = low.split(':').nth(1).unwrap();
    assert!(ranges(&index.replace(first, "99999999999")).is_err());
    assert!(ranges("").is_err());
}

#[test]
fn a_forecast_s_fields_have_to_be_the_ones_asked_for() {
    let mut messages = [LOW_COVER; FIELDS];
    assert!(Forecast::read(messages).is_err());
    messages[0] = HEIGHT;
    assert!(Forecast::read(messages).is_err());
}

#[test]
fn clouds_between_others_take_their_edges_from_those_that_are_there() {
    let none: Clouds = [None; 3];
    let half = blend([(&MODEL, 0.25), (&none, 0.75)]);
    assert_eq!(half[1], Some(ModelLayer { cover: 0.1, base_m: 4_500.0, top_m: 5_600.0 }));
    assert_eq!(blend([(&none, 0.5), (&none, 0.5)]), none);
    assert_eq!(blend([(&MODEL, 0.0), (&none, 1.0)]), none);
}

/// Where `reference.py fetch` and `places` put three runs' fields: `.cache/clouds` here.
fn fields() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache/clouds")
}

#[test]
#[ignore = "needs `scripts/clouds/reference.py fetch` and `places` in .cache/clouds"]
fn gate_2_all_thirteen_fields_of_three_runs_are_eccodes() {
    const NAMES: [&str; FIELDS] = [
        "LCDC low cloud layer",
        "MCDC middle cloud layer",
        "HCDC high cloud layer",
        "PRES low cloud bottom level",
        "PRES middle cloud bottom level",
        "PRES high cloud bottom level",
        "PRES low cloud top level",
        "PRES middle cloud top level",
        "PRES high cloud top level",
        "PRMSL mean sea level",
        "HGT 850 mb",
        "HGT 500 mb",
        "HGT 250 mb",
    ];
    for run in ["2026122418-9", "2026122406-9", "2026122500-3"] {
        let path = |name: &str, kind| fields().join(format!("{run}-{}.{kind}", name.replace(' ', "_")));
        let messages = NAMES.map(|name| std::fs::read(path(name, "grib2")).expect("fetched"));
        let index = std::fs::read_to_string(fields().join(format!("{run}.idx"))).unwrap();
        let sizes = ranges(&index).unwrap().map(|r| (r.end - r.start) as usize);
        assert_eq!(sizes, messages.each_ref().map(Vec::len));
        let mut worst = 0.0_f64;
        for (name, message) in NAMES.iter().zip(&messages) {
            let wanted = std::fs::read(path(name, "f8")).unwrap();
            let wanted = wanted.as_chunks::<8>().0.iter().map(|b| f64::from_le_bytes(*b));
            for (found, wanted) in decode(message).unwrap().values.iter().zip(wanted) {
                assert_eq!(found.is_nan(), wanted.is_nan(), "{run} {name}");
                if !found.is_nan() {
                    worst = worst.max((f64::from(*found) - wanted).abs());
                }
            }
        }
        // Half the finest packing's step, the heights'.
        assert!(worst < 0.02, "{run}: {worst}");

        let forecast = Forecast::read(messages.each_ref().map(Vec::as_slice)).unwrap();
        let places = std::fs::read_to_string(fields().join(format!("{run}.places"))).unwrap();
        let mut layers = 0;
        for line in places.lines() {
            let columns: Vec<Option<f64>> = line.split('\t').map(|n| n.parse().ok()).collect();
            let over = forecast.over(columns[0].unwrap(), columns[1].unwrap());
            for (found, wanted) in over.iter().zip(columns[2..].as_chunks::<3>().0) {
                let Some(found) = found else {
                    assert_eq!(*wanted, [None; 3], "{line}");
                    continue;
                };
                let off = |a: f64, b: Option<f64>| (a - b.expect(line)).abs();
                assert!(off(found.cover, wanted[0]) < 1e-5, "{line}: {found:?}");
                assert!(off(found.base_m, wanted[1]) < 0.05, "{line}: {found:?}");
                assert!(off(found.top_m, wanted[2]) < 0.05, "{line}: {found:?}");
                layers += 1;
            }
        }
        println!("{run}: worst {worst:.4}, {} places with {layers} layers", places.lines().count());
    }
}
