//! docs/design/m8-radio-navigation.md's gates on what the receivers hear.

use vfs_world::airports::{Runway, metres_per_radian};
use vfs_world::catalogue::catalogue;
use vfs_world::radio::{Course, InUse, Place, STOP_DOTS};
use vfs_world::stations::table::{LocalizerKind, StationRow, Volume};
use vfs_world::stations::{LandingAid, stations};
use vfs_world::vfs_core::geodesy::{from_ecef, ned_basis, to_ecef};
use vfs_world::vfs_core::math::{DEG, FOOT, add, cross, dot, scale, sub, unit};

const NM: f64 = 1_852.0;

/// Gate 3: 2,000 fixed cases against `scripts/stations/receivers.py`, which works them out by the
/// geodesic. The same flags in each, needles to 0.02 dots, radials to 0.05°, distances to 5 m.
#[test]
fn gate_3_the_receivers_match_the_reference() {
    let number = |text: &str| -> f64 { text.parse().unwrap() };
    let (mut worst, mut wrong, mut cases) = ([0.0_f64; 4], Vec::new(), 0);
    for line in include_str!("fixtures/receivers.tsv").lines() {
        let [
            lat,
            lon,
            altitude,
            ground,
            khz,
            airport,
            end,
            from,
            speed,
            kind,
            ident,
            course,
            slope,
            dme,
            metres,
            marker,
        ] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let place = Place {
            lat: number(lat) * DEG,
            lon: number(lon) * DEG,
            altitude: number(altitude),
            ground: number(ground),
        };
        let runway = (!airport.is_empty()).then_some((airport, end));
        let in_use = InUse { runway, wind: (number(from), number(speed)) };
        let heard = stations().receive(khz.parse().unwrap(), &place, &in_use);
        let mut off = |which: usize, by: f64| {
            worst[which] = worst[which].max(by.abs());
            by.abs() <= [0.02, 0.05, 0.02, 5.0][which]
        };
        let needle = match heard.course {
            None => kind.is_empty(),
            Some(Course::Localizer { aid, dots }) => {
                kind == "ILS" && aid.row.call == ident && off(0, dots - number(course))
            }
            Some(Course::Vor { station, radial }) => {
                let by = (radial - number(course) + 180.0).rem_euclid(360.0) - 180.0;
                kind == "VOR" && station.ident == ident && off(1, by)
            }
        };
        let glide = match heard.slope {
            None => slope.is_empty(),
            Some(dots) => !slope.is_empty() && off(2, dots - number(slope)),
        };
        let distance = match heard.distance {
            None => dme.is_empty(),
            Some(d) => d.ident == dme && off(3, d.metres - number(metres)),
        };
        let over = stations().marker(&place).map_or("", |m| m.code()) == marker;
        if !(needle && glide && distance && over) {
            wrong.push(format!("{needle} {glide} {distance} {over}: {line}\n    {heard:?}"));
        }
        cases += 1;
    }
    println!(
        "worst: localizer {:.4} dots, radial {:.4}°, slope {:.4} dots, distance {:.2} m",
        worst[0], worst[1], worst[2], worst[3]
    );
    assert_eq!(cases, 2_000);
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong[..wrong.len().min(8)].join("\n"));
}

/// The runway a landing aid leads to, as the app draws it.
fn runway(aid: &LandingAid) -> Runway {
    let airport = catalogue().by_exact_code(&aid.row.airport).unwrap().airport().unwrap();
    let same = |r: &&Runway| r.id.trim_start_matches('0') == aid.row.end.trim_start_matches('0');
    airport.runways.iter().find(same).unwrap().clone()
}

/// A place `ahead` metres before the threshold of `r`, `right` of its centerline as a pilot landing
/// sees it, and `up` over the threshold. The centerline runs on straight in space.
fn before(r: &Runway, ahead: f64, right: f64, up: f64) -> Place {
    let [near, far] = [(r.lat, r.lon), (r.end_lat, r.end_lon)].map(|(lat, lon)| to_ecef(lat, lon, 0.0));
    let [_, _, down] = ned_basis(r.lat, r.lon);
    let run = sub(far, near);
    let along = unit(sub(run, scale(down, dot(run, down))));
    let to_the_right = cross(down, along);
    let displaced = r.displaced.unwrap_or(0.0);
    let there = from_ecef(add(near, add(scale(along, displaced - ahead), scale(to_the_right, right))));
    let threshold = r.elevation + (r.end_elevation - r.elevation) * displaced / r.length;
    Place { lat: there.lat, lon: there.lon, altitude: threshold + up, ground: threshold }
}

