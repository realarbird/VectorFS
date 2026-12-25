//! Runway geometry on the physics surface: the asphalt strip, its paint and its lights. A port of
//! the web build's `runwayGeometry.ts` and `runwayScene.ts`, extended from the selected runway to
//! every runway at the airport.

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use vfs_core::geodesy::{from_ecef, ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_core::types::TerrainSampler;
use vfs_world::airports::{Airport, Runway, metres_per_radian};

mod dressed;
mod markings;
mod taxiways;

pub use dressed::{Turf, TurfVertex};
pub use taxiways::{BLUE, FACADE_HEIGHT, FACADE_LUMENS, MAST_HEIGHT, MAST_LUMENS, MAST_SPACING, TaxiwayPlan};

/// Longest edge of the asphalt mesh along the runway, short enough to follow patch crossings.
const SURFACE_SPACING: f64 = 10.0;
const SURFACE_COLUMNS: u32 = 8;
/// Longest painted quad; a single quad down a 3 km runway would sag below the curved surface.
const PAINT_SPACING: f64 = 20.0;
/// The asphalt sits just above the terrain's own drape of the same surface, and the paint above it.
const ASPHALT_LIFT: f64 = 0.02;
/// Taxiway and apron asphalt lies a hair under the runway's, so where they meet the runway's
/// shows.
const TAXIWAY_ASPHALT_LIFT: f64 = 0.015;
const PAINT_LIFT: f64 = 0.035;
/// How high fixtures stand over the surface, metres: elevated runway edge lights, the threshold
/// and end bars, and inset centreline lights.
const EDGE_LIGHT_LIFT: f64 = 0.45;
/// How far outside a runway's edge its edge lights stand, metres; its shoulder is taken as paved
/// out to them and a metre beyond, so a wet one mirrors them.
const EDGE_LIGHT_SETBACK: f64 = 3.0;
const BAR_LIGHT_LIFT: f64 = 0.4;
const CENTRELINE_LIFT: f64 = 0.05;
const EDGE_SPACING: f64 = 60.0;
pub const PAPI_OFFSET: f64 = 300.0;
/// A runway end's lighting as the FAA Chart Supplement lists it, where it differs from what an
/// uncharted end gets: a PAPI on the left, MALSR and no centreline lights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Charted {
    pub icao: &'static str,
    pub end: &'static str,
    /// `PAPI(P4R)`: the PAPI stands right of the approach.
    pub papi_right: bool,
    pub approach: ApproachLights,
    /// `CL`, `RCLS`: centreline lights down the runway.
    pub centreline: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApproachLights {
    /// What an uncharted end gets, as the commonest US system and a guess: MALSR, the MALS with
    /// runway alignment indicator lights, five sequenced flashers every 200 ft from 1,600 ft to
    /// 2,400 ft (732 m) out.
    Malsr,
    /// A medium-intensity approach light system: steady five-lamp bars every 200 ft (61 m) from
    /// 200 ft to 1,400 ft (427 m) out, and a 70 ft (21 m) crossbar at 1,000 ft (305 m).
    Mals,
}

/// The charted ends. KJAC, from the FAA Chart Supplement (cycle of 22 January 2026):
/// `RWY 01–19: H6300X150 ... HIRL CL`, `RWY 01: MALS. PAPI(P4L)`, `RWY 19: MALS. PAPI(P4R)`, and
/// under lighting `MALS Rwy 01 and 19; HIRL Rwys 01–19; RCLS Rwy 01–19; twy lgts`. Both PAPIs stand
/// west of the runway, clear of taxiway A.
pub const CHARTED: &[Charted] = &[
    Charted { icao: "KJAC", end: "01", papi_right: false, approach: ApproachLights::Mals, centreline: true },
    Charted { icao: "KJAC", end: "19", papi_right: true, approach: ApproachLights::Mals, centreline: true },
];

/// What the chart lists for `end` at `icao`, if it is charted.
pub fn charted(icao: &str, end: &str) -> Option<&'static Charted> {
    CHARTED.iter().find(|c| c.icao.eq_ignore_ascii_case(icao) && same_end(c.end, end))
}

/// MALS: bars every 200 ft out to 1,400 ft, five lamps a bar about a metre apart, and two more
/// five-lamp bars either side of the 1,000 ft bar making the crossbar. The layout follows
/// published descriptions of the 1,400 ft systems, not the FAA's installation drawings, which were
/// not to hand; the lamps burn steadily.
const MALS_BAR_SPACING: f64 = 60.96;
const MALS_BARS: u32 = 7;
const MALS_CROSSBAR: u32 = 5;
const MALS_CROSSBAR_HALF: f64 = 10.67;
/// MALSR's runway alignment indicator lights: sequenced flashers on the centreline beyond the
/// MALS, every 200 ft from 1,600 ft to 2,400 ft.
const RAIL_FLASHERS: u32 = 5;
const BAR_LAMP_SPACING: f64 = 1.03;
/// Centreline lights (AIM 2-1-5): every 50 ft (15.24 m), white, then alternating red and white
/// from 3,000 ft (914 m) to go and red for the last 1,000 ft (305 m), seen landing towards that
/// end. Inset lenses, 0.15 m and 5 000 cd: an estimate, like the other lamps.
const CENTRELINE_SPACING: f64 = 15.24;
const CENTRELINE_ALTERNATE: f64 = 914.4;
const CENTRELINE_RED: f64 = 304.8;
pub const CENTRELINE_LAMP: (f32, f32) = (0.15, 5_000.0);
/// The four PAPI units' transition angles, nearest the runway first.
pub const PAPI_SETTINGS: [f64; 4] = [3.5 * DEG, 3.1667 * DEG, 2.8333 * DEG, 2.5 * DEG];

pub const WHITE: [f32; 3] = [1.0, 0.95, 0.82];
pub const AMBER: [f32; 3] = [1.0, 0.72, 0.22];
pub const GREEN: [f32; 3] = [0.2, 1.0, 0.45];
pub const RED: [f32; 3] = [1.0, 0.1, 0.06];

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct Vertex {
    /// Relative to the airport's anchor, ECEF axes, metres.
    pub position: [f32; 3],
    /// 0 asphalt, 1 white paint, 2 yellow paint, 3 concrete, 4 concrete with no rubber on it.
    pub paint: f32,
    /// Up, ECEF axes.
    pub normal: [f32; 3],
    /// On a runway, metres past its nearer threshold, for the rubber its touchdown zones gather;
    /// -1 elsewhere.
    pub touchdown: f32,
    /// On a runway, metres right of its centreline.
    pub across: f32,
}

/// What a vertex is: bare asphalt, white runway or yellow taxiway paint, or bare concrete, which
/// a runway few airliners use has no rubber on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Paint {
    None,
    White,
    Yellow,
    Concrete,
    CleanConcrete,
}

