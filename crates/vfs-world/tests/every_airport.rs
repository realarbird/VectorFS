//! Gates 3, 5 and 6 of docs/design/m8-every-airport.md over the whole airport database.

use std::collections::HashSet;
use std::f64::consts::PI;
use std::sync::Arc;
use std::time::Instant;

use vfs_core::math::DEG;
use vfs_core::types::TerrainSampler;
use vfs_world::airports::{airports, find_airport};
use vfs_world::catalogue::{Catalogue, Entry, catalogue};
use vfs_world::dress::{Paint, Surface};
use vfs_world::geoid::Geoid;
use vfs_world::pavement::area;
use vfs_world::surface::SurfaceSnapshot;

/// Gate 5's fixed queries and the airport each must find first, written before the search.
const QUERIES: [(&str, &str); 40] = [
    ("KJFK", "KJFK"),
    ("kjac", "KJAC"),
    ("JFK", "KJFK"),
    ("LHR", "EGLL"),
    (" hnd ", "RJTT"),
    ("00AN", "00AN"),
    ("1G4", "K1G4"),
    ("lxv", "KLXV"),
    ("FAE", "EKVG"),
    ("CFO", "KFTG"),
    ("Heathrow", "EGLL"),
    ("vagar", "EKVG"),
    ("Keflavík", "BIKF"),
    ("malmo", "ESMS"),
    ("TROMSØ", "ENTC"),
    ("sao paulo", "SBGR"),
    ("dubai", "OMDB"),
    ("o'hare", "KORD"),
    ("ohare", "KORD"),
    ("St. Louis", "KSTL"),
    ("grand canyon", "KGCN"),
    ("lukla", "VNLK"),
    ("paro", "VQPR"),
    ("Aspen", "KASE"),
    ("narita", "RJAA"),
    ("seattle-tacoma", "KSEA"),
    ("Longyearbyen", "ENSB"),
    ("iceland", "BIKF"),
    ("masada", "LLMZ"),
    ("el alto", "SLLP"),
    ("white waltham", "EGLM"),
    ("Queenstown South Africa", "FAQT"),
    ("queenstown", "NZQN"),
    ("yangon", "VYYY"),
    ("valencia", "LEVC"),
    ("labasa fiji", "NFNL"),
    ("leadville", "KLXV"),
    ("lodz", "EPLL"),
    ("43.6, -110.7", "KJAC"),
    ("51.47N 0.46W", "EGLL"),
];

/// Metres between two points (radians) on the sphere, by the haversine: nothing shared with the
/// catalogue's own way.
fn haversine((lat0, lon0): (f64, f64), (lat1, lon1): (f64, f64)) -> f64 {
    let h =
        ((lat1 - lat0) / 2.0).sin().powi(2) + lat0.cos() * lat1.cos() * ((lon1 - lon0) / 2.0).sin().powi(2);
    2.0 * 6_371_008.8 * h.sqrt().min(1.0).asin()
}

fn first(query: &str) -> Option<Entry<'static>> {
    catalogue().search(query, 1).first().copied()
}

#[test]
fn gate_5_every_code_finds_its_airport() {
    let all = catalogue();
    // Some 27,000 searches, over four threads.
    let check = |part: usize| {
        let mut shared = Vec::new();
        for entry in all.entries().skip(part).step_by(4) {
            let row = entry.row();
            assert_eq!(first(&row.ident).unwrap().index, entry.index, "{entry:?}");
            for code in [&row.icao, &row.iata] {
                if code.is_empty() || *code == row.ident || first(code).unwrap().index == entry.index {
                    continue;
                }
                assert_eq!(all.search(code, 2)[1].index, entry.index, "{code}: {entry:?}");
                shared.push(code.as_str());
            }
            let code = entry.code();
            assert_eq!(all.by_exact_code(code).unwrap().index, entry.index, "{code}: {entry:?}");
        }
        shared
    };
    let mut shared: Vec<&str> = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..4).map(|part| scope.spawn(move || check(part))).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
    });
    shared.sort_unstable();
    assert_eq!(shared, ["CJJ", "OIBH", "SVSN"]);
}

/// macOS writes an accent apart from its letter in a file's name, and so in text copied from one.
#[test]
fn accents_written_apart_find_the_same_airports() {
    let found = |query: &str| -> Vec<&str> {
        catalogue().search(query, 20).iter().map(|e| e.row().ident.as_str()).collect()
    };
    for (together, apart) in [
        ("Zürich", "Zu\u{308}rich"),
        ("São Paulo", "Sa\u{303}o Paulo"),
        ("Ísafjörður", "I\u{301}safjo\u{308}rður"),
    ] {
        assert!(!found(together).is_empty(), "{together}");
        assert_eq!(found(together), found(apart), "{together}");
    }
}

