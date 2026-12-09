//! The M7 KJAC contact-material gate (docs/design/m7-kjac-materials.md): the world's KJAC
//! surface, queried on its runway, taxiways, aprons and outside its pavement, resolved by the
//! contact material resolver, against the sources' materials and M4's priorities.

use super::{material, taxi::profile::ground_profile};
use serde_json::Value;
use std::{fs, path::PathBuf, sync::Arc};
use vfs_core::{
    flight_model::{GroundHandlingDefinition, GroundMaterial},
    math::DEG,
    types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface},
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
    let geoid = Geoid::parse_pgm(&fs::read(world().join("../../public/assets/geoid-egm96-15.pgm")).unwrap());
    let mut out = SurfaceSnapshot::new(Arc::new(geoid.unwrap()));
    let airport = find_airport("KJAC").unwrap();
    if pavement {
        out.set_airport(&airport).unwrap();
        assert!(out.has_pavement());
    } else {
        out.set_runways(&airport.runways).unwrap();
    }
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