impl Paint {
    fn value(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::White => 1.0,
            Self::Yellow => 2.0,
            Self::Concrete => 3.0,
            Self::CleanConcrete => 4.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightKind {
    Edge,
    /// A blue taxiway edge light.
    TaxiwayEdge,
    Threshold,
    End,
    /// Bar `n` of the sequenced approach lights, counted outward from the threshold.
    Approach(u32),
    /// A steady approach light, such as a MALS lamp.
    ApproachSteady,
    /// A runway centreline light.
    Centreline,
    /// PAPI unit `n`, nearest the runway first.
    Papi(usize),
    /// A PAPI unit that turns from red to white at this angle over the horizontal, radians.
    PapiUnit(f64),
    /// Flasher `index` of a system's `of`, counted outward from the threshold.
    Flasher {
        index: u32,
        of: u32,
    },
    /// One of the pair of flashers beside a threshold that mark the runway's end.
    Identifier,
    /// A touchdown zone light.
    TouchdownZone,
    /// The rotating beacon's white lens (`false`) or its green one (`true`).
    Beacon(bool),
}

impl LightKind {
    /// How high a fixture of this kind stands over the surface, metres, where it stands on or
    /// beside a runway, whose wet pavement mirrors it; `None` for approach lights and PAPI units,
    /// beyond it, and for taxiway edge lights, whose pavement isn't a runway's rectangle.
    pub fn on_pavement(self) -> Option<f64> {
        match self {
            LightKind::Edge => Some(EDGE_LIGHT_LIFT),
            LightKind::Threshold | LightKind::End => Some(BAR_LIGHT_LIFT),
            LightKind::Centreline | LightKind::TouchdownZone => Some(CENTRELINE_LIFT),
            LightKind::TaxiwayEdge
            | LightKind::Approach(_)
            | LightKind::ApproachSteady
            | LightKind::Papi(_)
            | LightKind::PapiUnit(_)
            | LightKind::Flasher { .. }
            | LightKind::Identifier
            | LightKind::Beacon(_) => None,
        }
    }
}

/// A runway's pavement, which reflects the lights on and beside it when wet: its centreline's
/// ends, ECEF on the surface, and its half width with the shoulders out to the edge lights,
/// metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunwayStrip {
    pub start: DVec3,
    pub end: DVec3,
    pub half_width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub ecef: DVec3,
    /// The colour filter: the fraction of the lamp's light each channel passes.
    pub colour: [f32; 3],
    /// Diameter of the lens, metres.
    pub size: f32,
    /// Peak intensity of the lamp behind the filter, candela.
    pub intensity_cd: f32,
    pub kind: LightKind,
    /// For a lamp that shines one way, such as a PAPI unit or an approach light: the level unit
    /// direction, ECEF, its beam points. `None` shines all round.
    pub aim: Option<DVec3>,
    /// The runway a lamp stands on or beside, whose wet pavement mirrors it.
    pub strip: Option<RunwayStrip>,
}

/// How far off its aim, in azimuth, a one-way lamp keeps its full intensity, and where it has
/// none: PAPI units (10 and 25 degrees) and approach lights (15 and 30 degrees). Estimates of the
/// order of the FAA's photometric coverage, not measured values.
pub const PAPI_BEAM: (f64, f64) = (10.0 * DEG, 25.0 * DEG);
pub const APPROACH_BEAM: (f64, f64) = (15.0 * DEG, 30.0 * DEG);
/// Threshold and end bars: a split lens, green over the half of the compass facing the approach
/// and red over the half facing the runway, softened 10 degrees either side of the split. An
/// estimate standing for both elevated split-colour fixtures and bidirectional ones' toed-in beams.
pub const BAR_BEAM: (f64, f64) = (80.0 * DEG, 100.0 * DEG);

/// The share of a one-way lamp's light the eye gets: 1 within `inner` of the lamp's level `aim`,
/// fading to 0 at `outer`. Only the azimuth counts, so an eye straight above gets it all.
pub fn beam(aim: DVec3, light: DVec3, eye: DVec3, width: (f64, f64)) -> f32 {
    beam_over(geodetic_up(light), aim, light, eye, width)
}

/// [`beam`], given the lamp's own up, which a caller drawing it every frame keeps.
pub(crate) fn beam_over(up: DVec3, aim: DVec3, light: DVec3, eye: DVec3, (inner, outer): (f64, f64)) -> f32 {
    let to_eye = eye - light;
    let level = to_eye - up * to_eye.dot(up);
    if level.length() < 1e-6 * to_eye.length().max(1.0) {
        return 1.0;
    }
    let cos = level.normalize().dot(aim);
    let t = ((cos - outer.cos()) / (inner.cos() - outer.cos())).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t)) as f32
}

/// Each fixture's lens diameter in metres and its lamp's peak intensity in candela. Estimates of
/// the right order for high-intensity runway lights and an approach light system, not measured
/// values; the colour filters dim them further.
pub const RUNWAY_LAMP: (f32, f32) = (0.25, 10_000.0);
pub const APPROACH_LAMP: (f32, f32) = (0.3, 20_000.0);
pub const PAPI_LAMP: (f32, f32) = (0.6, 30_000.0);

#[derive(Default, Debug)]
pub struct Geometry {
    pub anchor: DVec3,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub lights: Vec<Light>,
    /// The aprons' floodlight masts.
    pub floods: Vec<FloodMast>,
    /// The unpaved runways, laid over the ground the terrain draws.
    pub turf: Turf,
}

/// An apron floodlight, on its own mast or on a building's face: the ground at its foot, ECEF,
/// its height, metres, and the lumens it gives off below the horizontal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloodMast {
    pub foot: DVec3,
    pub height: f64,
    pub lumens: f64,
}

/// Maps runway coordinates (metres along from its start, across to the right, lift above the
/// surface) onto the physics surface, as ECEF.
struct Frame<'a> {
    runway: &'a Runway,
    surface: &'a dyn TerrainSampler,
    dir: (f64, f64),
    right: (f64, f64),
    /// Whether landing aircraft leave rubber on it.
    rubber: bool,
}

impl<'a> Frame<'a> {
    fn new(runway: &'a Runway, surface: &'a dyn TerrainSampler) -> Self {
        let middle = 0.5 * (runway.lat + runway.end_lat);
        let e2 = 0.006_694_379_990_14;
        let s = middle.sin();
        let metres_lat = 6_378_137.0 * (1.0 - e2) / (1.0 - e2 * s * s).powf(1.5);
        let metres_lon = 6_378_137.0 / (1.0 - e2 * s * s).sqrt() * middle.cos();
        let length = runway.length.max(1.0);
        let dir = ((runway.end_lat - runway.lat) / length, (runway.end_lon - runway.lon) / length);
        let span = (dir.0 * metres_lat).hypot(dir.1 * metres_lon).max(1e-12);
        let right = (-dir.1 * metres_lon / metres_lat / span, dir.0 * metres_lat / metres_lon / span);
        Self { runway, surface, dir, right, rubber: true }
    }

    /// The latitude and longitude of a point on the runway.
    fn at(&self, along: f64, across: f64) -> (f64, f64) {
        let lat = self.runway.lat + self.dir.0 * along + self.right.0 * across;
        let lon = self.runway.lon + self.dir.1 * along + self.right.1 * across;
        (lat, lon)
    }

    fn place(&self, along: f64, across: f64, lift: f64) -> (DVec3, DVec3) {
        let (lat, lon) = self.at(along, across);
        on_surface(self.surface, lat, lon, lift, self.runway.elevation)
    }

    /// This runway's pavement, for the reflections of its lights.
    fn strip(&self) -> RunwayStrip {
        let (start, _) = self.place(0.0, 0.0, 0.0);
        let (end, _) = self.place(self.runway.length, 0.0, 0.0);
        RunwayStrip { start, end, half_width: self.runway.width / 2.0 + EDGE_LIGHT_SETBACK + 1.0 }
    }
}

/// A point `lift` metres over the surface, and the geocentric up there. Until the surface has a
/// height for it, the point is laid at `elevation` above the geoid; the app hands the pass the
/// surface every 2 s while tiles stream, and the pass lays everything again when the ground under
/// the airport has changed (`AirportController::set_surface`).
fn on_surface(surface: &dyn TerrainSampler, lat: f64, lon: f64, lift: f64, elevation: f64) -> (DVec3, DVec3) {
    let height = ground_height(surface, lat, lon, elevation);
    let up = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
    (DVec3::from(to_ecef(lat, lon, height + lift)), up)
}

/// The ground's ellipsoid height at `lat`, `lon`, or the airport's `elevation` over the geoid
/// where the terrain has none yet.
fn ground_height(surface: &dyn TerrainSampler, lat: f64, lon: f64, elevation: f64) -> f64 {
    surface.ellipsoid_height(lat, lon).unwrap_or_else(|| elevation + surface.geoid(lat, lon))
}

