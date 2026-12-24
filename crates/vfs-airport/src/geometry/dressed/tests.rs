//! Gates 3 and 4 of docs/design/m8-every-airport.md, for what's drawn: every runway once, and only
//! the paint and lights its data gives.

use std::collections::BTreeMap;

use glam::Vec3;
use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface};
use vfs_world::airports::{Airport, airports, find_airport};
use vfs_world::catalogue::catalogue;
use vfs_world::dress::Papi;

use super::*;
use crate::geometry::{Strip, TaxiwayPlan, papi_unit_colour, strips};
use crate::{beam, flash, shown_colour};

/// Level ground.
#[derive(Debug)]
struct Flat(f64);
impl TerrainSampler for Flat {
    fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
        TerrainSample {
            height_ellipsoid: self.0,
            height_msl: self.0,
            normal: [0.0, 0.0, 1.0],
            friction: 0.8,
            surface: TerrainSurface::Asphalt,
            quality: TerrainQuality::Patched,
            tile_key: String::new(),
            patch_hash: String::new(),
        }
    }
    fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
        0.0
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        true
    }
}

/// How many approach lamps each system has, steady and flashing, counted from its published
/// layout: seven or 24 bars of five, the crossbars, the red bars, and the flashers.
fn approach_lamps(system: ApproachSystem) -> (usize, usize) {
    match system {
        ApproachSystem::Mals => (7 * 5 + 2 * 5, 0),
        ApproachSystem::Malsf => (7 * 5 + 2 * 5, 3),
        ApproachSystem::Malsr | ApproachSystem::Ssalr => (7 * 5 + 2 * 5, 5),
        ApproachSystem::Alsf1 => (24 * 5 + 2 * 8 + 2 * 5 + 2 * 3, 15),
        ApproachSystem::Alsf2 => (24 * 5 + 2 * 8 + 2 * 4 + 9 * 2 * 3, 15),
    }
}

/// Each airport of the database that isn't typed in, built.
fn generated() -> impl Iterator<Item = Airport> {
    let typed: Vec<String> = airports().into_iter().map(|a| a.icao).collect();
    catalogue().entries().filter_map(|entry| entry.airport()).filter(move |a| !typed.contains(&a.icao))
}

/// Runs `check` over every airport of the database on all the machine's cores, and gives the
/// number of airports and what went wrong.
fn over_the_database(check: impl Fn(&Airport) -> Vec<String> + Sync) -> (usize, Vec<String>) {
    let airports: Vec<Airport> = generated().collect();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let share = airports.len().div_ceil(cores);
    let faults = std::thread::scope(|scope| {
        let threads: Vec<_> = airports
            .chunks(share)
            .map(|part| scope.spawn(|| part.iter().flat_map(&check).collect::<Vec<_>>()))
            .collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    });
    (airports.len(), faults)
}

fn ends(strip: &Strip) -> [(&Runway, &Dress); 2] {
    [&strip.near, &strip.far].map(|runway| (runway, runway.dress.as_ref().unwrap()))
}

fn count<'a>(lamps: impl Iterator<Item = &'a Lamp>, is: impl Fn(&LightKind) -> bool) -> usize {
    lamps.filter(|lamp| is(&lamp.kind)).count()
}