#[test]
fn gate_5_the_fixed_queries_find_what_they_should() {
    let wrong: Vec<String> = (QUERIES.iter())
        .filter(|(query, ident)| first(query).is_none_or(|e| e.row().ident != *ident))
        .map(|(query, ident)| format!("{query:?} should find {ident}: {:?}", catalogue().search(query, 5)))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn gate_5_nearest_agrees_with_a_plain_check() {
    let all = catalogue();
    let mut points = vec![(PI / 2.0, 0.3), (-PI / 2.0, -2.0)];
    // Either side of the antimeridian, up and down it.
    points.extend((0..100).map(|i| {
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        ((f64::from(i) - 50.0) * 1.6 * DEG, side * (PI - 1e-6 * f64::from(i)))
    }));
    let mut state = 20_261_224_u64;
    while points.len() < 1_000 {
        let mut unit = || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1_u64 << 53) as f64
        };
        points.push(((2.0 * unit() - 1.0).asin(), (2.0 * unit() - 1.0) * PI));
    }
    for point in points {
        let mut plain: Vec<(f64, usize)> =
            all.entries().map(|e| (haversine(point, e.position()), e.index)).collect();
        plain.select_nth_unstable_by(5, |a, b| a.0.total_cmp(&b.0));
        plain.truncate(5);
        plain.sort_by(|a, b| a.0.total_cmp(&b.0));
        for ((entry, metres), (is, index)) in all.nearest(point.0, point.1, 5).into_iter().zip(plain) {
            assert!((metres - is).abs() < 0.01, "{point:?}: {entry:?} at {metres}, {is}");
            assert!(entry.index == index || (metres - is).abs() < 1e-3, "{point:?}");
        }
    }
}

#[test]
fn an_airport_with_no_runway_is_found_and_cant_be_flown() {
    let vagar = first("EKVG").unwrap();
    assert!(!vagar.usable() && vagar.airport().is_none());
    assert_eq!((vagar.row().name.as_str(), vagar.country()), ("Vágar Airport", "Faroe Islands"));
}

#[test]
fn gate_2_the_six_come_from_their_own_table() {
    for typed in airports() {
        let entry = first(&typed.icao).unwrap();
        assert!(entry.usable());
        for airport in [entry.airport().unwrap(), find_airport(&typed.icao).unwrap()] {
            assert_eq!(serde_json::to_vec(&airport).unwrap(), serde_json::to_vec(&typed).unwrap());
            assert!(airport.runways.iter().all(|r| r.dress.is_none()));
        }
    }
}

/// Gate 3, but for what's drawn (vfs-airport) and how a flight starts (vfs-app).
#[test]
fn gate_3_every_airport_passes_the_pure_checks() {
    let geoid = Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).unwrap();
    let bare = SurfaceSnapshot::new(Arc::new(geoid));
    let mut codes = HashSet::new();
    let (mut airports, mut runways, mut refused) = (0, 0, 0);
    for entry in catalogue().entries() {
        assert!(codes.insert(entry.code()), "{entry:?}");
        let Some(airport) = entry.airport() else { continue };
        airports += 1;
        let icao = &airport.icao;
        assert_eq!(find_airport(icao).unwrap().name, airport.name, "{icao}");
        assert!(airport.lat.abs() < 85.0 * DEG && airport.lon.abs() <= PI, "{icao}");
        assert!((-500.0..5_500.0).contains(&airport.elevation), "{icao} {}", airport.elevation);
        assert_eq!(airport.runways.len() % 2, 0, "{icao}");
        let typed = airport.runways[0].dress.is_none();
        for r in &airport.runways {
            let id = format!("{icao} {}", r.id);
            assert!((150.0..=5_600.0).contains(&r.length), "{id} {}", r.length);
            assert!((0.0..2.0 * PI).contains(&r.heading), "{id}");
            assert!((3.0..=153.0).contains(&r.width), "{id} {}", r.width);
            assert!(r.displaced.is_some_and(|d| (0.0..0.5 * r.length + 0.1).contains(&d)), "{id}");
            // Its length and heading are its ends'.
            let far = haversine((r.lat, r.lon), (r.end_lat, r.end_lon));
            assert!((far / r.length - 1.0).abs() < 0.01, "{id} {far} {}", r.length);
            let mut alone = bare.clone();
            alone.set_runways(std::slice::from_ref(r)).unwrap();
            for t in [0.0, r.displaced.unwrap() / r.length, 0.5, 1.0] {
                let height =
                    alone.sample_height(r.lat + (r.end_lat - r.lat) * t, r.lon + (r.end_lon - r.lon) * t);
                let is = r.elevation + (r.end_elevation - r.elevation) * t;
                assert!((height.height_msl - is).abs() < 0.01, "{id} {t} {height:?} {is}");
            }
            let undulation = alone.geoid(r.lat, r.lon);
            assert!(typed || (r.undulation.unwrap() - undulation).abs() < 0.006, "{id} {undulation}");
        }
        // Each runway's two ends follow each other, one the other turned round.
        for pair in airport.runways.as_chunks::<2>().0.iter().filter(|_| !typed) {
            let [near, far] = pair;
            assert_eq!((near.lat, near.lon, near.end_elevation), (far.end_lat, far.end_lon, far.elevation));
            runways += 1;
        }
        refused += usize::from(area(&airport).is_err());
        bare.clone().set_airport(&airport).unwrap();
    }
    assert_eq!(airports, 13_348);
    println!("{runways} runways not typed in; generated pavement refused at {refused} airports");
}