/// The opposite end's designator: 19 for 01, 36L for 18R.
pub fn reciprocal(id: &str) -> String {
    let number: u32 = id.trim_end_matches(['L', 'R', 'C']).parse().unwrap_or(36);
    let side = match id.chars().last() {
        Some('L') => "R",
        Some('R') => "L",
        Some('C') => "C",
        _ => "",
    };
    format!("{:02}{side}", (number + 17) % 36 + 1)
}

/// A designator's number and side letter, so "6L" and "06L" name the same end.
fn designator(id: &str) -> (u32, &str) {
    let side = id.trim_start_matches(|c: char| c.is_ascii_digit());
    (id[..id.len() - side.len()].parse().unwrap_or(0), side)
}

/// Whether `a` and `b` name the same runway end.
pub fn same_end(a: &str, b: &str) -> bool {
    designator(a) == designator(b)
}

/// How far apart two catalogue points may be and still be the same runway end, metres.
const SAME_END_M: f64 = 100.0;

/// Whether `b` is `a` listed from its other end: the reciprocal designator, from `a`'s end to
/// its start. Two dressed ends come from one line of the airport database, so they're each
/// other's by position alone, whatever they're called ("N" and "S").
fn reciprocal_entry(a: &Runway, b: &Runway) -> bool {
    if a.dress.is_some() && b.dress.is_some() {
        return (a.lat, a.lon, a.end_lat, a.end_lon) == (b.end_lat, b.end_lon, b.lat, b.lon);
    }
    let [north, east] = metres_per_radian(0.5 * (a.lat + a.end_lat));
    let apart =
        |lat0: f64, lon0: f64, lat1: f64, lon1: f64| ((lat1 - lat0) * north).hypot((lon1 - lon0) * east);
    same_end(&reciprocal(&a.id), &b.id)
        && apart(a.end_lat, a.end_lon, b.lat, b.lon) < SAME_END_M
        && apart(a.lat, a.lon, b.end_lat, b.end_lon) < SAME_END_M
}

/// `runway` flown the other way: its designator's reciprocal, from its end to its start. The
/// catalogue gives no displaced threshold for an end it doesn't list.
fn reversed(runway: &Runway) -> Runway {
    Runway {
        id: reciprocal(&runway.id),
        lat: runway.end_lat,
        lon: runway.end_lon,
        end_lat: runway.lat,
        end_lon: runway.lon,
        elevation: runway.end_elevation,
        end_elevation: runway.elevation,
        displaced: None,
        ..runway.clone()
    }
}

/// One physical runway: the catalogue entry for one end, and the entry for its other end or,
/// where the catalogue lists only one, that end reversed.
#[derive(Debug, Clone)]
pub struct Strip {
    pub near: Runway,
    pub far: Runway,
}

/// The airport's physical runways. Catalogues list a runway once per end; each is drawn once, its
/// two entries giving each end its own designator and threshold.
pub fn strips(runways: &[Runway]) -> Vec<Strip> {
    let mut strips: Vec<Strip> = Vec::new();
    let mut paired = vec![false; runways.len()];
    for (i, runway) in runways.iter().enumerate() {
        if paired[i] {
            continue;
        }
        let other = (i + 1..runways.len()).find(|&j| !paired[j] && reciprocal_entry(runway, &runways[j]));
        let far = match other {
            Some(j) => {
                paired[j] = true;
                runways[j].clone()
            }
            None => reversed(runway),
        };
        strips.push(Strip { near: runway.clone(), far });
    }
    strips
}

/// Which end of a strip the approach is flown to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Active {
    Near,
    Far,
}

impl Geometry {
    /// Every runway at `airport` once, approach lights and PAPI on `approach`'s end.
    /// Works out the taxiway plan each call; a caller that rebuilds as the surface changes keeps
    /// the plan and calls [`Geometry::build_with`].
    pub fn build(airport: &Airport, approach: Option<&str>, surface: &dyn TerrainSampler) -> Self {
        Self::build_with(airport, approach, surface, &TaxiwayPlan::for_airport(airport))
    }

    /// [`Geometry::build`] with the airport's taxiway plan already worked out, as the pass keeps
    /// it from one surface to the next.
    pub fn build_with(
        airport: &Airport,
        approach: Option<&str>,
        surface: &dyn TerrainSampler,
        taxiways: &TaxiwayPlan,
    ) -> Self {
        let Some(first) = airport.runways.first() else { return Self::default() };
        let anchor =
            DVec3::from(to_ecef(first.lat, first.lon, first.elevation + surface.geoid(first.lat, first.lon)));
        let mut geometry = Self { anchor, ..Self::default() };
        let strips = strips(&airport.runways);
        for strip in &strips {
            let near = Frame::new(&strip.near, surface);
            let far = Frame::new(&strip.far, surface);
            if let (Some(a), Some(b)) = (&strip.near.dress, &strip.far.dress) {
                let shorter = |other: &&Strip| other.near.length < strip.near.length;
                geometry.dressed([near, far], [a, b], strips.iter().filter(shorter).count());
                continue;
            }
            let active = approach.and_then(|id| {
                if same_end(id, &strip.near.id) {
                    Some(Active::Near)
                } else if same_end(id, &strip.far.id) {
                    Some(Active::Far)
                } else {
                    None
                }
            });
            geometry.surface(&near);
            geometry.markings(&near, &far);
            geometry.runway_lights(&near, &far, active, &airport.icao);
        }
        geometry.lay_taxiways(taxiways, surface, first.elevation);
        geometry
    }

    fn vertex(&mut self, at: (DVec3, DVec3), paint: Paint) -> u32 {
        self.vertex_at(at, paint, -1.0, 0.0)
    }

    /// A vertex on `frame`'s runway, `along` from its start and `across` right of its
    /// centreline, `lift` over the surface, knowing where on the runway it is.
    fn runway_vertex(&mut self, frame: &Frame, along: f64, across: f64, lift: f64, paint: Paint) -> u32 {
        let touchdown =
            if frame.rubber { along.min(frame.runway.length - along).max(0.0) as f32 } else { -1.0 };
        self.vertex_at(frame.place(along, across, lift), paint, touchdown, across as f32)
    }

    fn vertex_at(&mut self, (ecef, up): (DVec3, DVec3), paint: Paint, touchdown: f32, across: f32) -> u32 {
        let index = self.vertices.len() as u32;
        self.vertices.push(Vertex {
            position: (ecef - self.anchor).as_vec3().to_array(),
            paint: paint.value(),
            normal: up.as_vec3().to_array(),
            touchdown,
            across,
        });
        index
    }

    fn surface(&mut self, frame: &Frame) {
        let runway = frame.runway;
        let rows = (runway.length / SURFACE_SPACING).ceil().max(1.0) as u32;
        let half = runway.width / 2.0;
        let base = self.vertices.len() as u32;
        let stride = SURFACE_COLUMNS + 1;
        for s in 0..=rows {
            let along = runway.length * f64::from(s) / f64::from(rows);
            for k in 0..=SURFACE_COLUMNS {
                let across = half * (2.0 * f64::from(k) / f64::from(SURFACE_COLUMNS) - 1.0);
                self.runway_vertex(frame, along, across, ASPHALT_LIFT, Paint::None);
            }
            if s > 0 {
                for k in 0..SURFACE_COLUMNS {
                    let a = base + (s - 1) * stride + k;
                    let c = base + s * stride + k;
                    self.indices.extend([a, a + 1, c, a + 1, c + 1, c]);
                }
            }
        }
    }

    /// A painted rectangle, split along its length so it follows the surface.
    fn quad(&mut self, frame: &Frame, a0: f64, a1: f64, c0: f64, c1: f64) {
        let pieces = ((a1 - a0).abs() / PAINT_SPACING).ceil().max(1.0) as u32;
        let base = self.vertices.len() as u32;
        for i in 0..=pieces {
            let along = a0 + (a1 - a0) * f64::from(i) / f64::from(pieces);
            self.runway_vertex(frame, along, c0, PAINT_LIFT, Paint::White);
            self.runway_vertex(frame, along, c1, PAINT_LIFT, Paint::White);
            if i < pieces {
                let a = base + i * 2;
                self.indices.extend([a, a + 1, a + 2, a + 1, a + 3, a + 2]);
            }
        }
    }