/// Gate 4: an end's lamps are those its data gives, by kind and number, and none else.
fn unlisted_lights(strip: &Strip) -> Vec<String> {
    let ends = ends(strip);
    let plan = light_plan(ends);
    let mut faults = Vec::new();
    let mut expect = |what: &str, found: usize, wanted: bool| {
        if (found > 0) != wanted {
            faults.push(format!("{what}: {found} lamps, listed: {wanted}"));
        }
    };
    let edge = ends[0].1.edge_lights.is_some();
    expect("edge", count(plan.iter(), |k| *k == LightKind::Edge), edge);
    let centerline = ends.iter().any(|(_, d)| d.centerline_lights);
    expect("centerline", count(plan.iter(), |k| *k == LightKind::Centreline), centerline);
    for (end, (runway, dress)) in ends.into_iter().enumerate() {
        let own = || plan.iter().filter(move |lamp| lamp.end == end);
        let id = &runway.id;
        let approach = dress.approach.is_some();
        expect(&format!("{id} threshold"), count(own(), |k| *k == LightKind::Threshold), edge || approach);
        expect(&format!("{id} end"), count(own(), |k| *k == LightKind::End), edge);
        let touchdown = count(own(), |k| *k == LightKind::TouchdownZone);
        expect(&format!("{id} touchdown zone"), touchdown, dress.touchdown_lights);
        let mut exactly = |what: &str, found: usize, wanted: usize| {
            if found != wanted {
                expect(&format!("{id} {what}, {wanted} wanted"), found, found == 0);
            }
        };
        let identifiers = if dress.identifier_lights { 2 } else { 0 };
        exactly("identifiers", count(own(), |k| *k == LightKind::Identifier), identifiers);
        let papi = dress.papi.map_or(0, |p| usize::from(p.units));
        exactly("PAPI units", count(own(), |k| matches!(k, LightKind::PapiUnit(_))), papi);
        let (steady, flashing) = dress.approach.map_or((0, 0), approach_lamps);
        exactly("approach lamps", count(own(), |k| *k == LightKind::ApproachSteady), steady);
        exactly("flashers", count(own(), |k| matches!(k, LightKind::Flasher { .. })), flashing);
        // The PAPI stands on the listed side, its path at the listed angle.
        for lamp in own().filter(|l| matches!(l.kind, LightKind::PapiUnit(_))) {
            if dress.papi.is_some_and(|p| p.right != (lamp.across > 0.0)) {
                exactly("PAPI units on the wrong side", 1, 0);
            }
        }
        let settings: Vec<f64> = own()
            .filter_map(|l| if let LightKind::PapiUnit(angle) = l.kind { Some(angle) } else { None })
            .collect();
        let mean = settings.iter().sum::<f64>() / settings.len().max(1) as f64;
        if dress.papi.is_some_and(|p| (mean - p.angle * DEG).abs() > 1e-9) {
            exactly("PAPI angle", 1, 0);
        }
    }
    faults
}

/// Gate 4: the marks each end's paint calls for, and none else.
fn unlisted_paint(strip: &Strip) -> Vec<String> {
    let ends = ends(strip);
    let plan = paint_plan(ends);
    if !ends[0].1.surface.paved() {
        return plan.iter().map(|p| format!("{:?} on {:?}", p.mark, ends[0].1.surface)).collect();
    }
    let mut faults = Vec::new();
    let has =
        |end: Option<usize>, mark| plan.iter().any(|p| p.mark == mark && end.is_none_or(|e| p.end == e));
    let any = |paint: &[Marks]| ends.iter().any(|(_, d)| paint.contains(&d.paint));
    let mut expect = |what: String, found: bool, wanted: bool| {
        if found != wanted {
            faults.push(format!("{what}: painted {found}, listed {wanted}"));
        }
    };
    let lined = any(&[Marks::Basic, Marks::NonPrecision, Marks::Precision]);
    // A runway wholly taken up by its two ends' marks has no centerline between them.
    if !lined || ends[0].0.length > 500.0 {
        expect("centerline".into(), has(None, Mark::Centerline), lined);
    }
    expect("edge".into(), has(None, Mark::Edge), any(&[Marks::Precision]));
    let between = ends[0].0.length - ends.iter().map(|(r, _)| r.displaced.unwrap_or(0.0)).sum::<f64>();
    for (end, (runway, dress)) in ends.into_iter().enumerate() {
        let id = &runway.id;
        let on = |mark| has(Some(end), mark);
        let bars = matches!(dress.paint, Marks::NonPrecision | Marks::Precision);
        let numbered = dress.paint != Marks::None && id.contains(|c: char| c.is_ascii_digit());
        expect(format!("{id} number"), on(Mark::Designation), numbered);
        expect(format!("{id} threshold"), on(Mark::Threshold), bars);
        // Two aiming points don't fit on a shorter runway.
        let room = between > 2.0 * (300.0 + 50.0);
        if !bars || room {
            expect(format!("{id} aiming point"), on(Mark::AimingPoint), bars);
        }
        if dress.paint != Marks::Precision || between > 1_100.0 {
            let zone = dress.paint == Marks::Precision;
            expect(format!("{id} touchdown zone"), on(Mark::TouchdownZone), zone);
        }
        let displaced =
            runway.displaced.is_some_and(|d| d > 0.0) && !matches!(dress.paint, Marks::None | Marks::Numbers);
        expect(format!("{id} displaced threshold"), on(Mark::DisplacedBar), displaced);
        expect(format!("{id} arrows"), on(Mark::Arrow) && !displaced, false);
    }
    faults
}