fn tuned<'a>(aid: &'a LandingAid) -> InUse<'a> {
    InUse { runway: Some((&aid.row.airport, &aid.row.end)), ..InUse::default() }
}

fn needle(aid: &LandingAid, place: &Place) -> f64 {
    match stations().receive(aid.row.khz, place, &tuned(aid)).course {
        Some(Course::Localizer { aid: heard, dots }) if heard.row.call == aid.row.call => dots,
        other => panic!("{} {} {}: {other:?}", aid.row.airport, aid.row.end, aid.row.call),
    }
}

/// Gate 4: on the runway's own line as the app draws it, a localizer that stands on it has its
/// needle in the middle, and 350 ft to either side at the threshold it's at two dots.
#[test]
fn gate_4_every_localizer_leads_to_its_runway() {
    let (mut on_the_line, mut full, mut narrow) = (0, 0, 0);
    let mut worst: f64 = 0.0;
    for aid in stations().aids().iter().filter(|a| a.row.localizer.across == 0) {
        let r = runway(aid);
        // Clear of the ground, and under the localizer's top.
        let far = needle(aid, &before(&r, 5.0 * NM, 0.0, 500.0));
        worst = worst.max(far.abs());
        assert!(far.abs() < 0.1, "{} {}: {far} dots at 5 NM", aid.row.airport, aid.row.end);
        on_the_line += 1;
        let right = needle(aid, &before(&r, 5.0 * NM, 100.0, 500.0));
        assert!(right < far, "{} {}: the needle leads away", aid.row.airport, aid.row.end);
        // Where the course's width isn't held at its least or most.
        let held = !(1.501 * DEG..2.999 * DEG).contains(&aid.half_width);
        for side in [-1.0, 1.0] {
            let at = needle(aid, &before(&r, 0.0, side * 350.0 * FOOT, 15.0));
            assert!(at * side < 0.0, "{} {}: {at} dots", aid.row.airport, aid.row.end);
            if held {
                narrow += 1;
            } else {
                assert!((at.abs() - 2.0).abs() < 0.1, "{} {}: {at} dots", aid.row.airport, aid.row.end);
                full += 1;
            }
        }
    }
    println!(
        "{on_the_line} localizers, worst {worst:.4} dots at 5 NM; {full} edges at two dots, {narrow} held"
    );
    assert_eq!(on_the_line, 1_477);
    assert!(full > 1_500);
}

/// Gate 5: every glideslope reads the middle at its angle at 3 NM, and crosses the threshold at 25 to
/// 100 ft at 99% of them.
#[test]
fn gate_5_every_glideslope_comes_down_to_its_runway() {
    let (mut slopes, mut crossings) = (0, Vec::new());
    for aid in stations().aids() {
        let Some((_, angle)) = aid.slope else { continue };
        let r = runway(aid);
        if aid.row.localizer.across != 0 {
            continue;
        }
        let read = |ahead: f64, up: f64| {
            stations().receive(aid.row.khz, &before(&r, ahead, 0.0, up), &tuned(aid)).slope
        };
        // The height at which the needle is in the middle, found by halving between two it's heard at.
        let level = |ahead: f64| {
            let spot = aid.row.slope.unwrap().0;
            let from_it = (ahead + f64::from(spot.along) / 10.0 - r.displaced.unwrap_or(0.0))
                .hypot(f64::from(spot.across) / 10.0);
            let foot = aid_height(aid, &r) - before(&r, 0.0, 0.0, 0.0).altitude;
            let (mut low, mut high) = (foot + from_it * angle * 0.7, foot + from_it * angle * 1.4);
            for _ in 0..50 {
                let middle = (low + high) / 2.0;
                if read(ahead, middle)? < 0.0 { high = middle } else { low = middle }
            }
            assert!(read(ahead, low)?.abs() < 1e-3, "{} {}: {low} m", aid.row.airport, aid.row.end);
            Some(low)
        };
        slopes += 1;
        let at = level(3.0 * NM).unwrap_or_else(|| panic!("{} {}: silent", aid.row.airport, aid.row.end));
        // The angle there from the antenna, by the straight line in space.
        let place = before(&r, 3.0 * NM, 0.0, at);
        let dots = read(3.0 * NM, at).unwrap();
        assert!(dots.abs() < 0.05, "{} {}: {dots}", aid.row.airport, aid.row.end);
        let spot = aid.row.slope.unwrap().0;
        let displaced = r.displaced.unwrap_or(0.0);
        let glide = before(&r, displaced - f64::from(spot.along) / 10.0, f64::from(spot.across) / 10.0, 0.0);
        let [a, b] = [(&glide, 0.0), (&place, 0.0)].map(|(p, h)| to_ecef(p.lat, p.lon, h));
        let away = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
        let curve = away * away / (2.0 * 6_371_000.0);
        let elevation = ((place.altitude - aid_height(aid, &r) - curve) / away).atan();
        assert!(
            (elevation - angle).abs() < 0.03 * DEG,
            "{} {}: {}°",
            aid.row.airport,
            aid.row.end,
            elevation / DEG
        );
        // Silent at its own threshold is as odd as crossing it at no height.
        crossings.push((level(0.1).unwrap_or(0.0) / FOOT, format!("{} {}", aid.row.airport, aid.row.end)));
    }
    crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
    let odd: Vec<_> = crossings.iter().filter(|(ft, _)| !(25.0..=100.0).contains(ft)).collect();
    println!("{slopes} slopes, crossing at a median of {:.0} ft; {odd:?}", crossings[crossings.len() / 2].0);
    assert!(odd.len() * 100 <= crossings.len(), "{odd:?}");
}