    /// Paint along the strip in `near`'s frame, and each end's threshold, touchdown and aiming
    /// marks and designator in its own frame.
    fn markings(&mut self, near: &Frame, far: &Frame) {
        let runway = near.runway;
        let half = runway.width / 2.0;
        let length = runway.length;
        for frame in [near, far] {
            self.end_markings(frame);
        }
        let far_threshold = far.runway.displaced.unwrap_or(0.0);
        let mut a = runway.displaced.unwrap_or(0.0) + 100.0;
        while a < length - far_threshold - 130.0 {
            self.quad(near, a, a + 36.0, -0.45, 0.45);
            a += 60.0;
        }
        for side in [-1.0, 1.0] {
            self.quad(near, 0.0, length, side * (half - 0.9), side * (half - 0.2));
        }
    }

    /// One end's threshold stripes, touchdown-zone bars, aiming point and designator, read by an
    /// aircraft landing from that end.
    fn end_markings(&mut self, frame: &Frame) {
        let runway = frame.runway;
        let half = runway.width / 2.0;
        let from = runway.displaced.unwrap_or(0.0);
        let stripes = ((runway.width / 7.0).floor() as u32).max(4);
        for s in 0..stripes {
            let c = -half + 3.0 + (2.0 * half - 6.0) * (f64::from(s) + 0.5) / f64::from(stripes);
            self.quad(frame, from + 6.0, from + 36.0, c - 0.9, c + 0.9);
        }
        for distance in [150.0f64, 300.0, 450.0, 600.0, 750.0, 900.0] {
            let lateral = (half - 4.0).min(9.0);
            let bars = if distance == 300.0 { 1 } else { 3 - ((distance / 300.0).floor() as u32).min(2) };
            for b in 0..bars {
                for side in [-1.0, 1.0] {
                    let inner = side * (lateral + f64::from(b) * 2.8);
                    let outer = side * (lateral + f64::from(b) * 2.8 + 1.8);
                    self.quad(frame, from + distance, from + distance + 22.5, inner, outer);
                }
            }
        }
        self.quad(frame, from + 300.0, from + 345.0, -half * 0.42, -half * 0.42 + 8.0);
        self.quad(frame, from + 300.0, from + 345.0, half * 0.42 - 8.0, half * 0.42);
        self.designator(frame, &runway.id, from + 44.0, 1.0);
    }

    /// Runway numbers and their side letter, read by an aircraft landing in the `sign` direction,
    /// the bottom of each `along` from the runway's start: FAA numerals, 60 ft long and 20 ft
    /// wide in 5 ft strokes ([`glyph`]), 1.5 m apart; the side letter 24 m further down.
    fn designator(&mut self, frame: &Frame, text: &str, along: f64, sign: f64) {
        let (number, side): (String, String) = text.chars().partition(char::is_ascii_digit);
        let gap = 1.5;
        let draw = |frame: &Frame, geometry: &mut Self, ch: char, start: f64, centre: f64| {
            for stroke in glyph(ch) {
                // The glyph's y runs up it, towards the far end of the runway; its x to the right.
                let points: Vec<(f64, f64)> = stroke
                    .iter()
                    .map(|&(x, y)| (start + sign * y * FOOT, sign * (centre - GLYPH_WIDTH / 2.0 + x * FOOT)))
                    .collect();
                geometry.stroke(frame, &points, GLYPH_STROKE);
            }
        };
        let digits: Vec<char> = number.chars().collect();
        let width = digits.len() as f64 * GLYPH_WIDTH + (digits.len().saturating_sub(1)) as f64 * gap;
        for (i, ch) in digits.iter().enumerate() {
            let centre = -width / 2.0 + GLYPH_WIDTH / 2.0 + i as f64 * (GLYPH_WIDTH + gap);
            draw(frame, self, *ch, along, centre);
        }
        // The side letter goes beyond the numbers, further down the runway.
        if let Some(letter) = side.chars().next() {
            draw(frame, self, letter, along + sign * 24.0, 0.0);
        }
    }

    /// A painted triangle at three (along, across) points on `frame`'s runway, wound as the
    /// painted rectangles are.
    fn paint_triangle(&mut self, frame: &Frame, mut t: [(f64, f64); 3]) {
        let turn = (t[1].0 - t[0].0) * (t[2].1 - t[0].1) - (t[1].1 - t[0].1) * (t[2].0 - t[0].0);
        if turn.abs() < 1e-9 {
            return;
        }
        // The rectangles' triangles turn the other way from (along, across) to (along, across).
        if turn > 0.0 {
            t.swap(1, 2);
        }
        let base = self.vertices.len() as u32;
        for (along, across) in t {
            self.runway_vertex(frame, along, across, PAINT_LIFT, Paint::White);
        }
        self.indices.extend([base, base + 1, base + 2]);
    }

    /// Paint `width` wide along the polyline through `points`, (along, across) on `frame`'s
    /// runway: a quad along each segment and a round fill at each point, so corners close.
    fn stroke(&mut self, frame: &Frame, points: &[(f64, f64)], width: f64) {
        let half = width / 2.0;
        for w in points.windows(2) {
            let ((a0, c0), (a1, c1)) = (w[0], w[1]);
            let (da, dc) = (a1 - a0, c1 - c0);
            let length = (da * da + dc * dc).sqrt();
            if length < 1e-9 {
                continue;
            }
            let (na, nc) = (-dc / length * half, da / length * half);
            let corners = [(a0 + na, c0 + nc), (a0 - na, c0 - nc), (a1 - na, c1 - nc), (a1 + na, c1 + nc)];
            self.paint_triangle(frame, [corners[0], corners[1], corners[2]]);
            self.paint_triangle(frame, [corners[0], corners[2], corners[3]]);
        }
        for &(a, c) in points {
            const PIECES: u32 = 10;
            let at = |k: u32| {
                let angle = std::f64::consts::TAU * f64::from(k) / f64::from(PIECES);
                (a + half * angle.cos(), c + half * angle.sin())
            };
            for k in 0..PIECES {
                self.paint_triangle(frame, [(a, c), at(k), at(k + 1)]);
            }
        }
    }

    /// Edge lights down both sides, and each end's threshold bar. On the strip being flown, the
    /// last 600 m of edge lights are amber, its far end shows red instead of the other end's green
    /// threshold, and its own end gets approach lights and a PAPI.
    fn runway_lights(&mut self, near: &Frame, far: &Frame, active: Option<Active>, icao: &str) {
        let runway = near.runway;
        let half = runway.width / 2.0 + EDGE_LIGHT_SETBACK;
        let length = runway.length;
        let strip = Some(near.strip());
        let add = |geometry: &mut Self, (ecef, _): (DVec3, DVec3), colour, kind, aim| {
            let (size, intensity_cd) = RUNWAY_LAMP;
            geometry.lights.push(Light { ecef, colour, size, intensity_cd, kind, aim, strip });
        };
        // Level, back along `frame`'s direction from `along` on its centreline: where a threshold
        // bar faces, out along the approach, and where an end bar beyond the far end faces, back
        // down the runway.
        let backwards = |frame: &Frame, along: f64| {
            let (here, _) = frame.place(along, 0.0, 0.0);
            let (back, _) = frame.place(along - 100.0, 0.0, 0.0);
            let up = geodetic_up(here);
            let level = back - here;
            Some((level - up * level.dot(up)).normalize())
        };
        let mut a = 0.0;
        while a <= length {
            // How far this station is from the end an approach lands towards.
            let remaining = match active {
                Some(Active::Near) => Some(length - a),
                Some(Active::Far) => Some(a),
                None => None,
            };
            for side in [-1.0, 1.0] {
                let colour = if remaining.is_some_and(|r| r < 600.0) { AMBER } else { WHITE };
                add(self, near.place(a, side * half, EDGE_LIGHT_LIFT), colour, LightKind::Edge, None);
            }
            a += EDGE_SPACING;
        }
        for (frame, end) in [(near, Active::Near), (far, Active::Far)] {
            let threshold = frame.runway.displaced.unwrap_or(0.0);
            let (outwards, inwards) = (backwards(frame, threshold), backwards(frame, length + 1.0));
            let mut c = -half;
            while c <= half {
                if active.is_none_or(|flown| flown == end) {
                    let at = frame.place(threshold, c, BAR_LIGHT_LIFT);
                    add(self, at, GREEN, LightKind::Threshold, outwards);
                }
                if active == Some(end) {
                    let at = frame.place(length + 1.0, c, BAR_LIGHT_LIFT);
                    add(self, at, RED, LightKind::End, inwards);
                }
                c += 3.2;
            }
        }
        let centreline =
            [near, far].iter().any(|f| charted(icao, &f.runway.id).is_some_and(|c| c.centreline));
        if centreline {
            self.centreline_lights(near, active);
        }
        match active {
            Some(Active::Near) => self.approach_lights(near, icao),
            Some(Active::Far) => self.approach_lights(far, icao),
            None => {}
        }
    }

