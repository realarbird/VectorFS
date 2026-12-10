//! The M7 KJAC contact-material gate (docs/design/m7-kjac-materials.md): the world's KJAC
//! surface, queried on its runway, taxiways, aprons and outside its pavement, resolved by the
//! contact material resolver, against the sources' materials and M4's priorities.

use super::{
    assembly::Assembly,
    material,
    pilot::IDLE,
    taxi::{Taxi, profile::ground_profile},
};
use crate::{aerodynamics::mass_properties, terrain::AnalyticTerrain};
use serde_json::Value;
use std::{fs, path::PathBuf, sync::Arc};
use vfs_core::{
    flight_model::{GroundHandlingDefinition, GroundMaterial},
    geodesy::{from_ecef, ned_basis, to_ecef},
    math::{DEG, Vec3, add, cross, dot, hypot, rotate, scale, sub, unit},
    types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface, neutral_controls},
};
use vfs_world::{
    SurfaceSnapshot,
    airports::{Runway, find_airport, metres_per_radian},
    geoid::Geoid,
    tiles::{TerrainTile, TileKey},
};

type Point = [f64; 2];

fn world() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vfs-world")
}

/// The world's KJAC surface over the surface golden test's fixture tiles: with the runways
/// and the pavement bake, as the app builds it, or with the runways alone.
fn surface(pavement: bool) -> SurfaceSnapshot {
    let mut out = bare();
    let airport = find_airport("KJAC").unwrap();
    if pavement {
        out.set_airport(&airport).unwrap();
        assert!(out.has_pavement());
    } else {
        out.set_runways(&airport.runways).unwrap();
    }
    tiles(out)
}

/// A surface with the geoid and nothing else.
fn bare() -> SurfaceSnapshot {
    let geoid = Geoid::parse_pgm(&fs::read(world().join("../../public/assets/geoid-egm96-15.pgm")).unwrap());
    SurfaceSnapshot::new(Arc::new(geoid.unwrap()))
}

/// `out` with the fixture's KJAC tiles.
fn tiles(mut out: SurfaceSnapshot) -> SurfaceSnapshot {
    let manifest: Value =
        serde_json::from_slice(&fs::read(world().join("tests/fixtures/manifest.json")).unwrap()).unwrap();
    let region = manifest["regions"].as_array().unwrap().iter().find(|r| r["icao"] == "KJAC").unwrap();
    for key in region["keys"].as_array().unwrap() {
        let name = key.as_str().unwrap();
        let parts: Vec<u32> = name.split('/').map(|x| x.parse().unwrap()).collect();
        let key = TileKey::new(parts[0] as u8, parts[1], parts[2]).unwrap();
        let bytes = fs::read(world().join(format!("tests/fixtures/tiles/{name}.png"))).unwrap();
        out.insert_tile(Arc::new(TerrainTile::from_png(key, &bytes).unwrap())).unwrap();
    }
    out
}

/// Local metres east and north of the bake's origin, and back to radians.
struct Chart {
    origin: Point,
    metres: [f64; 2],
}

impl Chart {
    fn local(&self, lat: f64, lon: f64) -> Point {
        [(lon - self.origin[1]) * self.metres[1], (lat - self.origin[0]) * self.metres[0]]
    }

    fn geodetic(&self, p: Point) -> Point {
        [self.origin[0] + p[1] / self.metres[0], self.origin[1] + p[0] / self.metres[1]]
    }
}

/// One bake feature: its material and inference, and its corridor (centreline, width) or
/// polygon rings, in local metres.
struct Feature {
    material: GroundMaterial,
    inferred: bool,
    corridor: Option<(Vec<Point>, f64)>,
    rings: Vec<Vec<Point>>,
}

fn bake(chart: &mut Option<Chart>) -> Vec<Feature> {
    let data: Value =
        serde_json::from_slice(&fs::read(world().join("data/pavement/KJAC/pavement.json")).unwrap()).unwrap();
    let origin = [data["origin"][0].as_f64().unwrap() * DEG, data["origin"][1].as_f64().unwrap() * DEG];
    let c = Chart { origin, metres: metres_per_radian(origin[0]) };
    let points = |v: &Value| -> Vec<Point> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|p| c.local(p[0].as_f64().unwrap() * DEG, p[1].as_f64().unwrap() * DEG))
            .collect()
    };
    let features = data["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let material = match f["material"]["name"].as_str().unwrap() {
                "asphalt" => GroundMaterial::Asphalt,
                "concrete" => GroundMaterial::Concrete,
                other => panic!("bake material {other}"),
            };
            let g = &f["geometry"];
            let (corridor, rings) = match g["kind"].as_str().unwrap() {
                "corridor" => (Some((points(&g["points"]), g["width_m"].as_f64().unwrap())), Vec::new()),
                "polygon" => (None, g["rings"].as_array().unwrap().iter().map(points).collect()),
                other => panic!("bake geometry {other}"),
            };
            Feature { material, inferred: f["material"]["inferred"].as_bool().unwrap(), corridor, rings }
        })
        .collect();
    *chart = Some(c);
    features
}

fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    let t = (((p[0] - a[0]) * x + (p[1] - a[1]) * y) / (x * x + y * y)).clamp(0.0, 1.0);
    (p[0] - a[0] - t * x).hypot(p[1] - a[1] - t * y)
}

fn inside(p: Point, ring: &[Point]) -> bool {
    let mut yes = false;
    for e in ring.windows(2) {
        let (a, b) = (e[0], e[1]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) {
            yes = !yes;
        }
    }
    yes
}

/// The distance from `p` to the feature's edge, negative inside it.
fn edge(feature: &Feature, p: Point) -> f64 {
    if let Some((line, width)) = &feature.corridor {
        let d = line.windows(2).map(|e| segment_distance(p, e[0], e[1])).fold(f64::INFINITY, f64::min);
        return d - width / 2.0;
    }
    let d = feature
        .rings
        .iter()
        .flat_map(|r| r.windows(2))
        .map(|e| segment_distance(p, e[0], e[1]))
        .fold(f64::INFINITY, f64::min);
    let paved = inside(p, &feature.rings[0]) && !feature.rings[1..].iter().any(|r| inside(p, r));
    if paved { -d } else { d }
}

/// A runway's strip in local metres: threshold, unit direction, length and half width.
struct Strip {
    start: Point,
    along: Point,
    length: f64,
    half: f64,
}

impl Strip {
    fn new(chart: &Chart, r: &Runway) -> Self {
        let start = chart.local(r.lat, r.lon);
        let end = chart.local(r.end_lat, r.end_lon);
        let length = (end[0] - start[0]).hypot(end[1] - start[1]);
        let along = [(end[0] - start[0]) / length, (end[1] - start[1]) / length];
        Self { start, along, length, half: r.width / 2.0 }
    }

    fn at(&self, s: f64, across: f64) -> Point {
        [
            self.start[0] + s * self.along[0] + across * self.along[1],
            self.start[1] + s * self.along[1] - across * self.along[0],
        ]
    }