/// Every mark lies on the runway, and no lamp of a kind that stands beside it lies on it.
fn misplaced(strip: &Strip) -> Vec<String> {
    let ends = ends(strip);
    let (length, half) = (ends[0].0.length, ends[0].0.width / 2.0);
    let mut faults = Vec::new();
    for painted in paint_plan(ends) {
        let (points, ink) = match &painted.shape {
            Shape::Rect(a0, a1, c0, c1) => (vec![(*a0, *c0), (*a1, *c1)], 0.0),
            Shape::Line(points, width) => (points.clone(), width / 2.0),
        };
        let off = |&(a, c): &(f64, f64)| a < -0.01 || a > length + 0.01 || c.abs() + ink > half + 0.01;
        if points.iter().any(off) {
            faults.push(format!("{:?} off the runway: {:?}", painted.mark, painted.shape));
        }
    }
    for lamp in light_plan(ends) {
        let beside = matches!(lamp.kind, LightKind::Edge | LightKind::PapiUnit(_) | LightKind::Identifier);
        if beside && lamp.across.abs() < half + 1.0 {
            faults.push(format!("{:?} on the runway", lamp.kind));
        }
        if !(lamp.along.is_finite() && lamp.across.is_finite()) {
            faults.push(format!("{:?} nowhere", lamp.kind));
        }
    }
    faults
}

/// Gates 3 and 4 over the whole database.
#[test]
fn every_runway_is_one_strip_with_only_the_paint_and_lights_its_data_gives() {
    let (checked, faults) = over_the_database(|airport| {
        let strips = strips(&airport.runways);
        let mut faults = Vec::new();
        if 2 * strips.len() != airport.runways.len() {
            faults.push(format!("{} strips from {} ends", strips.len(), airport.runways.len()));
        }
        for strip in &strips {
            let runway = format!("{}/{}", strip.near.id, strip.far.id);
            let found = [unlisted_lights(strip), unlisted_paint(strip), misplaced(strip)].concat();
            faults.extend(found.into_iter().map(|fault| format!("{runway}: {fault}")));
        }
        if airport.unlit() && strips.iter().any(|strip| !light_plan(ends(strip)).is_empty()) {
            faults.push("unlit, with lamps".to_owned());
        }
        faults.into_iter().map(|fault| format!("{} {fault}", airport.icao)).collect()
    });
    assert!(checked > 13_000, "only {checked} airports");
    assert!(faults.is_empty(), "{} faults: {:#?}", faults.len(), &faults[..faults.len().min(40)]);
}

/// Gate 4 for what the plan becomes: over every sixteenth airport, the mesh has a surface for each
/// strip, paint only where a plan has some, one light for each lamp, and none where there's none.
#[test]
fn what_is_laid_is_what_was_planned() {
    let kinds = std::sync::Mutex::new(BTreeMap::new());
    let (_, faults) = over_the_database(|airport| {
        let code: u32 = airport.icao.bytes().map(u32::from).sum();
        if !code.is_multiple_of(16) {
            return Vec::new();
        }
        let mesh = Geometry::build(airport, None, &Flat(airport.elevation));
        let strips = strips(&airport.runways);
        let lamps: usize = strips.iter().map(|strip| light_plan(ends(strip)).len()).sum();
        let marks: usize = strips.iter().map(|strip| paint_plan(ends(strip)).len()).sum();
        let painted = mesh.vertices.iter().any(|v| v.paint == 1.0 || v.paint == 2.0);
        let bare = strips.iter().any(|s| !s.near.dress.as_ref().unwrap().surface.paved());
        let paved = strips.iter().any(|s| s.near.dress.as_ref().unwrap().surface.paved());
        let mut faults = Vec::new();
        let mut check = |ok: bool, what: &str| {
            if !ok {
                faults.push(format!("{}: {what}", airport.icao));
            }
        };
        check(mesh.lights.len() == lamps, "lights");
        check(painted == (marks > 0), "paint");
        check(mesh.turf.is_empty() != bare, "unpaved surface");
        check(mesh.vertices.is_empty() != paved, "paved surface");
        check(mesh.floods.is_empty(), "floodlights");
        check(!airport.unlit() || mesh.lights.is_empty(), "lit");
        let finite = mesh.vertices.iter().all(|v| v.position.iter().all(|c| c.is_finite()));
        check(finite && mesh.lights.iter().all(|l| l.ecef.is_finite()), "a point that isn't");
        let mut kinds = kinds.lock().unwrap();
        *kinds.entry((bare, paved, lamps > 0)).or_insert(0) += 1;
        faults
    });
    assert!(faults.is_empty(), "{faults:#?}");
    // The share took in grass and pavement, lit and not.
    let kinds = kinds.into_inner().unwrap();
    assert!(kinds.len() >= 5, "{kinds:?}");
}