    /// Centreline lights down the strip, coloured for the end being landed towards; white when
    /// no end is flown.
    fn centreline_lights(&mut self, near: &Frame, active: Option<Active>) {
        let length = near.runway.length;
        let strip = Some(near.strip());
        let (size, intensity_cd) = CENTRELINE_LAMP;
        let mut index = 0u32;
        let mut a = 0.5 * CENTRELINE_SPACING;
        while a < length {
            let remaining = match active {
                Some(Active::Near) => Some(length - a),
                Some(Active::Far) => Some(a),
                None => None,
            };
            let colour = match remaining {
                Some(r) if r < CENTRELINE_RED => RED,
                Some(r) if r < CENTRELINE_ALTERNATE && index % 2 == 1 => RED,
                _ => WHITE,
            };
            let (ecef, _) = near.place(a, 0.0, CENTRELINE_LIFT);
            self.lights.push(Light {
                ecef,
                colour,
                size,
                intensity_cd,
                kind: LightKind::Centreline,
                aim: None,
                strip,
            });
            a += CENTRELINE_SPACING;
            index += 1;
        }
    }

    /// Approach lights and the PAPI for the end `frame` lands on at `icao`, as charted.
    fn approach_lights(&mut self, frame: &Frame, icao: &str) {
        let runway = frame.runway;
        let displaced = runway.displaced.unwrap_or(0.0);
        let side = papi_side(icao, &runway.id);
        // Back down the approach, level at the threshold: where the one-way lamps shine.
        let (threshold, _) = frame.place(displaced, 0.0, 0.0);
        let (out, _) = frame.place(displaced - 100.0, 0.0, 0.0);
        let up = geodetic_up(threshold);
        let back = out - threshold;
        let aim = (back - up * back.dot(up)).normalize();
        let (size, intensity_cd) = APPROACH_LAMP;
        let mut lamp = |along: f64, across: f64, kind| {
            let (ecef, _) = frame.place(displaced - along, across, 0.9);
            self.lights.push(Light {
                ecef,
                colour: WHITE,
                size,
                intensity_cd,
                kind,
                aim: Some(aim),
                strip: None,
            });
        };
        let system = charted(icao, &runway.id).map_or(ApproachLights::Malsr, |c| c.approach);
        if system == ApproachLights::Malsr {
            for flasher in 0..RAIL_FLASHERS {
                let along = MALS_BAR_SPACING * f64::from(MALS_BARS + 1 + flasher);
                lamp(along, 0.0, LightKind::Approach(flasher));
            }
        }
        match system {
            ApproachLights::Mals | ApproachLights::Malsr => {
                for bar in 1..=MALS_BARS {
                    let along = MALS_BAR_SPACING * f64::from(bar);
                    let mut centres = vec![0.0];
                    if bar == MALS_CROSSBAR {
                        let outer = MALS_CROSSBAR_HALF - 2.0 * BAR_LAMP_SPACING;
                        centres.extend([-outer, outer]);
                    }
                    for centre in centres {
                        for k in -2..=2 {
                            lamp(along, centre + BAR_LAMP_SPACING * f64::from(k), LightKind::ApproachSteady);
                        }
                    }
                }
            }
        }
        for (index, _) in PAPI_SETTINGS.iter().enumerate() {
            let across = side * (runway.width / 2.0 + 15.0 + 9.0 * index as f64);
            let (ecef, _) = frame.place(displaced + PAPI_OFFSET, across, 0.8);
            let (size, intensity_cd) = PAPI_LAMP;
            let kind = LightKind::Papi(index);
            self.lights.push(Light {
                ecef,
                colour: WHITE,
                size,
                intensity_cd,
                kind,
                aim: Some(aim),
                strip: None,
            });
        }
    }
}

/// The side of the approach `end`'s PAPI stands on at `icao`: -1 left, 1 right.
pub fn papi_side(icao: &str, end: &str) -> f64 {
    if charted(icao, end).is_some_and(|c| c.papi_right) { 1.0 } else { -1.0 }
}

/// The ellipsoid's up at `ecef`: the direction a level glide path is measured from.
pub(crate) fn geodetic_up(ecef: DVec3) -> DVec3 {
    let at = from_ecef(ecef.to_array());
    -DVec3::from(ned_basis(at.lat, at.lon)[2])
}

/// A PAPI unit's colour seen from `eye`: white above its angle, red below, mixing across a tenth
/// of a degree. The angle is measured from the unit's local level, normal to the ellipsoid; the
/// geocentric direction differs from it by up to a fifth of a degree at mid latitudes.
pub fn papi_colour(unit: DVec3, eye: DVec3, index: usize) -> [f32; 3] {
    papi_unit_colour(unit, eye, PAPI_SETTINGS[index.min(3)])
}

/// [`papi_colour`] for a unit set to `setting`, radians over the horizontal.
pub fn papi_unit_colour(unit: DVec3, eye: DVec3, setting: f64) -> [f32; 3] {
    let up = geodetic_up(unit);
    let to = eye - unit;
    let height = to.dot(up);
    let ground = (to.length_squared() - height * height).max(1.0).sqrt();
    let angle = height.atan2(ground) - setting;
    let t = ((angle + 0.05 * DEG) / (0.1 * DEG)).clamp(0.0, 1.0);
    let white = (t * t * (3.0 - 2.0 * t)) as f32;
    [1.0, (0.1 + 0.85 * white).clamp(0.0, 1.0), (0.06 + 0.76 * white).clamp(0.0, 1.0)]
}

/// Feet, in metres: the FAA draws runway numerals in feet.
const FOOT: f64 = 0.3048;
/// A numeral's width and its strokes', metres: 20 ft and 5 ft (FAA AC 150/5340-1, its 60 by 20
/// ft numerals).
const GLYPH_WIDTH: f64 = 20.0 * FOOT;
const GLYPH_STROKE: f64 = 5.0 * FOOT;
/// The radius corners are rounded to, feet, along the strokes' centrelines.
const GLYPH_CORNER_FT: f64 = 5.0;