/// Gate 7 of docs/design/m8-arctic-terrain.md: a runway and its airport are at the heights the
/// database has for them, whatever its elevation tiles held.
#[test]
fn a_runway_on_ground_that_was_raised_is_at_its_own_height() {
    let mut raised = 0;
    for entry in catalogue().entries() {
        let Some(airport) = entry.airport().filter(|a| a.runways[0].dress.is_some()) else { continue };
        for (row, ends) in entry.row().runways.iter().zip(airport.runways.as_chunks::<2>().0) {
            for (runway, height) in ends.iter().zip(row.heights) {
                assert_eq!(runway.elevation, f64::from(height) / 10.0, "{} {}", airport.icao, runway.id);
            }
            raised += usize::from(row.raised);
        }
        if let Some(stated) = entry.row().elevation {
            assert_eq!(airport.elevation, f64::from(stated) / 10.0, "{}", airport.icao);
        }
    }
    assert_eq!(raised, 448);
}

/// Every end is dressed by its own row's words and nothing else, read here apart from
/// `Dress::new`. What's drawn is checked against the dress in vfs-airport.
#[test]
fn gate_4_every_end_has_what_its_data_lists() {
    let mut listed = [0; 6];
    for entry in catalogue().entries() {
        let Some(airport) = entry.airport().filter(|a| a.runways[0].dress.is_some()) else { continue };
        let ends = entry.row().runways.iter().flat_map(|r| [(r, 0), (r, 1)]);
        assert_eq!(ends.clone().count(), airport.runways.len());
        for ((row, end), runway) in ends.zip(&airport.runways) {
            let id = format!("{} {}", airport.icao, runway.id);
            let dress = runway.dress.as_ref().unwrap();
            let words = &row.fixtures[end];
            let word = |i: usize| words.split('|').nth(i).unwrap_or("");
            let faa = !words.is_empty();
            assert_eq!((dress.surface, dress.faa), (row.surface, faa), "{id}");
            let hard = matches!(row.surface, Surface::Asphalt | Surface::Concrete);
            let paint = match (hard, faa, word(0)) {
                (false, ..) => Paint::None,
                (true, false, _) if runway.length < 1_200.0 => Paint::Basic,
                (true, false, _) | (true, true, "NPI") => Paint::NonPrecision,
                (true, true, "PIR") => Paint::Precision,
                (true, true, "BSC") => Paint::Basic,
                (true, true, "NRS") => Paint::Numbers,
                (true, true, _) => Paint::None,
            };
            assert_eq!(dress.paint, paint, "{id}");
            let lit = if faa { ["LOW", "MED", "HIGH"].contains(&row.edge.as_str()) } else { row.edge == "1" };
            assert_eq!(dress.edge_lights.is_some(), lit, "{id}");
            let units = |code: &str| ["P2L", "P2R", "P4L", "P4R"].contains(&code).then(|| code.to_owned());
            let papi = dress.papi.map(|p| format!("P{}{}", p.units, if p.right { "R" } else { "L" }));
            assert_eq!(papi, units(word(1)), "{id}");
            if let (Some(papi), Ok(angle)) = (dress.papi, word(2).parse::<f64>()) {
                assert!(papi.angle == angle || !(2.0..=7.0).contains(&angle) && papi.angle == 3.0, "{id}");
            }
            let system = dress.approach.map(|a| format!("{a:?}").to_uppercase());
            let drawn = ["MALS", "MALSF", "MALSR", "SSALR", "ALSF1", "ALSF2"];
            assert_eq!(system, drawn.contains(&word(3)).then(|| word(3).to_owned()), "{id}");
            let flags = [dress.identifier_lights, dress.centerline_lights, dress.touchdown_lights];
            assert_eq!(flags, [4, 5, 6].map(|i| word(i) == "Y"), "{id}");
            let has = [lit, papi.is_some(), system.is_some(), flags[0], flags[1], flags[2]];
            for (count, has) in listed.iter_mut().zip(has) {
                *count += usize::from(has);
            }
        }
    }
    println!("ends with edge lights, PAPI, approach, identifier, centerline, touchdown: {listed:?}");
    assert!(listed.iter().all(|&count| count > 100), "{listed:?}");
}

/// Gate 6's times, in a release build: `cargo test --release ... -- --ignored gate_6`.
#[test]
#[ignore = "a timing, for a release build with nothing else running"]
fn gate_6_reading_and_searching_are_quick() {
    let median = |mut run: Box<dyn FnMut()>| {
        let mut times: Vec<f64> = (0..20)
            .map(|_| {
                let start = Instant::now();
                run();
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[10]
    };
    let read = median(Box::new(|| assert!(!Catalogue::read().is_empty())));
    println!("reading the database: {read:.2} ms");
    let slowest = (QUERIES.iter())
        .map(|&(query, _)| (median(Box::new(move || drop(catalogue().search(query, 200)))), query))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    println!("the slowest search: {slowest:.2?} ms");
    assert!(read <= 50.0 && slowest.0 <= 5.0);
}