fn runway(id: &str, length: f64, width: f64, dress: &Dress) -> Runway {
    let lat = 0.6;
    let north = vfs_world::airports::metres_per_radian(lat)[0];
    Runway {
        id: id.to_owned(),
        lat,
        lon: 0.3,
        end_lat: lat + length / north,
        end_lon: 0.3,
        elevation: 0.0,
        end_elevation: 0.0,
        width,
        length,
        heading: 0.0,
        displaced: None,
        undulation: None,
        dress: Some(dress.clone()),
    }
}

/// The FAA's fixtures from its codes: paint, slope indicator, its angle, approach lights,
/// identifier, centerline and touchdown zone lights.
fn faa(codes: &str) -> Dress {
    Dress::new(Surface::Asphalt, "HIGH", vfs_world::dress::Fixtures(codes), 3_000.0, 3)
}

fn painted(plan: &[Painted], mark: Mark) -> Vec<&Shape> {
    plan.iter().filter(|p| p.mark == mark && p.end == 0).map(|p| &p.shape).collect()
}

/// AC 150/5340-1M's Table 2-2, its 125 ft example, and CS ADR-DSN.L.535's table.
#[test]
fn threshold_stripes_are_as_many_as_the_tables_give() {
    for (feet, stripes) in [(60.0, 4), (75.0, 6), (100.0, 8), (125.0, 10), (150.0, 12), (200.0, 16)] {
        assert_eq!(2 * threshold_stripes(feet * FOOT, true).0, stripes, "{feet} ft");
    }
    for (metres, stripes) in [(18.0, 4), (23.0, 6), (30.0, 8), (45.0, 12), (60.0, 16)] {
        assert_eq!(2 * threshold_stripes(metres, false).0, stripes, "{metres} m");
    }
}

/// Tables 2-3 and 2-4 of AC 150/5340-1M: how many of the five groups of touchdown zone bars a
/// runway has, by the distance between its thresholds, each limit with half a metre's grace.
#[test]
fn touchdown_zone_bars_thin_out_on_a_shorter_runway_as_the_tables_do() {
    let precision = faa("PIR||||||");
    let other = faa("NPI||||||");
    let groups = |feet: f64, far: &Dress| {
        let near = runway("18", feet * FOOT, 45.72, &precision);
        let far_end = runway("36", feet * FOOT, 45.72, far);
        let plan = paint_plan([(&near, &precision), (&far_end, far)]);
        let mut starts: Vec<i64> = painted(&plan, Mark::TouchdownZone)
            .iter()
            .map(|shape| if let Shape::Rect(a, ..) = shape { (a / FOOT).round() as i64 } else { panic!() })
            .collect();
        starts.dedup();
        starts.len()
    };
    for (feet, both) in [(7_990.0, 5), (7_988.0, 4), (6_990.0, 4), (6_988.0, 3), (5_990.0, 3), (5_988.0, 2)] {
        assert_eq!(groups(feet, &precision), both, "{feet} ft, precision at both ends");
    }
    for (feet, one) in [(6_065.0, 5), (6_063.0, 4), (5_565.0, 4), (5_563.0, 3), (5_065.0, 3), (5_063.0, 2)] {
        assert_eq!(groups(feet, &other), one, "{feet} ft, precision at one end");
    }
}