    /// Along and across (unsigned) the strip.
    fn place(&self, p: Point) -> (f64, f64) {
        let d = [p[0] - self.start[0], p[1] - self.start[1]];
        (d[0] * self.along[0] + d[1] * self.along[1], (d[0] * self.along[1] - d[1] * self.along[0]).abs())
    }
}

/// Points every `step` metres along a polyline.
fn along(line: &[Point], step: f64) -> Vec<Point> {
    let mut out = Vec::new();
    let mut carried = 0.0;
    for e in line.windows(2) {
        let (a, b) = (e[0], e[1]);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut s = carried;
        while s <= length {
            out.push([a[0] + (b[0] - a[0]) * s / length, a[1] + (b[1] - a[1]) * s / length]);
            s += step;
        }
        carried = s - length;
    }
    out
}

#[derive(Default, Debug)]
struct Tally {
    queries: usize,
    disagreements: Vec<String>,
}

struct Gate<'a> {
    paved: &'a SurfaceSnapshot,
    profile: &'a GroundHandlingDefinition,
    chart: &'a Chart,
    tally: [(&'static str, Tally); 5],
}

impl Gate<'_> {
    /// One query: resident, resolved, the expected material, and an inferred material's
    /// canonical friction without identity (an explicit one with its identity).
    fn check(&mut self, kind: usize, p: Point, expected: GroundMaterial) -> TerrainSample {
        let [lat, lon] = self.chart.geodetic(p);
        let sample = self.paved.sample(lat, lon);
        let detail = self.paved.contact_material(lat, lon);
        let t = &mut self.tally[kind].1;
        t.queries += 1;
        let mut fail = |why: String| t.disagreements.push(format!("{p:.1?}: {why}"));
        if sample.quality == TerrainQuality::Stale {
            fail("stale".into());
        }
        match material::resolve(&sample, detail.as_ref(), self.profile) {
            Err(e) => fail(format!("{e:?}")),
            Ok(m) => {
                if m.material != expected {
                    fail(format!("{:?}, expected {expected:?}", m.material));
                }
                let canonical = match sample.surface {
                    TerrainSurface::Asphalt => 0.78,
                    TerrainSurface::Grass => 0.42,
                    TerrainSurface::Water => 0.08,
                };
                if m.inferred && (m.explicit_identity.is_some() || m.static_friction != canonical) {
                    fail(format!("inferred with {:?} at {}", m.explicit_identity, m.static_friction));
                }
                if !m.inferred && m.explicit_identity.is_none() {
                    fail("explicit without identity".into());
                }
            }
        }
        sample
    }
}

#[test]
fn kjac_queries_resolve_to_their_sources_materials() {
    let profile = ground_profile();
    let paved = surface(true);
    let runways_only = surface(false);
    let mut chart = None;
    let features = bake(&mut chart);
    let chart = chart.unwrap();
    let airport = find_airport("KJAC").unwrap();
    let strips: Vec<Strip> = airport.runways.iter().map(|r| Strip::new(&chart, r)).collect();
    let mut gate = Gate {
        paved: &paved,
        profile: &profile,
        chart: &chart,
        tally: [
            ("runway", Tally::default()),
            ("taxiway", Tally::default()),
            ("apron", Tally::default()),
            ("intersection", Tally::default()),
            ("outside", Tally::default()),
        ],
    };
    let mut tagged = Vec::new();
    for strip in &strips {
        let mut s = 0.0;
        while s <= strip.length {
            for across in [0.0, strip.half - 1.0, 1.0 - strip.half] {
                gate.check(0, strip.at(s, across), GroundMaterial::Asphalt);
            }
            s += 25.0;
        }
    }
    for feature in &features {
        if let Some((line, _)) = &feature.corridor {
            for p in along(line, 5.0) {
                let on_runway = strips.iter().any(|r| {
                    let (s, across) = r.place(p);
                    s > 1.0 && s < r.length - 1.0 && across < r.half - 1.0
                });
                if on_runway {
                    let sample = gate.check(3, p, GroundMaterial::Asphalt);
                    let [lat, lon] = chart.geodetic(p);
                    let alone = runways_only.sample(lat, lon);
                    let same = sample.height_ellipsoid.to_bits() == alone.height_ellipsoid.to_bits()
                        && sample.height_msl.to_bits() == alone.height_msl.to_bits()
                        && sample.normal.map(f64::to_bits) == alone.normal.map(f64::to_bits)
                        && sample.surface == alone.surface
                        && sample.friction.to_bits() == alone.friction.to_bits();
                    if !same {
                        gate.tally[3].1.disagreements.push(format!("{p:.1?}: differs from the runway alone"));
                    }
                } else {
                    gate.check(1, p, feature.material);
                }
                if !feature.inferred {
                    let [lat, lon] = chart.geodetic(p);
                    tagged.push(paved.contact_material(lat, lon).is_some_and(|d| !d.inferred));
                }
            }
        } else {
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for p in &feature.rings[0] {
                for i in 0..2 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
            let mut y = lo[1];
            while y <= hi[1] {
                let mut x = lo[0];
                while x <= hi[0] {
                    if edge(feature, [x, y]) < -1.0 {
                        gate.check(2, [x, y], feature.material);
                    }
                    x += 5.0;
                }
                y += 5.0;
            }
        }
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    let extent = features
        .iter()
        .flat_map(|f| f.corridor.iter().flat_map(|(l, _)| l.iter()).chain(f.rings.iter().flatten()))
        .copied()
        .chain(strips.iter().flat_map(|r| [r.at(0.0, 0.0), r.at(r.length, 0.0)]))
        .collect::<Vec<_>>();
    for p in extent {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i] - 300.0);
            hi[i] = hi[i].max(p[i] + 300.0);
        }
    }
    let mut y = lo[1];
    while y <= hi[1] {
        let mut x = lo[0];
        while x <= hi[0] {
            let p = [x, y];
            let clear_of_runways = strips.iter().all(|r| {
                let (s, across) = r.place(p);
                s < -65.0 || s > r.length + 65.0 || across > r.half + 65.0
            });
            if clear_of_runways && features.iter().all(|f| edge(f, p) > 2.0) {
                gate.check(4, p, GroundMaterial::Grass);
            }
            x += 25.0;
        }
        y += 25.0;
    }
    for (kind, t) in &gate.tally {
        eprintln!(
            "KJAC {kind}: {} queries, {} disagreements{}",
            t.queries,
            t.disagreements.len(),
            t.disagreements.iter().take(5).map(|d| format!("; {d}")).collect::<String>()
        );
    }
    eprintln!(
        "KJAC taxiway points with an OSM surface tag: {}, resolved explicit: {}",
        tagged.len(),
        tagged.iter().filter(|&&e| e).count()
    );
    assert!(gate.tally.iter().all(|(_, t)| t.queries > 0 && t.disagreements.is_empty()));
}