/// The strokes of a runway numeral or side letter: polylines along the strokes' centrelines, in
/// feet in a 20 by 60 ft box, x to the right and y up it (towards the far end of the runway), the
/// corners rounded. After the FAA's numerals: square-shouldered, with diagonals in the 2, 4 and 7
/// and the R's leg. A first or last point equal to the other closes the stroke.
fn glyph(ch: char) -> Vec<Vec<(f64, f64)>> {
    let (l, r, m, b, t, mid) = (2.5, 17.5, 10.0, 2.5, 57.5, 30.0);
    let strokes: Vec<Vec<(f64, f64)>> = match ch {
        '0' => vec![vec![(l, b), (r, b), (r, t), (l, t), (l, b)]],
        '1' => vec![vec![(m - 5.0, t - 5.0), (m, t), (m, b)]],
        '2' => vec![vec![(l, t - 8.0), (l, t), (r, t), (r, 38.0), (l, 12.0), (l, b), (r, b)]],
        '3' => vec![vec![(l, t), (r, t), (r, b), (l, b)], vec![(m - 3.0, mid), (r, mid)]],
        '4' => vec![vec![(12.5, b), (12.5, t), (l, 20.0), (r, 20.0)]],
        '5' => vec![vec![(r, t), (l, t), (l, mid + 2.0), (r, mid + 2.0), (r, b), (l, b)]],
        '6' => vec![vec![(r, t), (l, t), (l, b), (r, b), (r, mid), (l, mid)]],
        '7' => vec![vec![(l, t), (r, t), (m - 3.0, b)]],
        '8' => vec![vec![(l, b), (r, b), (r, t), (l, t), (l, b)], vec![(l, mid), (r, mid)]],
        '9' => vec![vec![(l, b), (r, b), (r, t), (l, t), (l, mid), (r, mid)]],
        'L' => vec![vec![(l, t), (l, b), (r, b)]],
        'R' => vec![vec![(l, b), (l, t), (r, t), (r, mid), (l, mid)], vec![(8.0, mid), (r, b)]],
        'C' => vec![vec![(r, t), (l, t), (l, b), (r, b)]],
        _ => Vec::new(),
    };
    strokes.into_iter().map(|s| rounded(&s, GLYPH_CORNER_FT)).collect()
}