/// The glideslope antenna's height, with the runway as drawn.
fn aid_height(aid: &LandingAid, r: &Runway) -> f64 {
    let row = catalogue().by_exact_code(&aid.row.airport).unwrap().row();
    let (runway, side) = (row.runways.iter())
        .find_map(|w| Some((w, w.ids.iter().position(|id| *id == aid.row.end)?)))
        .unwrap();
    f64::from(aid.row.slope.unwrap().0.elevation - runway.heights[side]) / 10.0 + r.elevation
}

/// The feet and miles of the FAA's AIM, table 1-1-1: just under each height and just over it.
#[test]
fn gate_6_a_station_reaches_as_far_as_published() {
    let steps: [(Volume, &[(f64, f64)]); 7] = [
        (Volume::Terminal, &[(1_100.0, 25.0), (11_900.0, 25.0), (12_100.0, 0.0)]),
        (Volume::Low, &[(1_100.0, 40.0), (17_900.0, 40.0), (18_100.0, 0.0)]),
        (
            Volume::High,
            &[
                (1_100.0, 40.0),
                (14_400.0, 40.0),
                (14_600.0, 100.0),
                (17_900.0, 100.0),
                (18_100.0, 130.0),
                (44_900.0, 130.0),
                (45_100.0, 100.0),
                (59_900.0, 100.0),
                (60_100.0, 0.0),
            ],
        ),
        (
            Volume::VorLow,
            &[(1_100.0, 40.0), (4_900.0, 40.0), (5_100.0, 70.0), (17_900.0, 70.0), (18_100.0, 0.0)],
        ),
        (
            Volume::VorHigh,
            &[
                (1_100.0, 40.0),
                (4_900.0, 40.0),
                (5_100.0, 70.0),
                (14_400.0, 70.0),
                (14_600.0, 100.0),
                (17_900.0, 100.0),
                (18_100.0, 130.0),
                (44_900.0, 130.0),
                (45_100.0, 100.0),
                (60_100.0, 0.0),
            ],
        ),
        (Volume::DmeLow, &[(12_800.0, 130.0), (17_900.0, 130.0), (18_100.0, 0.0)]),
        (Volume::DmeHigh, &[(12_800.0, 130.0), (44_900.0, 130.0), (45_100.0, 100.0), (60_100.0, 0.0)]),
    ];
    for (volume, steps) in steps {
        let azimuth = !matches!(volume, Volume::DmeLow | Volume::DmeHigh);
        let has = |s: &&StationRow| {
            let own = if azimuth { s.vor } else { s.dme.map(|d| d.volume) };
            own == Some(volume) && s.elevation.is_some() && s.faa
        };
        let station = stations().all().iter().find(has).unwrap();
        let elevation = f64::from(station.elevation.unwrap()) / 10.0;
        let khz = if azimuth { station.khz } else { station.dme.unwrap().khz };
        let from = if azimuth { station.at } else { station.dme.unwrap().at };
        let [lat, lon] = from.map(|v| f64::from(v) / 1e7 * DEG);
        let heard = |miles: f64, feet: f64| {
            let [_, east] = metres_per_radian(lat);
            let place = Place {
                lat,
                lon: lon + miles * NM / east,
                altitude: elevation + feet * FOOT,
                ground: elevation,
            };
            let heard = stations().receive(khz, &place, &InUse::default());
            if azimuth {
                matches!(heard.course, Some(Course::Vor { station: s, .. }) if std::ptr::eq(s, station))
            } else {
                heard.distance.is_some_and(|d| d.ident == station.ident)
            }
        };
        for &(feet, miles) in steps {
            let what = format!("{volume:?} {} at {feet} ft", station.ident);
            if miles > 0.0 {
                assert!(heard(miles * 0.995, feet), "{what}, {miles} NM: silent inside");
                assert!(!heard(miles * 1.01, feet), "{what}, {miles} NM: heard outside");
            } else {
                assert!(!heard(20.0, feet), "{what}: heard over its top");
            }
        }
        // Low down the Earth's curve decides: 200 ft over the station's ground gives 22 NM.
        assert!(heard(21.0, 200.0) && !heard(24.0, 200.0), "{volume:?} at 200 ft");
    }
}