/// The gate's own query points: runway strips every 25 m, taxiway centrelines every 5 m, the
/// apron grids and the outside grid, built as `kjac_queries_resolve_to_their_sources_materials`
/// builds them.
fn query_points(features: &[Feature], strips: &[Strip]) -> Vec<Point> {
    let mut out = Vec::new();
    for strip in strips {
        let mut s = 0.0;
        while s <= strip.length {
            for across in [0.0, strip.half - 1.0, 1.0 - strip.half] {
                out.push(strip.at(s, across));
            }
            s += 25.0;
        }
    }
    for feature in features {
        if let Some((line, _)) = &feature.corridor {
            out.extend(along(line, 5.0));
        } else {
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for p in &feature.rings[0] {
                for i in 0..2 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
            let mut y = lo[1];
            while y <= hi[1] {
                let mut x = lo[0];
                while x <= hi[0] {
                    if edge(feature, [x, y]) < -1.0 {
                        out.push([x, y]);
                    }
                    x += 5.0;
                }
                y += 5.0;
            }
        }
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    let extent = features
        .iter()
        .flat_map(|f| f.corridor.iter().flat_map(|(l, _)| l.iter()).chain(f.rings.iter().flatten()))
        .copied()
        .chain(strips.iter().flat_map(|r| [r.at(0.0, 0.0), r.at(r.length, 0.0)]))
        .collect::<Vec<_>>();
    for p in extent {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i] - 300.0);
            hi[i] = hi[i].max(p[i] + 300.0);
        }
    }
    let mut y = lo[1];
    while y <= hi[1] {
        let mut x = lo[0];
        while x <= hi[0] {
            let p = [x, y];
            let clear_of_runways = strips.iter().all(|r| {
                let (s, across) = r.place(p);
                s < -65.0 || s > r.length + 65.0 || across > r.half + 65.0
            });
            if clear_of_runways && features.iter().all(|f| edge(f, p) > 2.0) {
                out.push(p);
            }
            x += 25.0;
        }
        y += 25.0;
    }
    out
}

/// The world's explicit materials (docs/design/m7-world-materials.md, checks 1 and 4): at the
/// gate's query points, the world answers an explicit material exactly where every bake
/// feature paving the point is tagged with one material and no runway paves it, with one
/// identity for each material; and the surface's samples, readiness, replay identities and
/// patch hash, printed as a digest, are what they were before the world answered.
#[test]
fn kjac_tagged_taxiways_answer_explicit_materials() {
    use sha2::{Digest, Sha256};
    use std::collections::{BTreeMap, BTreeSet};
    let paved = surface(true);
    let mut chart = None;
    let features = bake(&mut chart);
    let chart = chart.unwrap();
    let airport = find_airport("KJAC").unwrap();
    let strips: Vec<Strip> = airport.runways.iter().map(|r| Strip::new(&chart, r)).collect();
    let points = query_points(&features, &strips);
    let mut digest = Sha256::new();
    digest.update(paved.patch_hash().as_bytes());
    let (mut explicit, mut inferred, mut skipped) = (0, 0, 0);
    let mut identities: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut disagreements = Vec::new();
    for &p in &points {
        let [lat, lon] = chart.geodetic(p);
        let s = paved.sample(lat, lon);
        for v in [s.height_ellipsoid, s.height_msl, s.friction].into_iter().chain(s.normal) {
            digest.update(v.to_bits().to_le_bytes());
        }
        digest.update(format!("{:?} {:?} {} {}", s.surface, s.quality, s.tile_key, s.patch_hash).as_bytes());
        digest.update([u8::from(paved.ready(lat, lon))]);
        digest.update(paved.replay_identity(lat, lon).unwrap_or_default().as_bytes());
        let answer = paved.contact_material(lat, lon);
        let placed: Vec<(f64, f64, &Strip)> = strips
            .iter()
            .map(|r| {
                let (s, across) = r.place(p);
                (s, across, r)
            })
            .collect();
        let near_runway = placed.iter().any(|&(s, across, r)| {
            let outside = (-45.0 - s).max(s - r.length - 45.0).max(across - r.half);
            outside.abs() <= 2.0
        });
        let on_runway =
            placed.iter().any(|&(s, across, r)| s >= -45.0 && s <= r.length + 45.0 && across <= r.half);
        let edges: Vec<(f64, &Feature)> = features.iter().map(|f| (edge(f, p), f)).collect();
        if near_runway || edges.iter().any(|(d, _)| d.abs() <= 0.5) {
            skipped += 1;
            continue;
        }
        let paving: Vec<&Feature> = edges.iter().filter(|(d, _)| *d < 0.0).map(|(_, f)| *f).collect();
        let expected = match paving.first() {
            Some(first)
                if !on_runway && paving.iter().all(|f| !f.inferred && f.material == first.material) =>
            {
                Some(first.material)
            }
            _ => None,
        };
        match (&answer, expected) {
            (None, None) => inferred += 1,
            (Some(a), Some(m))
                if a.material == m
                    && !a.inferred
                    && a.content_identity.len() == 64
                    && a.content_identity
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) =>
            {
                explicit += 1;
                identities.entry(format!("{m:?}")).or_default().insert(a.content_identity.clone());
            }
            _ => disagreements.push(format!("{p:.1?}: {answer:?}, expected {expected:?}")),
        }
    }
    let all: BTreeSet<&String> = identities.values().flatten().collect();
    eprintln!(
        "KJAC world materials: {} points, {explicit} explicit, {inferred} inferred, {skipped} skipped, \
         {} disagreements{}; identities {identities:?}",
        points.len(),
        disagreements.len(),
        disagreements.iter().take(5).map(|d| format!("; {d}")).collect::<String>()
    );
    eprintln!("KJAC surface digest: {:x}", digest.finalize());
    assert!(disagreements.is_empty());
    assert!(explicit > 0, "no tagged taxiway point answered");
    assert!(identities.values().all(|ids| ids.len() == 1) && all.len() == identities.len());
}

// The real-terrain measurement (m7-solver-convergence.md, "Real terrain under the gear"): what
// the solver-convergence note's candidate (c), one canonical plane under the CG for every
// tire's rows, costs on KJAC's surface, beside today's binding, which takes each wheel's rows
// on the canonical plane under that wheel. A measurement, not a gate: it prints and asserts
// only its own geometry.

/// The trainer standing: its CG's height over the canonical plane under it, and each wheel
/// center's offset from the CG (nose, left main, right main) along the plane's forward, right
/// and down, the centers as the binding takes them.
#[derive(Debug)]
struct Stance {
    cg_height: f64,
    offsets: [Vec3; 3],
}