/// `points` with each corner replaced by an arc of `radius` tangent to its two segments, or a
/// smaller one where a segment is too short to hold it; a closed polyline's closing corner too.
fn rounded(points: &[(f64, f64)], radius: f64) -> Vec<(f64, f64)> {
    let closed = points.len() > 3 && points.first() == points.last();
    let corners: Vec<(f64, f64)> = if closed { points[..points.len() - 1].to_vec() } else { points.to_vec() };
    let n = corners.len();
    let mut out = Vec::new();
    for i in 0..n {
        let p = corners[i];
        let ends = !closed && (i == 0 || i == n - 1);
        if ends {
            out.push(p);
            continue;
        }
        let (a, c) = (corners[(i + n - 1) % n], corners[(i + 1) % n]);
        let (u, v) = ((a.0 - p.0, a.1 - p.1), (c.0 - p.0, c.1 - p.1));
        let (lu, lv) = ((u.0 * u.0 + u.1 * u.1).sqrt(), (v.0 * v.0 + v.1 * v.1).sqrt());
        let (u, v) = ((u.0 / lu, u.1 / lu), (v.0 / lv, v.1 / lv));
        // The angle between the two segments at the corner, and how far from it the arc starts.
        let angle = (u.0 * v.0 + u.1 * v.1).clamp(-1.0, 1.0).acos();
        // Straight on, nothing to round; sharper than about 55 degrees (the 4's top, the 1's
        // flag), an arc would pull far back along both strokes, so the corner stays sharp.
        if !(0.95..=3.0).contains(&angle) {
            out.push(p);
            continue;
        }
        let reach = (radius / (angle / 2.0).tan()).min(0.45 * lu.min(lv));
        let r = reach * (angle / 2.0).tan();
        let (s, e) = ((p.0 + u.0 * reach, p.1 + u.1 * reach), (p.0 + v.0 * reach, p.1 + v.1 * reach));
        // The arc's centre lies along the corner's bisector.
        let bisector = ((u.0 + v.0) / 2.0, (u.1 + v.1) / 2.0);
        let lb = (bisector.0 * bisector.0 + bisector.1 * bisector.1).sqrt();
        let centre_distance = r / (angle / 2.0).sin();
        let centre = (p.0 + bisector.0 / lb * centre_distance, p.1 + bisector.1 / lb * centre_distance);
        let (a0, a1) = ((s.1 - centre.1).atan2(s.0 - centre.0), (e.1 - centre.1).atan2(e.0 - centre.0));
        let mut sweep = a1 - a0;
        if sweep > std::f64::consts::PI {
            sweep -= std::f64::consts::TAU;
        } else if sweep < -std::f64::consts::PI {
            sweep += std::f64::consts::TAU;
        }
        const PIECES: u32 = 6;
        for k in 0..=PIECES {
            let angle = a0 + sweep * f64::from(k) / f64::from(PIECES);
            out.push((centre.0 + r * angle.cos(), centre.1 + r * angle.sin()));
        }
    }
    if closed {
        out.push(out[0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSurface};

    use super::*;

    fn position(v: &Vertex) -> DVec3 {
        glam::Vec3::from(v.position).as_dvec3()
    }

    /// Level ground 2 000 m above the ellipsoid.
    #[derive(Debug)]
    struct Flat;

    impl TerrainSampler for Flat {
        fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
            TerrainSample {
                height_ellipsoid: 2_000.0,
                height_msl: 2_000.0,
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

    fn airport() -> Airport {
        // A 2 000 m runway due north, like KJAC's 01/19.
        let lat = 43.6 * DEG;
        let lon = -110.74 * DEG;
        let north = 2_000.0 / 6_367_000.0;
        Airport {
            icao: "TEST".into(),
            name: "Test field".into(),
            lat,
            lon,
            elevation: 2_000.0,
            runways: vec![Runway {
                id: "01".into(),
                lat,
                lon,
                end_lat: lat + north,
                end_lon: lon,
                elevation: 2_000.0,
                end_elevation: 2_000.0,
                width: 45.0,
                length: 2_000.0,
                heading: 0.0,
                displaced: None,
                undulation: None,
                dress: None,
            }],
        }
    }

    #[test]
    fn reciprocals_swap_the_heading_and_the_side() {
        assert_eq!(reciprocal("01"), "19");
        assert_eq!(reciprocal("19"), "01");
        assert_eq!(reciprocal("18R"), "36L");
        assert_eq!(reciprocal("09L"), "27R");
        assert_eq!(reciprocal("36C"), "18C");
    }

    #[test]
    fn every_runway_is_paved_painted_and_lit_and_the_approach_end_has_its_aids() {
        let flown = Geometry::build(&airport(), Some("01"), &Flat);
        let count = |kind: fn(&LightKind) -> bool| flown.lights.iter().filter(|l| kind(&l.kind)).count();
        // Edge lights every 60 m, both sides: 34 stations.
        assert_eq!(count(|k| *k == LightKind::Edge), 68);
        assert_eq!(count(|k| matches!(k, LightKind::Approach(_))), 5);
        assert_eq!(count(|k| *k == LightKind::ApproachSteady), 45);
        assert_eq!(count(|k| matches!(k, LightKind::Papi(_))), 4);
        assert!(flown.lights.iter().any(|l| l.kind == LightKind::End && l.colour == RED));
        let other = Geometry::build(&airport(), Some("27"), &Flat);
        assert_eq!(
            other
                .lights
                .iter()
                .filter(|l| matches!(l.kind, LightKind::Papi(_) | LightKind::Approach(_)))
                .count(),
            0
        );
        // The asphalt lies just over the surface and the paint just over the asphalt, everywhere.
        let altitude =
            |v: &Vertex| vfs_core::geodesy::from_ecef((flown.anchor + position(v)).to_array()).altitude;
        for v in &flown.vertices {
            let lift = altitude(v) - 2_000.0;
            let expected = if v.paint > 0.5 { PAINT_LIFT } else { ASPHALT_LIFT };
            assert!((lift - expected).abs() < 0.01, "lift {lift}, expected {expected}");
        }
        assert_eq!(flown.indices.len() % 3, 0);
        assert!(flown.indices.iter().all(|i| (*i as usize) < flown.vertices.len()));
    }

    #[test]
    fn the_papi_shows_two_white_two_red_on_the_glide_path() {
        // Both directions of a north-south runway, where geocentric and geodetic up differ most
        // along the approach: about 0.19 degrees at this latitude.
        let both = Airport {
            runways: vec![airport().runways[0].clone(), reversed(&airport().runways[0])],
            ..airport()
        };
        for (id, back) in [("01", -1.0), ("19", 1.0)] {
            let flown = Geometry::build(&both, Some(id), &Flat);
            let units: Vec<DVec3> = flown
                .lights
                .iter()
                .filter(|l| matches!(l.kind, LightKind::Papi(_)))
                .map(|l| l.ecef)
                .collect();
            assert_eq!(units.len(), 4);
            // From 3 km out on the approach, at the angle given above the local level of the
            // PAPI's first unit.
            let at = |angle: f64| {
                let unit = units[0];
                let at = vfs_core::geodesy::from_ecef(unit.to_array());
                let [north, _, down] = ned_basis(at.lat, at.lon).map(DVec3::from_array);
                unit + north * back * 3_000.0 - down * 3_000.0 * f64::tan(angle)
            };
            let whites = |eye: DVec3| {
                units.iter().enumerate().filter(|(i, u)| papi_colour(**u, eye, *i)[1] > 0.5).count()
            };
            for (angle, expected) in [(3.0, 2), (3.0 + 0.12, 2), (3.0 - 0.12, 2), (4.0, 4), (2.0, 0)] {
                assert_eq!(whites(at(angle * DEG)), expected, "runway {id} at {angle} degrees");
            }
        }
    }

    /// Each end's PAPI stands left of its approach unless the chart puts it on the right. On a
    /// north-south runway that is west for 01 and east for 19, and west for both at KJAC.
    #[test]
    fn the_papi_stands_on_the_charted_side_of_each_approach() {
        let both = Airport {
            runways: vec![airport().runways[0].clone(), reversed(&airport().runways[0])],
            ..airport()
        };
        let kjac = Airport { icao: "KJAC".into(), ..both.clone() };
        let centre = both.runways[0].lon;
        for (field, id, east) in
            [(&both, "01", false), (&both, "19", true), (&kjac, "01", false), (&kjac, "19", false)]
        {
            let units: Vec<f64> = Geometry::build(field, Some(id), &Flat)
                .lights
                .iter()
                .filter(|l| matches!(l.kind, LightKind::Papi(_)))
                .map(|l| vfs_core::geodesy::from_ecef(l.ecef.to_array()).lon - centre)
                .collect();
            assert_eq!(units.len(), 4);
            assert!(units.iter().all(|&d| (d > 0.0) == east), "{} {id}: {units:?}", field.icao);
            // Nearest the runway first, 9 m apart, whichever side.
            assert!(units.windows(2).all(|w| w[1].abs() > w[0].abs()), "{} {id}", field.icao);
        }
        assert_eq!(papi_side("kjac", "19"), 1.0);
        assert_eq!(papi_side("KJAC", "01"), -1.0);
        assert_eq!(papi_side("KBOS", "19"), -1.0);
    }

    /// KJAC's two ends, charted MALS, get its steady 1,400 ft system with the 1,000 ft crossbar
    /// and no flashers; an uncharted field gets MALSR, the same with five flashers beyond it.
    #[test]
    fn kjac_lands_on_its_charted_mals_and_an_uncharted_field_on_malsr() {
        let kjac = vfs_world::airports::find_airport("KJAC").unwrap();
        for end in ["01", "19"] {
            let flown = Geometry::build(&kjac, Some(end), &Flat);
            let of = |kind: LightKind| flown.lights.iter().filter(move |l| l.kind == kind);
            assert_eq!(of(LightKind::ApproachSteady).count(), 7 * 5 + 2 * 5, "runway {end}");
            assert!(flown.lights.iter().all(|l| !matches!(l.kind, LightKind::Approach(_))));
            // Distances from the middle of the threshold bar being landed over.
            let bar: Vec<DVec3> = of(LightKind::Threshold).map(|l| l.ecef).collect();
            let threshold = bar.iter().sum::<DVec3>() / bar.len() as f64;
            let out: Vec<f64> = of(LightKind::ApproachSteady).map(|l| l.ecef.distance(threshold)).collect();
            let farthest = out.iter().cloned().fold(0.0, f64::max);
            assert!((farthest - 7.0 * MALS_BAR_SPACING).abs() < 0.5, "runway {end}: {farthest} m");
            let crossbar = out.iter().filter(|d| (**d - 5.0 * MALS_BAR_SPACING).abs() < 1.0).count();
            assert_eq!(crossbar, 15, "runway {end}");
        }
        // An uncharted field gets MALSR: the same MALS and five flashers from 1,600 to 2,400 ft.
        let uncharted = Geometry::build(&airport(), Some("01"), &Flat);
        let of = |kind: fn(&LightKind) -> bool| uncharted.lights.iter().filter(move |l| kind(&l.kind));
        assert_eq!(of(|k| *k == LightKind::ApproachSteady).count(), 45);
        assert!(of(|k| *k == LightKind::Centreline).next().is_none());
        let bar: Vec<DVec3> = of(|k| *k == LightKind::Threshold).map(|l| l.ecef).collect();
        let threshold = bar.iter().sum::<DVec3>() / bar.len() as f64;
        let mut flashers: Vec<(u32, f64)> = of(|k| matches!(k, LightKind::Approach(_)))
            .map(|l| (if let LightKind::Approach(n) = l.kind { n } else { 0 }, l.ecef.distance(threshold)))
            .collect();
        flashers.sort_by_key(|f| f.0);
        assert_eq!(flashers.len(), 5);
        for (i, (n, out)) in flashers.iter().enumerate() {
            assert_eq!(*n, i as u32);
            let expected = MALS_BAR_SPACING * (8 + i) as f64;
            assert!((out - expected).abs() < 0.5, "flasher {n} at {out} m, not {expected}");
        }
    }

    /// Centreline lights every 50 ft down KJAC's runway: landing on 19 they are white, then
    /// alternate red and white from 3,000 ft to go and are red for the last 1,000 ft; with no end
    /// flown they are all white.
    #[test]
    fn kjac_centreline_lights_turn_red_towards_the_end_being_landed_towards() {
        let kjac = vfs_world::airports::find_airport("KJAC").unwrap();
        let flown = Geometry::build(&kjac, Some("19"), &Flat);
        let ends: Vec<DVec3> =
            flown.lights.iter().filter(|l| l.kind == LightKind::End).map(|l| l.ecef).collect();
        let end = ends.iter().sum::<DVec3>() / ends.len() as f64;
        let mut lights: Vec<(f64, [f32; 3])> = flown
            .lights
            .iter()
            .filter(|l| l.kind == LightKind::Centreline)
            .map(|l| (l.ecef.distance(end), l.colour))
            .collect();
        lights.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!((120..=130).contains(&lights.len()), "{} centreline lights", lights.len());
        for pair in lights.windows(2) {
            assert!((pair[1].0 - pair[0].0 - CENTRELINE_SPACING).abs() < 0.05);
        }
        for (i, &(to_go, colour)) in lights.iter().enumerate() {
            if to_go < CENTRELINE_RED - 1.0 {
                assert_eq!(colour, RED, "{to_go} m to go");
            } else if to_go > CENTRELINE_ALTERNATE + 1.0 {
                assert_eq!(colour, WHITE, "{to_go} m to go");
            } else if to_go > CENTRELINE_RED + 1.0 && to_go < CENTRELINE_ALTERNATE - 1.0 {
                let next = lights[i + 1].1;
                assert_ne!(colour, next, "{to_go} m to go: no alternation");
            }
        }
        let idle = Geometry::build(&kjac, None, &Flat);
        let idle: Vec<_> = idle.lights.iter().filter(|l| l.kind == LightKind::Centreline).collect();
        assert_eq!(idle.len(), lights.len());
        assert!(idle.iter().all(|l| l.colour == WHITE));
    }

    /// A one-way lamp gives its full light within its inner angle of its aim, none beyond its
    /// outer one or behind it, and all of it to an eye straight above.
    #[test]
    fn a_one_way_lamp_shows_only_inside_its_beam() {
        let (lat, lon) = (43.6 * DEG, -110.74 * DEG);
        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let light = DVec3::from(to_ecef(lat, lon, 1_950.0));
        let at = |degrees: f64| {
            let a = degrees * DEG;
            light + (north * a.cos() + east * a.sin()) * 1_000.0 - down * 50.0
        };
        assert_eq!(beam(north, light, at(0.0), PAPI_BEAM), 1.0);
        assert_eq!(beam(north, light, at(-9.0), PAPI_BEAM), 1.0);
        let half = beam(north, light, at(17.5), PAPI_BEAM);
        assert!(half > 0.3 && half < 0.7, "{half}");
        assert_eq!(beam(north, light, at(26.0), PAPI_BEAM), 0.0);
        assert_eq!(beam(north, light, at(180.0), PAPI_BEAM), 0.0);
        assert!(beam(north, light, at(20.0), APPROACH_BEAM) > 0.5, "approach lights spread wider");
        assert_eq!(beam(north, light, light - down * 300.0, PAPI_BEAM), 1.0);
    }

    /// At KJAC the PAPI and MALS lamps shine back down the approach to the end being flown; the
    /// threshold bar's green faces the approach and the end bar's red the runway, each dark from
    /// behind; every other light shines all round.
    #[test]
    fn kjacs_papi_and_approach_lights_aim_down_the_approach() {
        let kjac = vfs_world::airports::find_airport("KJAC").unwrap();
        for end in ["01", "19"] {
            let flown = Geometry::build(&kjac, Some(end), &Flat);
            let r = kjac.runways.iter().find(|r| r.id == end).unwrap();
            // 3 km out on the extended centreline, at 150 m.
            let threshold = DVec3::from(to_ecef(r.lat, r.lon, 1_950.0));
            let along = (DVec3::from(to_ecef(r.end_lat, r.end_lon, 1_950.0)) - threshold).normalize();
            let eye = threshold - along * 3_000.0 + threshold.normalize() * 150.0;
            for light in &flown.lights {
                match light.kind {
                    LightKind::Papi(_) | LightKind::ApproachSteady => {
                        let aim = light.aim.expect("a one-way lamp");
                        assert!((aim.length() - 1.0).abs() < 1e-9);
                        assert_eq!(beam(aim, light.ecef, eye, PAPI_BEAM), 1.0, "runway {end}");
                        // From the far end of the runway, looking back, it is dark.
                        let behind = DVec3::from(to_ecef(r.end_lat, r.end_lon, 1_952.0));
                        assert_eq!(beam(aim, light.ecef, behind, APPROACH_BEAM), 0.0, "runway {end}");
                    }
                    LightKind::Threshold | LightKind::End => {
                        let aim = light.aim.expect("a split lens");
                        // From the approach both show: the green bar ahead, the red one beyond.
                        assert_eq!(beam(aim, light.ecef, eye, BAR_BEAM), 1.0, "runway {end}");
                        // From the far end looking back the green bar is dark; from beyond the
                        // far end the red one is.
                        let (from, name) = if light.kind == LightKind::Threshold {
                            (DVec3::from(to_ecef(r.end_lat, r.end_lon, 1_952.0)), "threshold")
                        } else {
                            (DVec3::from(to_ecef(r.end_lat, r.end_lon, 1_952.0)) + along * 500.0, "end")
                        };
                        assert_eq!(beam(aim, light.ecef, from, BAR_BEAM), 0.0, "{name} bar, runway {end}");
                    }
                    _ => assert_eq!(light.aim, None, "{:?}", light.kind),
                }
            }
        }
    }

    #[test]
    fn a_runway_listed_from_both_ends_is_built_once() {
        let single = airport();
        let both =
            Airport { runways: vec![single.runways[0].clone(), reversed(&single.runways[0])], ..airport() };
        assert_eq!(strips(&both.runways).len(), 1);
        for approach in [None, Some("01"), Some("19")] {
            let one = Geometry::build(&single, approach, &Flat);
            let two = Geometry::build(&both, approach, &Flat);
            assert_eq!(one.vertices.len(), two.vertices.len(), "{approach:?}");
            assert_eq!(one.indices.len(), two.indices.len(), "{approach:?}");
            assert_eq!(one.lights.len(), two.lights.len(), "{approach:?}");
        }
        // The strip being flown shows red at its far end and no green there.
        for approach in ["01", "19"] {
            let flown = Geometry::build(&both, Some(approach), &Flat);
            let red: Vec<DVec3> = flown.lights.iter().filter(|l| l.colour == RED).map(|l| l.ecef).collect();
            assert!(!red.is_empty(), "{approach}");
            for light in flown.lights.iter().filter(|l| l.colour == GREEN) {
                let nearest = red.iter().map(|r| r.distance(light.ecef)).fold(f64::INFINITY, f64::min);
                assert!(nearest > 100.0, "{approach}: a green fixture {nearest} m from the red end");
            }
            assert_eq!(flown.lights.iter().filter(|l| matches!(l.kind, LightKind::Papi(_))).count(), 4);
        }
        // Not flown, both thresholds are green and nothing is red or amber.
        let idle = Geometry::build(&both, None, &Flat);
        assert!(idle.lights.iter().all(|l| l.colour != RED && l.colour != AMBER));
        assert_eq!(idle.lights.iter().filter(|l| l.kind == LightKind::Threshold).count(), 2 * 16);
    }

    /// Every numeral and side letter has strokes, their centrelines inside the 20 by 60 ft box
    /// with half a stroke to spare, so the painted numeral is 20 by 60 ft at most; and a corner's
    /// rounding stays between its strokes' ends.
    #[test]
    fn numerals_fill_the_faa_box_and_no_more() {
        for ch in "0123456789LRC".chars() {
            let strokes = glyph(ch);
            assert!(!strokes.is_empty(), "{ch}");
            let points: Vec<(f64, f64)> = strokes.iter().flatten().copied().collect();
            for &(x, y) in &points {
                assert!(
                    (2.5 - 1e-9..=17.5 + 1e-9).contains(&x) && (2.5 - 1e-9..=57.5 + 1e-9).contains(&y),
                    "{ch}: {x}, {y}"
                );
            }
            let (low, high) =
                points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
            assert!(low < 3.0 && high > 57.0, "{ch} doesn't span the box's height: {low}..{high}");
        }
        // A square corner of 5 ft radius starts and ends 5 ft from the corner, and its middle
        // lies 5 ft from the arc's centre.
        let corner = rounded(&[(0.0, 20.0), (0.0, 0.0), (20.0, 0.0)], 5.0);
        assert_eq!(corner.first(), Some(&(0.0, 20.0)));
        let arc = &corner[1..corner.len() - 1];
        assert!((arc[0].1 - 5.0).abs() < 1e-9 && (arc[arc.len() - 1].0 - 5.0).abs() < 1e-9, "{arc:?}");
        assert!(arc.iter().all(|p| ((p.0 - 5.0).hypot(p.1 - 5.0) - 5.0).abs() < 1e-9));
    }

    #[test]
    fn designators_match_with_or_without_a_leading_zero_and_distinct_runways_stay_apart() {
        assert!(same_end("6L", "06L") && same_end("24R", "24R") && !same_end("6L", "6R"));
        let runway = airport().runways[0].clone();
        let mut klax = runway.clone();
        klax.id = "6L".into();
        let mut other = reversed(&runway);
        other.id = "24R".into();
        assert_eq!(strips(&[klax.clone(), other]).len(), 1);
        // A parallel runway 300 m east with the reciprocal's name is a different strip.
        let mut parallel = reversed(&runway);
        parallel.id = "24R".into();
        let east = 300.0 / (6_378_137.0 * runway.lat.cos());
        parallel.lon += east;
        parallel.end_lon += east;
        assert_eq!(strips(&[klax, parallel]).len(), 2);
    }
}