/// Figure A-1: the letter, then the number, from 210 ft past the threshold, the first centerline
/// stripe 40 ft past them, and the aiming point at 1,020 ft.
#[test]
fn a_precision_runways_marks_stand_where_the_faas_figure_has_them() {
    let dress = faa("PIR||||||");
    let near = runway("09L", 3_000.0, 45.72, &dress);
    let far = runway("27R", 3_000.0, 45.72, &dress);
    let plan = paint_plan([(&near, &dress), (&far, &dress)]);
    let ink = |shapes: &[&Shape]| {
        shapes.iter().fold((f64::MAX, f64::MIN), |(from, to), shape| {
            let Shape::Line(points, width) = shape else { panic!() };
            points
                .iter()
                .fold((from, to), |(from, to), p| (from.min(p.0 - width / 2.0), to.max(p.0 + width / 2.0)))
        })
    };
    let strokes = painted(&plan, Mark::Designation);
    // One stroke is the L; a single 9 follows, with no zero before it.
    let (from, to) = ink(&strokes[..1]);
    assert!((from / FOOT - 210.0).abs() < 0.1 && (to / FOOT - 270.0).abs() < 0.1, "{from} {to}");
    let (from, to) = ink(&strokes[1..]);
    assert_eq!(strokes.len(), 2);
    assert!((from / FOOT - 290.0).abs() < 0.1 && (to / FOOT - 350.0).abs() < 0.1, "{from} {to}");
    let Shape::Rect(first, ..) = painted(&plan, Mark::Centerline)[0] else { panic!() };
    assert!((first / FOOT - 390.0).abs() < 0.1, "{first}");
    let aiming = painted(&plan, Mark::AimingPoint);
    let Shape::Rect(a0, a1, c0, c1) = aiming[1] else { panic!() };
    let feet = [a0, a1, c0, c1].map(|m| (m / FOOT).round());
    assert_eq!(feet, [1_020.0, 1_170.0, 36.0, 66.0]);
    // ICAO's single digits have a zero before them, and its numerals are 9 m tall.
    let icao = Dress { faa: false, paint: Marks::Basic, ..dress };
    let strokes = |id: &str| {
        let near = runway(id, 1_000.0, 30.0, &icao);
        let plan = paint_plan([(&near, &icao), (&near, &icao)]);
        let (from, to) = ink(&painted(&plan, Mark::Designation));
        (painted(&plan, Mark::Designation).len(), to - from)
    };
    assert_eq!(strokes("09").0, 2);
    assert!((strokes("09").1 - 9.0).abs() < 0.01);
}

/// The runway's landing end sees green and its far end red, yellow edge lights over the last 2,000
/// ft of an instrument runway, white over the rest, and red centerline lights at the end.
#[test]
fn lamps_show_each_direction_its_own_color() {
    let dress = faa("PIR|P4L|3|MALSR|N|Y|Y");
    let near = runway("18", 3_000.0, 45.72, &dress);
    let far = Runway {
        lat: near.end_lat,
        end_lat: near.lat,
        heading: std::f64::consts::PI,
        ..runway("36", 3_000.0, 45.72, &dress)
    };
    let airport = Airport {
        icao: "TEST".into(),
        name: String::new(),
        lat: near.lat,
        lon: near.lon,
        elevation: 0.0,
        runways: vec![near.clone(), far],
    };
    let mesh = Geometry::build(&airport, None, &Flat(0.0));
    let north = vfs_world::airports::metres_per_radian(near.lat)[0];
    // On a 3 degree path 2 km before the threshold, and past the far end looking back.
    let landing = DVec3::from(to_ecef(near.lat - 2_000.0 / north, near.lon, 120.0));
    let leaving = DVec3::from(to_ecef(near.end_lat + 2_000.0 / north, near.lon, 120.0));
    let along = |light: &Light| {
        let at = vfs_core::geodesy::from_ecef(light.ecef.to_array());
        (at.lat - near.lat) * north
    };
    let seen = |eye: DVec3, kind: LightKind, from: f64, to: f64| {
        let mut colours: Vec<[f32; 3]> = mesh
            .lights
            .iter()
            .filter(|l| l.kind == kind && (from..to).contains(&along(l)))
            .map(|l| shown_colour(l, eye, None))
            .filter(|c| c.iter().any(|&c| c > 0.01))
            .collect();
        colours.sort_by(|a, b| a.partial_cmp(b).unwrap());
        colours.dedup();
        colours
    };
    assert_eq!(seen(landing, LightKind::Threshold, -10.0, 10.0), [GREEN]);
    assert_eq!(seen(landing, LightKind::End, 2_990.0, 3_010.0), [RED]);
    assert!(seen(landing, LightKind::End, -10.0, 10.0).is_empty());
    assert!(seen(landing, LightKind::Threshold, 2_990.0, 3_010.0).is_empty());
    assert_eq!(seen(landing, LightKind::Edge, 0.0, 2_380.0), [WHITE]);
    assert_eq!(seen(landing, LightKind::Edge, 2_400.0, 3_000.0), [AMBER]);
    assert_eq!(seen(leaving, LightKind::Edge, 0.0, 600.0), [AMBER]);
    assert_eq!(seen(leaving, LightKind::Edge, 620.0, 3_000.0), [WHITE]);
    assert_eq!(seen(landing, LightKind::Centreline, 0.0, 2_080.0), [WHITE]);
    let mut turns = vec![RED, WHITE];
    turns.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(seen(landing, LightKind::Centreline, 2_090.0, 2_690.0), turns);
    assert_eq!(seen(landing, LightKind::Centreline, 2_700.0, 3_000.0), [RED]);
    // Touchdown zone lights face the landing aircraft alone.
    assert_eq!(seen(landing, LightKind::TouchdownZone, 0.0, 1_000.0), [WHITE]);
    assert!(seen(leaving, LightKind::TouchdownZone, 0.0, 1_000.0).is_empty());
}