/// The stance after 15 s braked at idle with 144 kg of fuel on the harness's level plane: the
/// static hold's run-up before its throttle ramps.
fn stance() -> Stance {
    let mut taxi = Taxi::new(0.0, 144.0, [0.0; 2]).unwrap();
    let mut controls = neutral_controls();
    controls.brake_left = 1.0;
    controls.brake_right = 1.0;
    controls.throttle = IDLE;
    for _ in 0..15 * 120 {
        taxi.tick(&controls).unwrap();
    }
    let s = taxi.state;
    let at = from_ecef(s.position_ecef);
    let sample = taxi.env.terrain.sample(at.lat, at.lon);
    let n = unit(sample.normal);
    let plane = to_ecef(at.lat, at.lon, sample.height_ellipsoid);
    let nose = rotate(s.attitude, [1.0, 0.0, 0.0]);
    let forward = unit(sub(nose, scale(n, dot(nose, n))));
    let right = cross(scale(n, -1.0), forward);
    let body = mass_properties(&taxi.aircraft, taxi.legacy.fuel);
    let mut offsets = [[f64::NAN; 3]; 3];
    Assembly::from_gear(
        s.attitude,
        &body,
        &taxi.aircraft.gear,
        taxi.profile.steering.as_ref(),
        s.caster_angle,
        |g, center| {
            let i = taxi.aircraft.gear.iter().position(|x| x.id == g.id).unwrap();
            let d = rotate(s.attitude, center);
            offsets[i] = [dot(d, forward), dot(d, right), -dot(d, n)];
            Ok(None)
        },
    )
    .unwrap();
    let stance = Stance { cg_height: dot(n, sub(s.position_ecef, plane)), offsets };
    eprintln!(
        "stance: CG {:.4} m over the plane, pitch {:.4} deg, roll {:.4} deg, caster {:.4} deg; wheel centers \
         over the plane {:.4?} m, radii {:?} m; offsets (forward, right, down) {:.4?} m",
        stance.cg_height,
        dot(nose, n).asin() / DEG,
        dot(rotate(s.attitude, [0.0, 1.0, 0.0]), n).asin() / DEG,
        s.caster_angle / DEG,
        stance.offsets.map(|o| stance.cg_height - o[2]),
        taxi.aircraft.gear.iter().map(|g| g.radius).collect::<Vec<_>>(),
        stance.offsets,
    );
    stance
}

/// What (c) and today's binding take under the stance at one placement and heading.
#[derive(Clone, Copy, Debug)]
struct Pose {
    /// Each wheel's angle between the CG's canonical normal and its own, rad.
    angle: [f64; 3],
    /// Each wheel's height above the CG's plane, as (c) takes it, less its height above its
    /// own plane, as today's binding takes it, m.
    moved: [f64; 3],
    /// Today's binding: the angle between the mains' own canonical normals, rad.
    mains: f64,
    /// No sample held fallback data.
    resolved: bool,
}

fn between(a: Vec3, b: Vec3) -> f64 {
    hypot(&cross(a, b)).atan2(dot(a, b))
}

/// The stance with its CG over `lat`, `lon` (on the ellipsoid's normal there, at the stance's
/// height over the canonical plane sampled there), at each of 24 headings, every 15 degrees
/// from true north.
fn poses(terrain: &dyn TerrainSampler, stance: &Stance, lat: f64, lon: f64) -> [Pose; 24] {
    let sample = terrain.sample(lat, lon);
    let resolved = sample.quality != TerrainQuality::Stale;
    let n = unit(sample.normal);
    let plane = to_ecef(lat, lon, sample.height_ellipsoid);
    let [north, _, down] = ned_basis(lat, lon);
    let cg = sub(plane, scale(down, stance.cg_height / -dot(n, down)));
    let cg_height = dot(n, sub(cg, plane));
    let level = unit(sub(north, scale(n, dot(north, n))));
    let beside = cross(scale(n, -1.0), level);
    std::array::from_fn(|h| {
        let (sin, cos) = (15.0 * h as f64 * DEG).sin_cos();
        let forward = add(scale(level, cos), scale(beside, sin));
        let right = cross(scale(n, -1.0), forward);
        let mut pose = Pose { angle: [0.0; 3], moved: [0.0; 3], mains: 0.0, resolved };
        let mut normals = [[0.0; 3]; 3];
        for (i, o) in stance.offsets.iter().enumerate() {
            let offset = add(add(scale(forward, o[0]), scale(right, o[1])), scale(n, -o[2]));
            let center = add(cg, offset);
            let at = from_ecef(center);
            let own = terrain.sample(at.lat, at.lon);
            pose.resolved &= own.quality != TerrainQuality::Stale;
            let up = unit(own.normal);
            let point = to_ecef(at.lat, at.lon, own.height_ellipsoid);
            pose.angle[i] = between(n, up);
            pose.moved[i] = cg_height + dot(n, offset) - dot(up, sub(center, point));
            normals[i] = up;
        }
        pose.mains = between(normals[1], normals[2]);
        pose
    })
}

/// The stance, its geometry checked on the harness's own sloped world, whose normal is the
/// origin's everywhere: every angle is zero, every wheel moves by the planes' offset alone
/// (under a micrometer this close to the origin), and every wheel center stands within its
/// tire's radius of the plane.
fn checked_stance() -> Stance {
    let stance = stance();
    let radii = [0.23, 0.3, 0.3];
    for (o, r) in stance.offsets.iter().zip(radii) {
        let height = stance.cg_height - o[2];
        assert!(height > r - 0.1 && height < r, "a wheel center {height} m over the plane");
    }
    let world = AnalyticTerrain::sloped(40.0 * DEG, -75.0 * DEG, 0.0, 0.03, -0.02);
    for (lat, lon) in [(40.0, -75.0), (40.00001, -74.99998), (39.99997, -75.00002)] {
        for pose in poses(&world, &stance, lat * DEG, lon * DEG) {
            assert!(pose.resolved);
            assert!(pose.angle.iter().chain([&pose.mains]).all(|&a| a < 1e-12), "{pose:?}");
            assert!(pose.moved.iter().all(|m| m.abs() < 1e-6), "{pose:?}");
        }
    }
    stance
}

/// The placements' categories.
const CATEGORIES: [&str; 6] =
    ["runway centerline", "runway edges", "taxiway centerlines", "aprons", "grass 10 m", "grass 30 m"];

/// The distance from `p` to the nearest paved edge, the runways' and every feature's, negative
/// on pavement.
fn paved(features: &[Feature], strips: &[Strip], p: Point) -> f64 {
    let runways = strips.iter().map(|r| {
        let (s, across) = r.place(p);
        let outside = (-s).max(s - r.length).max(0.0).hypot((across - r.half).max(0.0));
        if outside > 0.0 { outside } else { -s.min(r.length - s).min(r.half - across) }
    });
    features.iter().map(|f| edge(f, p)).chain(runways).fold(f64::INFINITY, f64::min)
}

