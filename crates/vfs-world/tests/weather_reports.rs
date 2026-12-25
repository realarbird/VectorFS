//! What a report says is there now: not the forecast or the remarks after it, and with its storm
//! clouds (docs/design/m8-weather-reports.md). What each report should give is by
//! `scripts/weather/reports.py`, written apart from the parser.
use vfs_core::types::Weather;
use vfs_world::metar::{MetarObservation, observed, parse_metar};

/// 25 December 2026, 12:00Z.
const NOW: i64 = 1_798_200_000_000;

/// The weather before the report, which a field the report leaves out keeps.
fn before() -> Weather {
    Weather {
        wind_direction: 7.0,
        wind_speed: 3.25,
        gust: 4.5,
        turbulence: 0.125,
        qnh: 1000.5,
        temperature_delta: -70.0,
        visibility: 12_345.0,
        ..Weather::default()
    }
}

/// What the parser reads, in the fixture's order. At sea level the standard temperature is 15°.
fn numbers(read: &MetarObservation) -> [f64; 9] {
    let w = &read.weather;
    [
        w.wind_direction,
        w.wind_speed,
        w.gust,
        w.turbulence,
        w.qnh,
        w.temperature_delta + 15.0,
        w.visibility,
        w.cloud_coverage,
        w.cloud_base,
    ]
}

fn layers(read: &MetarObservation) -> String {
    let named = read.cloud_layers.iter().map(|l| format!("{}{:03.0}", l.amount, l.base_agl / 30.48));
    named.collect::<Vec<_>>().join(" ")
}

/// The words of a report up to its forecast or remarks, as the rain and snow were read by.
fn up_to_the_rest(raw: &str) -> Vec<&str> {
    let within = |word: &&str| !matches!(*word, "RMK" | "TEMPO" | "BECMG" | "NOSIG");
    raw.split_whitespace().take_while(within).collect()
}

#[test]
fn a_field_the_report_leaves_out_isnt_taken_from_its_forecast_or_remarks() {
    let rest = "27030G45KT 1000 +TSRA BKN005CB OVC020 25/20 Q0990 A2950 CAVOK";
    for after in ["TEMPO", "BECMG", "NOSIG", "RMK"] {
        let read = parse_metar(&format!("KJAC 251200Z {after} {rest}"), before(), NOW, 0.0).unwrap();
        let clear = Weather { cloud_coverage: 0.0, cloud_base: 3000.0, ..before() };
        assert_eq!(read.weather, clear, "{after}");
        assert_eq!((read.cloud_layers.len(), read.dewpoint), (0, None), "{after}");
        // Nor does what follows add to what the report does say.
        let says = "KJAC 251200Z 08004KT 9999 SCT040 10/05 Q1020";
        let alone = parse_metar(says, before(), NOW, 0.0).unwrap();
        let read = parse_metar(&format!("{says} {after} {rest}"), before(), NOW, 0.0).unwrap();
        assert_eq!(MetarObservation { raw: alone.raw.clone(), ..read }, alone, "{after}");
    }
    // A forecast has no time of its own to stand for the report's.
    assert!(parse_metar("KJAC TEMPO 251200Z 27030KT", before(), NOW, 0.0).is_err());
}

#[test]
fn a_storm_cloud_is_a_layer_like_the_others() {
    let read = |clouds: &str| {
        let raw = format!("KJAC 251200Z 08004KT 9999 {clouds} 10/05 Q1020");
        let read = parse_metar(&raw, before(), NOW, 0.0).unwrap();
        MetarObservation { raw: String::new(), ..read }
    };
    assert_eq!(read("FEW020CB SCT025TCU BKN100"), read("FEW020 SCT025 BKN100"));
    assert_eq!(layers(&read("FEW020CB SCT025TCU BKN100")), "FEW020 SCT025 BKN100");
    assert_eq!(layers(&read("FEW020CBS")), "", "not a kind of cloud");
}

#[test]
fn gate_2_real_reports_read_as_what_they_report() {
    let mut reports = 0;
    for line in include_str!("fixtures/weather-reports.tsv").lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [raw, wanted @ .., clouds] = &fields[..] else { panic!("{line}") };
        let read = parse_metar(raw, before(), NOW, 0.0).unwrap();
        assert_eq!(wanted.len(), 9, "{line}");
        for (field, (found, wanted)) in numbers(&read).iter().zip(wanted).enumerate() {
            let wanted: f64 = wanted.parse().unwrap();
            assert!((found - wanted).abs() < 1e-5, "{raw}: field {field} is {found}, not {wanted}");
        }
        assert_eq!(layers(&read), *clouds, "{raw}");
        assert_eq!(observed(raw).split_whitespace().collect::<Vec<_>>(), up_to_the_rest(raw));
        reports += 1;
    }
    assert_eq!(reports, 29);
}

/// Writes out how every report of `.cache/reports/hour1.txt` and `hour2.txt` is read, for
/// `scripts/weather/reports.py` to compare: `VECTORFS_READING` names the folder under it.
#[test]
#[ignore = "needs an hour of the world's reports; by hand"]
fn every_report_of_an_hour_is_written_out() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cache/reports");
    let into = root.join(std::env::var("VECTORFS_READING").unwrap());
    std::fs::create_dir_all(&into).unwrap();
    for hour in ["hour1", "hour2"] {
        let mut out = String::new();
        for raw in std::fs::read_to_string(root.join(hour).with_extension("txt")).unwrap().lines() {
            assert_eq!(observed(raw).split_whitespace().collect::<Vec<_>>(), up_to_the_rest(raw));
            let read = parse_metar(raw, before(), NOW, 0.0).map_or("refused".to_owned(), |read| {
                let numbers = numbers(&read).map(|n| format!("{n:.6}"));
                format!("{}\t{}", numbers.join("\t"), layers(&read))
            });
            out += &format!("{raw}\t{read}\n");
        }
        std::fs::write(into.join(hour).with_extension("tsv"), out).unwrap();
    }
}