/// The path a PAPI shows as on course is the listed one, half its units red and half white, and it
/// crosses the threshold about as high as the FAA's table has it.
#[test]
fn a_papi_shows_its_listed_angle_on_its_listed_side() {
    for (units, right, angle) in [(4_u8, false, 3.0), (4, true, 3.5), (2, false, 4.0)] {
        let dress = Dress { papi: Some(Papi { units, right, angle }), ..faa("BSC||||||") };
        let near = runway("18", 1_500.0, 30.0, &dress);
        let lamps = light_plan([(&near, &dress), (&near, &Dress { papi: None, ..dress.clone() })]);
        let unit = |l: &&Lamp| matches!(l.kind, LightKind::PapiUnit(_));
        let papi: Vec<&Lamp> = lamps.iter().filter(unit).collect();
        assert_eq!(papi.len(), usize::from(units));
        assert!(papi.iter().all(|l| (l.across > 0.0) == right));
        // On the path, 3 km out.
        let whites = papi
            .iter()
            .filter(|l| {
                let LightKind::PapiUnit(setting) = l.kind else { unreachable!() };
                let at = DVec3::from(to_ecef(0.6, 0.3, 0.0));
                let up = geodetic_up(at);
                let level = up.any_orthonormal_vector();
                let eye = at + (level * (angle * DEG).cos() + up * (angle * DEG).sin()) * 3_000.0;
                papi_unit_colour(at, eye, setting)[1] > 0.5
            })
            .count();
        assert_eq!(whites, papi.len() / 2);
        let crossing = papi[0].along * (angle * DEG).tan() / FOOT;
        assert!((38.0..55.0).contains(&crossing), "{crossing} ft over the threshold");
    }
}

/// The pair of identifier lights flash together twice a second, each turned away from the runway;
/// a MALSR's flashers run in towards the threshold.
#[test]
fn flashers_run_inward_and_identifiers_flash_together() {
    let at = |kind, tick: u32| flash(kind, f64::from(tick) * 0.01 + 0.001) > 0.0;
    let on = |kind| (0..50).filter(|&t| at(kind, t)).collect::<Vec<u32>>();
    assert_eq!(on(LightKind::Identifier), (0..10).collect::<Vec<_>>());
    let outer = on(LightKind::Flasher { index: 4, of: 5 });
    let inner = on(LightKind::Flasher { index: 0, of: 5 });
    assert_eq!((outer[0], inner[0], inner.len()), (0, 40, 10));
    assert_eq!(flash(LightKind::Edge, 0.3), 1.0);

    let dress = faa("BSC||||Y||");
    let near = runway("18", 1_500.0, 30.0, &dress);
    let far = Runway { lat: near.end_lat, end_lat: near.lat, ..runway("36", 1_500.0, 30.0, &dress) };
    let airport = Airport {
        icao: "TEST".into(),
        name: String::new(),
        lat: near.lat,
        lon: near.lon,
        elevation: 0.0,
        runways: vec![near.clone(), far],
    };
    let mesh = Geometry::build(&airport, None, &Flat(0.0));
    let [north, east] = vfs_world::airports::metres_per_radian(near.lat);
    // An eye 2 km out and 800 m right of the approach sees the right hand light and not the left.
    let eye = DVec3::from(to_ecef(near.lat - 2_000.0 / north, near.lon + 800.0 / east, 100.0));
    let mut shares: Vec<(bool, f32)> = mesh
        .lights
        .iter()
        .filter(|l| l.kind == LightKind::Identifier)
        .filter(|l| vfs_core::geodesy::from_ecef(l.ecef.to_array()).lat < near.lat + 1e-6)
        .map(|l| {
            let right = vfs_core::geodesy::from_ecef(l.ecef.to_array()).lon > near.lon;
            (right, beam(l.aim.unwrap(), l.ecef, eye, crate::APPROACH_BEAM))
        })
        .collect();
    shares.sort_by_key(|s| s.0);
    assert_eq!(shares.len(), 2);
    assert!(shares[1].1 > 0.99 && shares[0].1 < 0.01, "{shares:?}");
}