/// Both ends of a runway on one frequency: one is on the air. The flight's, else the one into the
/// wind, else the lower number.
#[test]
fn only_one_end_of_a_shared_frequency_is_on_the_air() {
    let shared: Vec<(&LandingAid, &LandingAid)> = (stations().aids().iter())
        .flat_map(|a| stations().aids_at(&a.row.airport).iter().map(move |b| (a, b)))
        .filter(|(a, b)| a.row.khz == b.row.khz && a.row.end < b.row.end)
        .collect();
    assert!(shared.len() >= 180, "{}", shared.len());
    for (a, b) in shared {
        let r = runway(a);
        let heard = |in_use: &InUse| {
            // Over the runway's middle both localizers could be heard, if both were on.
            [before(&r, 2.0 * NM, 0.0, 300.0), before(&runway(b), 2.0 * NM, 0.0, 300.0)].map(|place| {
                match stations().receive(a.row.khz, &place, in_use).course {
                    Some(Course::Localizer { aid, .. }) => Some(aid.row.end.clone()),
                    _ => None,
                }
            })
        };
        for aid in [a, b] {
            let (other, end) = (if aid.row.end == a.row.end { b } else { a }, &aid.row.end);
            let by_runway = heard(&tuned(aid));
            assert!(by_runway.contains(&Some(end.clone())), "{} {end}: {by_runway:?}", aid.row.airport);
            assert!(
                !by_runway.contains(&Some(other.row.end.clone())),
                "{} {end}: {by_runway:?}",
                aid.row.airport
            );
            let wind = heard(&InUse { runway: None, wind: (aid.course(), 8.0) });
            assert!(!wind.contains(&Some(other.row.end.clone())), "{} {end}: {wind:?}", aid.row.airport);
        }
        let calm = heard(&InUse::default());
        assert!(!calm.contains(&Some(b.row.end.clone())), "{} {}: {calm:?}", a.row.airport, b.row.end);
    }
}

/// The offset ones don't lead along the runway, and the needle stops at 2.5 dots.
#[test]
fn an_offset_localizer_leads_by_its_own_course() {
    let offset: Vec<_> = stations().aids().iter().filter(|a| a.row.kind == LocalizerKind::Lda).collect();
    assert_eq!(offset.len(), 20);
    assert!(offset.iter().any(|a| a.row.turned.abs() > 200));
    let jac = &stations().aids_at("KJAC")[0];
    let r = runway(jac);
    let far_right = needle(jac, &before(&r, 5.0 * NM, 3_000.0, 500.0));
    assert_eq!(far_right, -STOP_DOTS);
}

/// Gate 11: `cargo test --release -p vfs-world --test receivers -- --ignored --nocapture`, alone.
#[test]
#[ignore = "a timing, for a release build with nothing else running"]
fn gate_11_reading_and_receiving_are_quick() {
    let median = |run: &mut dyn FnMut()| {
        let mut times: Vec<f64> = (0..20)
            .map(|_| {
                let started = std::time::Instant::now();
                run();
                started.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[10]
    };
    let _ = catalogue();
    let reading = median(&mut || drop(vfs_world::stations::Stations::read()));
    // The frequency with the most on it, and the marker receiver with it.
    let jac = &stations().aids_at("KJAC")[0];
    let place = before(&runway(jac), 3.0 * NM, 0.0, 300.0);
    let busiest = (108_000..118_000)
        .step_by(50)
        .max_by_key(|khz| stations().all().iter().filter(|s| s.khz == *khz).count())
        .unwrap();
    let hearing = median(&mut || {
        for _ in 0..100 {
            std::hint::black_box(stations().receive(busiest, &place, &InUse::default()));
            std::hint::black_box(stations().marker(&place));
        }
    }) * 10.0;
    println!("reading the stations: {reading:.2} ms; every receiver once: {hearing:.1} µs");
    assert!(reading <= 15.0, "{reading} ms");
    assert!(hearing <= 50.0, "{hearing} µs");
}