/// Every placement, with its category, every 5 m: the runway's centerline and 1 m inside its
/// edges; the taxiways' centerlines off the runway; a 5 m grid more than 1 m inside each apron;
/// and lines 10 and 30 m outside every paved edge, kept where the nearest paved edge is within
/// 0.5 m of that, one to a square meter.
fn placements(features: &[Feature], strips: &[Strip]) -> Vec<(usize, Point)> {
    let mut out = Vec::new();
    let mut beside = Vec::new();
    for strip in strips {
        let mut s = 0.0;
        while s <= strip.length {
            out.push((0, strip.at(s, 0.0)));
            out.push((1, strip.at(s, strip.half - 1.0)));
            out.push((1, strip.at(s, 1.0 - strip.half)));
            for d in [10.0, 30.0] {
                beside.push((d, strip.at(s, strip.half + d)));
                beside.push((d, strip.at(s, -strip.half - d)));
            }
            s += 5.0;
        }
    }
    let on_runway = |p: Point| {
        strips.iter().any(|r| {
            let (s, across) = r.place(p);
            s > 1.0 && s < r.length - 1.0 && across < r.half - 1.0
        })
    };
    for feature in features {
        let mut edges = Vec::new();
        if let Some((line, width)) = &feature.corridor {
            out.extend(along(line, 5.0).into_iter().filter(|&p| !on_runway(p)).map(|p| (2, p)));
            edges.extend(line.windows(2).map(|e| (e[0], e[1], width / 2.0)));
        } else {
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for p in &feature.rings[0] {
                for i in 0..2 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
            let mut y = lo[1];
            while y <= hi[1] {
                let mut x = lo[0];
                while x <= hi[0] {
                    if edge(feature, [x, y]) < -1.0 {
                        out.push((3, [x, y]));
                    }
                    x += 5.0;
                }
                y += 5.0;
            }
        }
        edges.extend(feature.rings.iter().flat_map(|r| r.windows(2)).map(|e| (e[0], e[1], 0.0)));
        for (a, b, half) in edges {
            let length = (b[0] - a[0]).hypot(b[1] - a[1]);
            if length == 0.0 {
                continue;
            }
            let t = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
            let mut s = 0.0;
            while s <= length {
                for d in [10.0, 30.0] {
                    for side in [1.0, -1.0] {
                        let reach = side * (half + d);
                        beside.push((d, [a[0] + t[0] * s + reach * t[1], a[1] + t[1] * s - reach * t[0]]));
                    }
                }
                s += 5.0;
            }
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for (d, p) in beside {
        if (paved(features, strips, p) - d).abs() <= 0.5
            && seen.insert((d as i64, p[0].round() as i64, p[1].round() as i64))
        {
            out.push((if d == 10.0 { 4 } else { 5 }, p));
        }
    }
    out
}

/// Every placement's poses on `terrain`, over the machine's threads.
fn measure(
    terrain: &SurfaceSnapshot,
    chart: &Chart,
    stance: &Stance,
    at: &[(usize, Point)],
) -> Vec<[Pose; 24]> {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    std::thread::scope(|scope| {
        let parts: Vec<_> = at
            .chunks(at.len().div_ceil(threads).max(1))
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|&(_, p)| {
                            let [lat, lon] = chart.geodetic(p);
                            poses(terrain, stance, lat, lon)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
    })
}

/// A number read from a pose for a wheel.
type Metric = dyn Fn(&Pose, usize) -> f64;

/// One sample: its placement, heading and wheel (3 for the mains' pair), and its value.
type Sampled = (usize, usize, usize, f64);

/// The median, the 99th percentile (nearest rank) and the largest sample.
fn spread(mut values: Vec<Sampled>) -> Option<(f64, f64, Sampled)> {
    values.sort_by(|a, b| a.3.total_cmp(&b.3));
    let rank = |q: f64| values[((q * values.len() as f64).ceil() as usize).max(1) - 1].3;
    Some((rank(0.5), rank(0.99), *values.last()?))
}

#[test]
#[ignore = "the real-terrain measurement's geometry, without KJAC; by hand"]
fn under_the_gear_geometry_on_the_harness_world() {
    checked_stance();
}

#[test]
#[ignore = "the real-terrain measurement, run once; by hand, in release"]
fn under_the_gear_on_kjac() {
    let stance = checked_stance();
    let mut chart = None;
    let features = bake(&mut chart);
    let chart = chart.unwrap();
    let airport = find_airport("KJAC").unwrap();
    let strips: Vec<Strip> = airport.runways.iter().map(|r| Strip::new(&chart, r)).collect();
    let at = placements(&features, &strips);
    let world = surface(true);
    // The world as the app builds it; then, for attribution, the runway's patch without the
    // pavement bake, and the DEM alone.
    let layers = [&world, &surface(false), &tiles(bare())].map(|layer| measure(layer, &chart, &stance, &at));
    let kept: Vec<bool> =
        (0..at.len()).map(|i| layers.iter().all(|l| l[i].iter().all(|p| p.resolved))).collect();
    let where_ = |(i, h, w, _): Sampled| {
        let p = at[i].1;
        let [lat, lon] = chart.geodetic(p);
        let sample = world.sample(lat, lon);
        let runway = strips.iter().map(|r| r.place(p)).map(|(s, a)| format!(" runway ({s:.1}, {a:.1})"));
        format!(
            "at ({:.1}, {:.1}) heading {} {}, {:.1} m from pavement,{} {:?} {}",
            p[0],
            p[1],
            15 * h,
            ["nose", "left", "right", "mains"][w],
            paved(&features, &strips, p),
            runway.collect::<String>(),
            sample.quality,
            sample.tile_key
        )
    };
    let samples = |layer: usize, category: usize, wheels: &[usize], value: &Metric| {
        let mut out = Vec::new();
        for (i, poses) in layers[layer].iter().enumerate() {
            if at[i].0 == category && kept[i] {
                for (h, pose) in poses.iter().enumerate() {
                    out.extend(wheels.iter().map(|&w| (i, h, w, value(pose, w))));
                }
            }
        }
        out
    };
    let angle = |p: &Pose, w: usize| p.angle[w];
    let moved = |p: &Pose, w: usize| p.moved[w].abs();
    let mains = |p: &Pose, _: usize| p.mains;
    let relative = |p: &Pose, _: usize| (p.moved[1] - p.moved[2]).abs();
    eprintln!(
        "KJAC under the gear: {} placements, {} dropped for held fallback data, 24 headings",
        at.len(),
        kept.iter().filter(|&&k| !k).count()
    );
    for (category, name) in CATEGORIES.iter().enumerate() {
        let count = (0..at.len()).filter(|&i| at[i].0 == category && kept[i]).count();
        eprintln!("\n{name}: {count} placements");
        let metrics: [(&str, &Metric, f64); 2] = [("angle (rad)", &angle, 0.04), ("|d| (m)", &moved, 0.010)];
        for (label, value, mark) in metrics {
            for (wheels, which) in [(&[0][..], "nose"), (&[1, 2][..], "mains")] {
                let all = samples(0, category, wheels, value);
                let over = all.iter().filter(|s| s.3 > mark).count();
                if let Some((median, p99, max)) = spread(all) {
                    eprintln!(
                        "  {label} {which}: median {median:.3e}, p99 {p99:.3e}, max {:.3e} {}; over {mark}: {over}",
                        max.3,
                        where_(max)
                    );
                }
            }
            // Attribution: the samples over the mark, or, if none, the top 1%; each to the DEM's
            // own relief where the DEM alone gives at least half the world's value, else to the
            // runway's patch where the runway alone does, else to the pavement bake.
            let all = samples(0, category, &[0, 1, 2], value);
            let Some((_, p99, _)) = spread(all.clone()) else { continue };
            let over = all.iter().any(|s| s.3 > mark);
            let chosen: Vec<_> = all.iter().filter(|s| if over { s.3 > mark } else { s.3 >= p99 }).collect();
            let mut shares = [0usize; 3];
            for &&(i, h, w, v) in &chosen {
                let runway = value(&layers[1][i][h], w);
                let dem = value(&layers[2][i][h], w);
                shares[if dem >= 0.5 * v {
                    0
                } else if runway >= 0.5 * v {
                    1
                } else {
                    2
                }] += 1;
            }
            eprintln!(
                "  {label} attribution of {} samples {}: DEM {}, runway {}, pavement {}",
                chosen.len(),
                if over { "over the mark" } else { "at or above p99" },
                shares[0],
                shares[1],
                shares[2]
            );
        }
        let today: [(&str, &Metric); 2] = [
            ("today: the mains' angle (rad)", &mains),
            ("(c) against today: |d_left - d_right| (m)", &relative),
        ];
        for (label, value) in today {
            if let Some((median, p99, max)) = spread(samples(0, category, &[3], value)) {
                eprintln!("  {label}: median {median:.3e}, p99 {p99:.3e}, max {:.3e} {}", max.3, where_(max));
            }
        }
        for (layer, surface) in [(1, "runway alone"), (2, "DEM alone")] {
            let largest = |value: &Metric| {
                samples(layer, category, &[0, 1, 2], value).into_iter().map(|s| s.3).fold(0.0, f64::max)
            };
            eprintln!(
                "  {surface}: largest angle {:.3e} rad, largest |d| {:.3e} m",
                largest(&angle),
                largest(&moved)
            );
        }
    }
}

/// After the measurement's one run, its largest moves taken apart (not a second measurement):
/// at each named placement, heading and wheel, the move `d` against the CG's plane's slope
/// (its normal's, a central difference over 16 m) and the surface's own rise from the CG's
/// ground point to the wheel's; the surface's slope over 1 m and the geoid's over 100 m; and
/// the heights 4 and 8 m either side.
#[test]
#[ignore = "the real-terrain measurement's diagnosis, after its run; by hand, in release"]
fn under_the_gear_diagnosis() {
    let stance = checked_stance();
    let mut chart = None;
    let features = bake(&mut chart);
    let chart = chart.unwrap();
    let airport = find_airport("KJAC").unwrap();
    let strips: Vec<Strip> = airport.runways.iter().map(|r| Strip::new(&chart, r)).collect();
    let world = surface(true);
    let shifted = |p: Point, axis: Point, k: f64| [p[0] + k * axis[0], p[1] + k * axis[1]];
    let height = |p: Point| {
        let [lat, lon] = chart.geodetic(p);
        world.sample(lat, lon).height_ellipsoid
    };
    let geoid = |p: Point| {
        let [lat, lon] = chart.geodetic(p);
        world.geoid(lat, lon)
    };
    // The aprons' samples by the CG's depth inside its paved feature (`paved`: the depth inside
    // the feature it is deepest in, so a lower bound on its distance from the grass): how many
    // move over 10 mm, and the largest move.
    let aprons: Vec<_> = placements(&features, &strips).into_iter().filter(|&(c, _)| c == 3).collect();
    let bounds = [2.5, 5.0, 10.0, 20.0];
    let mut bins = [(0usize, 0usize, 0.0f64); 5];
    for (&(_, p), poses) in aprons.iter().zip(measure(&world, &chart, &stance, &aprons)) {
        let depth = -paved(&features, &strips, p);
        let bin = &mut bins[bounds.iter().take_while(|&&b| depth >= b).count()];
        for m in poses.iter().flat_map(|pose| pose.moved) {
            *bin = (bin.0 + 1, bin.1 + usize::from(m.abs() > 0.010), bin.2.max(m.abs()));
        }
    }
    eprintln!(
        "aprons by depth inside (under 2.5, 5, 10, 20 m, and beyond): (samples, over 10 mm, largest |d| m) {bins:.4?}"
    );
    // Today's offset between the mains along the runway's centerline: each placement's
    // largest over the headings, every 100 m.
    let centerline: Vec<_> = placements(&features, &strips).into_iter().filter(|&(c, _)| c == 0).collect();
    let largest: Vec<(f64, f64)> = centerline
        .iter()
        .zip(measure(&world, &chart, &stance, &centerline))
        .map(|(&(_, p), poses)| {
            (
                strips[0].place(p).0,
                poses.iter().map(|pose| (pose.moved[1] - pose.moved[2]).abs()).fold(0.0, f64::max),
            )
        })
        .collect();
    let mut all: Vec<f64> = measure(&world, &chart, &stance, &centerline)
        .iter()
        .flat_map(|poses| poses.map(|pose| (pose.moved[1] - pose.moved[2]).abs()))
        .collect();
    all.sort_by(f64::total_cmp);
    eprintln!(
        "runway centerline: {} samples of today's |d_left - d_right|, the median {:.2} um, at ranks 25%, 50%, 75%: {:.2?} um",
        all.len(),
        all[all.len().div_ceil(2) - 1] * 1e6,
        [0.25, 0.5, 0.75].map(|q| all[(q * all.len() as f64) as usize] * 1e6)
    );
    let [lat, lon] = chart.geodetic(strips[0].at(1000.0, 0.0));
    eprintln!(
        "runway centerline, 1000 m from the south threshold: d_left - d_right at headings 0, 15, .. 345 (um) {:.1?}",
        poses(&world, &stance, lat, lon).map(|pose| (pose.moved[1] - pose.moved[2]) * 1e6)
    );
    let largest: Vec<_> = largest.into_iter().filter(|(s, _)| s.rem_euclid(100.0) < 2.5).collect();
    eprintln!(
        "runway centerline: (meters from the south threshold, today's largest |d_left - d_right| um) {:.1?}",
        largest.iter().map(|&(s, d)| (s, d * 1e6)).collect::<Vec<_>>()
    );
    let midway = strips[0].at(strips[0].length / 2.0, 0.0);
    let [lat, lon] = chart.geodetic(midway);
    eprintln!(
        "runway centerline, midway: d_left - d_right at headings 0, 15, .. 345 (um) {:.1?}",
        poses(&world, &stance, lat, lon).map(|pose| (pose.moved[1] - pose.moved[2]) * 1e6)
    );
    for (name, p, heading, wheel) in [
        ("aprons, the largest |d|", [-143.5, -890.5], 90, 0),
        ("grass 10 m, the largest |d|", [-157.7, -896.7], 270, 0),
        ("grass 30 m, the largest |d|", [144.0, -67.4], 270, 0),
        ("runway centerline, midway", midway, 90, 0),
        ("runway centerline, the largest angle", [297.7, 908.7], 15, 0),
    ] {
        let [lat, lon] = chart.geodetic(p);
        let pose = poses(&world, &stance, lat, lon)[heading / 15];
        let [north, east, down] = ned_basis(lat, lon);
        let n = unit(world.sample(lat, lon).normal);
        let tilt = [dot(n, east) / dot(n, down), dot(n, north) / dot(n, down)];
        let axes = [[1.0, 0.0], [0.0, 1.0]];
        let local = axes.map(|a| height(shifted(p, a, 0.5)) - height(shifted(p, a, -0.5)));
        let tilt_geoid = axes.map(|a| (geoid(shifted(p, a, 50.0)) - geoid(shifted(p, a, -50.0))) / 100.0);
        let (sin, cos) = (heading as f64 * DEG).sin_cos();
        let o = stance.offsets[wheel];
        let offset = [o[0] * sin + o[1] * cos, o[0] * cos - o[1] * sin];
        let rise = height(shifted(p, offset, 1.0)) - height(p);
        let predicted = rise - tilt[0] * offset[0] - tilt[1] * offset[1];
        let profile = |a: Point| [-8.0, -4.0, 4.0, 8.0].map(|k| height(shifted(p, a, k)) - height(p));
        eprintln!(
            "{name}: ({:.1}, {:.1}), heading {heading}, wheel {wheel}, {:.1} m from pavement: d {:.4e} m, angle {:.3e} rad; \
             the CG's plane's slope (east, north) {:.4?}, the surface's over 1 m {:.4?}, the geoid's {:.2e}, {:.2e}; \
             the wheel's offset {:.3?} m, the surface's rise to it {:.4e} m, so d = rise - slope.offset = {:.4e} m; \
             heights at -8, -4, 4, 8 m east {:.3?} m, north {:.3?} m",
            p[0],
            p[1],
            paved(&features, &strips, p),
            pose.moved[wheel],
            pose.angle[wheel],
            tilt,
            local,
            tilt_geoid[0],
            tilt_geoid[1],
            offset,
            rise,
            predicted,
            profile(axes[0]),
            profile(axes[1]),
        );
    }
}

// Candidate (f) on KJAC (m7-solver-convergence.md, "KJAC under (f)"): the measurement rerun
// with the plane through the three wheels' canonical ground points, beside (c)'s numbers
// computed again.

/// (f) at one placement and heading, with (c)'s pose there.
#[derive(Clone, Copy, Debug)]
struct GearPose {
    /// Each wheel's angle between (f)'s normal and its own canonical normal, rad.
    angle: [f64; 3],
    /// Each wheel's height above (f)'s plane, from the CG's, less its height above its own, m.
    moved: [f64; 3],
    /// The larger of the mains' angles to (f)'s normal, rad.
    mains: f64,
    /// (c)'s numbers at the same placement and heading, as `poses` gives them.
    c: Pose,
}

/// [`poses`], and (f)'s plane through the three wheel centers' ground points at each heading,
/// built as the bindings' trial builds it.
fn gear_poses(terrain: &dyn TerrainSampler, stance: &Stance, lat: f64, lon: f64) -> [GearPose; 24] {
    let c = poses(terrain, stance, lat, lon);
    let sample = terrain.sample(lat, lon);
    let n = unit(sample.normal);
    let plane = to_ecef(lat, lon, sample.height_ellipsoid);
    let [north, _, down] = ned_basis(lat, lon);
    let cg = sub(plane, scale(down, stance.cg_height / -dot(n, down)));
    let level = unit(sub(north, scale(n, dot(north, n))));
    let beside = cross(scale(n, -1.0), level);
    std::array::from_fn(|h| {
        let (sin, cos) = (15.0 * h as f64 * DEG).sin_cos();
        let forward = add(scale(level, cos), scale(beside, sin));
        let right = cross(scale(n, -1.0), forward);
        let offsets =
            stance.offsets.map(|o| add(add(scale(forward, o[0]), scale(right, o[1])), scale(n, -o[2])));
        let wheels = offsets.map(|o| {
            let center = add(cg, o);
            let at = from_ecef(center);
            let own = terrain.sample(at.lat, at.lon);
            (center, unit(own.normal), to_ecef(at.lat, at.lon, own.height_ellipsoid))
        });
        let [a, b, e] = wheels.map(|w| w.2);
        let (ab, ae) = (sub(b, a), sub(e, a));
        let m = cross(ab, ae);
        let normal = scale(m, if dot(m, down) > 0.0 { -1.0 } else { 1.0 } / hypot(&m));
        let point = add(a, scale(add(ab, ae), 1.0 / 3.0));
        let cg_height = dot(normal, sub(cg, point));
        let mut pose = GearPose { angle: [0.0; 3], moved: [0.0; 3], mains: 0.0, c: c[h] };
        for (i, (center, up, ground)) in wheels.into_iter().enumerate() {
            pose.angle[i] = between(normal, up);
            pose.moved[i] = cg_height + dot(normal, offsets[i]) - dot(up, sub(center, ground));
        }
        pose.mains = pose.angle[1].max(pose.angle[2]);
        pose
    })
}

/// A number read from (f)'s pose for a wheel.
type GearMetric = dyn Fn(&GearPose, usize) -> f64;

#[test]
#[ignore = "the real-terrain measurement rerun on candidate (f); by hand, in release"]
fn gear_plane_on_kjac() {
    let stance = checked_stance();
    let mut chart = None;
    let features = bake(&mut chart);
    let chart = chart.unwrap();
    let airport = find_airport("KJAC").unwrap();
    let strips: Vec<Strip> = airport.runways.iter().map(|r| Strip::new(&chart, r)).collect();
    let at = placements(&features, &strips);
    let world = surface(true);
    let layers = [&world, &surface(false), &tiles(bare())].map(|layer| {
        let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        std::thread::scope(|scope| {
            let parts: Vec<_> = at
                .chunks(at.len().div_ceil(threads).max(1))
                .map(|part| {
                    let (chart, stance) = (&chart, &stance);
                    scope.spawn(move || {
                        part.iter()
                            .map(|&(_, p)| {
                                let [lat, lon] = chart.geodetic(p);
                                gear_poses(layer, stance, lat, lon)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            parts.into_iter().flat_map(|part| part.join().unwrap()).collect::<Vec<_>>()
        })
    });
    let kept: Vec<bool> =
        (0..at.len()).map(|i| layers.iter().all(|l| l[i].iter().all(|p| p.c.resolved))).collect();
    let where_ = |(i, h, w, _): Sampled| {
        let p = at[i].1;
        let [lat, lon] = chart.geodetic(p);
        let sample = world.sample(lat, lon);
        let runway = strips.iter().map(|r| r.place(p)).map(|(s, a)| format!(" runway ({s:.1}, {a:.1})"));
        format!(
            "at ({:.1}, {:.1}) heading {} {}, {:.1} m from pavement,{} {:?} {}",
            p[0],
            p[1],
            15 * h,
            ["nose", "left", "right", "mains"][w],
            paved(&features, &strips, p),
            runway.collect::<String>(),
            sample.quality,
            sample.tile_key
        )
    };
    let samples = |layer: usize, category: usize, wheels: &[usize], value: &GearMetric| {
        let mut out = Vec::new();
        for (i, poses) in layers[layer].iter().enumerate() {
            if at[i].0 == category && kept[i] {
                for (h, pose) in poses.iter().enumerate() {
                    out.extend(wheels.iter().map(|&w| (i, h, w, value(pose, w))));
                }
            }
        }
        out
    };
    let f_angle = |p: &GearPose, w: usize| p.angle[w];
    let f_moved = |p: &GearPose, w: usize| p.moved[w].abs();
    let c_angle = |p: &GearPose, w: usize| p.c.angle[w];
    let c_moved = |p: &GearPose, w: usize| p.c.moved[w].abs();
    let f_mains = |p: &GearPose, _: usize| p.mains;
    let today_mains = |p: &GearPose, _: usize| p.c.mains;
    let c_mains = |p: &GearPose, _: usize| p.c.angle[1].max(p.c.angle[2]);
    eprintln!(
        "KJAC under (f): {} placements, {} dropped for held fallback data, 24 headings",
        at.len(),
        kept.iter().filter(|&&k| !k).count()
    );
    for (category, name) in CATEGORIES.iter().enumerate() {
        let count = (0..at.len()).filter(|&i| at[i].0 == category && kept[i]).count();
        eprintln!("\n{name}: {count} placements");
        let metrics: [(&str, &GearMetric, f64, f64); 4] = [
            ("(c) angle (rad)", &c_angle, 0.04, 1e-4),
            ("(c) |d| (m)", &c_moved, 0.010, 1e-3),
            ("(f) angle (rad)", &f_angle, 0.04, 1e-4),
            ("(f) |d_f| (m)", &f_moved, 0.010, 1e-3),
        ];
        for (label, value, mark, floor) in metrics {
            for (wheels, which) in [(&[0][..], "nose"), (&[1, 2][..], "mains")] {
                let all = samples(0, category, wheels, value);
                let over = all.iter().filter(|s| s.3 > mark).count();
                if let Some((median, p99, max)) = spread(all) {
                    eprintln!(
                        "  {label} {which}: median {median:.3e}, p99 {p99:.3e}, max {:.3e} {}; over {mark}: {over}",
                        max.3,
                        where_(max)
                    );
                }
            }
            // The revised attribution: samples at or above the floor, over the mark or, with
            // none, at or above the category's p99; each to the topmost layer whose addition
            // changed it by at least half the world's value.
            let all = samples(0, category, &[0, 1, 2], value);
            let Some((_, p99, _)) = spread(all.clone()) else { continue };
            let over = all.iter().any(|s| s.3 > mark);
            let top: Vec<_> = all.iter().filter(|s| if over { s.3 > mark } else { s.3 >= p99 }).collect();
            let chosen: Vec<_> = top.iter().filter(|s| s.3 >= floor).collect();
            let mut shares = [0usize; 3];
            for &&&(i, h, w, v) in &chosen {
                let runway = value(&layers[1][i][h], w);
                let dem = value(&layers[2][i][h], w);
                shares[if (v - runway).abs() >= 0.5 * v {
                    0
                } else if (runway - dem).abs() >= 0.5 * v {
                    1
                } else {
                    2
                }] += 1;
            }
            eprintln!(
                "  {label} attribution of {} samples {} at or above the floor {floor} ({} below it): pavement {}, \
                 runway {}, DEM {}",
                chosen.len(),
                if over { "over the mark" } else { "at or above p99" },
                top.len() - chosen.len(),
                shares[0],
                shares[1],
                shares[2]
            );
            for (layer, surface) in [(1, "runway alone"), (2, "DEM alone")] {
                let largest =
                    samples(layer, category, &[0, 1, 2], value).into_iter().map(|s| s.3).fold(0.0, f64::max);
                eprintln!("  {label} {surface}: largest {largest:.3e}");
            }
        }
        let mains: [(&str, &GearMetric); 3] = [
            ("today: the mains' angle (rad)", &today_mains),
            ("(c): the larger mains' angle to its plane (rad)", &c_mains),
            ("(f): the larger mains' angle to its plane (rad)", &f_mains),
        ];
        for (label, value) in mains {
            if let Some((median, p99, max)) = spread(samples(0, category, &[3], value)) {
                eprintln!("  {label}: median {median:.3e}, p99 {p99:.3e}, max {:.3e} {}", max.3, where_(max));
            }
        }
        // The same places, added after the first run of (f): the poses (placement and heading)
        // where (f)'s angle is over its mark at any wheel, with (c)'s move and today's mains'
        // angle at each; and the poses where (c)'s move is over its mark, with (f)'s angle.
        let (mut f_over, mut f_and_c, mut c_there, mut today_there) = (0, 0, 0.0f64, Vec::new());
        let (mut c_over, mut c_and_f, mut f_there) = (0, 0, 0.0f64);
        for (i, poses) in layers[0].iter().enumerate() {
            if at[i].0 != category || !kept[i] {
                continue;
            }
            for pose in poses {
                let f = pose.angle.iter().any(|&a| a > 0.04);
                let c = pose.c.moved.iter().any(|&d| d.abs() > 0.010);
                if f {
                    f_over += 1;
                    f_and_c += c as usize;
                    c_there = pose.c.moved.iter().fold(c_there, |m, d| m.max(d.abs()));
                    today_there.push(pose.c.mains);
                }
                if c {
                    c_over += 1;
                    c_and_f += f as usize;
                    f_there = pose.angle.iter().fold(f_there, |m, &a| m.max(a));
                }
            }
        }
        today_there.sort_by(f64::total_cmp);
        if let (Some(&low), Some(&high)) = (today_there.first(), today_there.last()) {
            eprintln!(
                "  the same places: (f)'s angle over 0.04 at {f_over} poses; (c)'s |d| over 0.01 at {f_and_c} of \
                 them, the largest there {c_there:.3e} m; today's mains' angle there from {low:.3e} to \
                 {high:.3e} rad, median {:.3e}, over 0.04 at {}",
                today_there[today_there.len() / 2],
                today_there.iter().filter(|&&a| a > 0.04).count()
            );
        }
        if c_over > 0 {
            eprintln!(
                "  the same places: (c)'s |d| over 0.01 at {c_over} poses; (f)'s angle over 0.04 at {c_and_f} of \
                 them, the largest there {f_there:.3e} rad"
            );
        }
    }
}