/// Approach lights stand level with the threshold where the ground falls away before it.
#[test]
fn approach_lights_stay_level_over_a_drop() {
    #[derive(Debug)]
    struct Cliff;
    impl TerrainSampler for Cliff {
        fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
            Flat(if lat < 0.6 - 1e-5 { 0.0 } else { 90.0 }).sample(lat, lon)
        }
        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }
        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            true
        }
    }
    let dress = faa("PIR|||ALSF2|||");
    let near = runway("18", 3_000.0, 45.72, &dress);
    let plain = faa("PIR||||||");
    let far = Runway { lat: near.end_lat, end_lat: near.lat, ..runway("36", 3_000.0, 45.72, &plain) };
    let airport = Airport {
        icao: "TEST".into(),
        name: String::new(),
        lat: near.lat,
        lon: near.lon,
        elevation: 0.0,
        runways: vec![near, far],
    };
    let mesh = Geometry::build(&airport, None, &Cliff);
    let heights: Vec<f64> = mesh
        .lights
        .iter()
        .filter(|l| matches!(l.kind, LightKind::ApproachSteady | LightKind::Flasher { .. }))
        .map(|l| vfs_core::geodesy::from_ecef(l.ecef.to_array()).altitude)
        .collect();
    assert_eq!(heights.len(), 198 + 15);
    assert!(heights.iter().all(|h| (h - 90.9).abs() < 0.01), "{heights:?}");
}

/// A longer runway's pavement lies over a shorter one's it crosses, both under the paint, and an
/// unpaved one's isn't pavement at all.
#[test]
fn crossing_runways_dont_share_a_height() {
    let airport = find_airport("KMDW").expect("Chicago Midway is in the database");
    assert!(airport.runways.len() >= 4);
    let mesh = Geometry::build(&airport, None, &Flat(airport.elevation));
    let height = |v: &crate::geometry::Vertex| {
        let ecef = mesh.anchor + Vec3::from(v.position).as_dvec3();
        vfs_core::geodesy::from_ecef(ecef.to_array()).altitude - airport.elevation
    };
    let mut lifts: Vec<i64> = mesh
        .vertices
        .iter()
        .filter(|v| v.paint == 0.0 || v.paint >= 3.0)
        .map(|v| (height(v) * 1_000.0).round() as i64)
        .collect();
    lifts.sort_unstable();
    lifts.dedup();
    let (low, high) = (lifts[0], lifts[lifts.len() - 1]);
    assert!(low >= 19 && high <= 31 && high - low >= 2, "{lifts:?} mm");
    assert!(mesh.vertices.iter().filter(|v| v.paint == 1.0).all(|v| height(v) > 0.0335));
}

/// An unlit airport's generated taxiways have no edge lights, and a lit one's have.
#[test]
fn an_unlit_airport_has_no_taxiway_lights() {
    use vfs_world::pavement::PavementLayout;
    let kjac = find_airport("KJAC").unwrap();
    let layout = PavementLayout::for_airport(&kjac).unwrap().unwrap();
    let lights = |edge: &str| {
        let mut airport = kjac.clone();
        for runway in &mut airport.runways {
            let codes = vfs_world::dress::Fixtures("BSC||||||");
            runway.dress = Some(Dress::new(Surface::Asphalt, edge, codes, runway.length, 3));
        }
        let plan = TaxiwayPlan::generated(&airport, &layout, true);
        let mesh = Geometry::build_with(&airport, None, &Flat(1_900.0), &plan);
        (mesh.lights.len(), mesh.lights.iter().filter(|l| l.kind == LightKind::TaxiwayEdge).count())
    };
    assert_eq!(lights("-"), (0, 0));
    assert!(lights("MED").1 > 100);
}
