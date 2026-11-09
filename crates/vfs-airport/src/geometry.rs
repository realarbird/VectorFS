//! Runway geometry on the physics surface: the asphalt strip, its paint and its lights. A port of
//! the web build's `runwayGeometry.ts` and `runwayScene.ts`, extended from the selected runway to
//! every runway at the airport.

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use vfs_core::geodesy::{from_ecef, ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_core::types::{TerrainQuality, TerrainSampler};
use vfs_world::airports::{Airport, Runway, metres_per_radian};

mod taxiways;

pub use taxiways::{BLUE, TaxiwayPlan};

/// Longest edge of the asphalt mesh along the runway, short enough to follow patch crossings.
const SURFACE_SPACING: f64 = 10.0;
const SURFACE_COLUMNS: u32 = 8;
/// Longest painted quad; a single quad down a 3 km runway would sag below the curved surface.
const PAINT_SPACING: f64 = 20.0;
/// The asphalt sits just above the terrain's own drape of the same surface, and the paint above it.
const ASPHALT_LIFT: f64 = 0.02;
const PAINT_LIFT: f64 = 0.035;
const EDGE_SPACING: f64 = 60.0;
pub const PAPI_OFFSET: f64 = 300.0;
/// Runway ends whose PAPI stands right of the approach, as the FAA Chart Supplement lists them
/// (`PAPI(P4R)`). Every other end has its PAPI on the left (`P4L`), the usual side. At KJAC that
/// puts both ends' PAPIs west of the runway, clear of taxiway A: RWY 01 is P4L, RWY 19 is P4R.
const PAPI_ON_RIGHT: &[(&str, &str)] = &[("KJAC", "19")];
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
    /// 0 asphalt, 1 white paint, 2 yellow paint.
    pub paint: f32,
    /// Up, ECEF axes.
    pub normal: [f32; 3],
    pub _pad: f32,
}

/// What a vertex is: bare asphalt, or white runway or yellow taxiway paint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Paint {
    None,
    White,
    Yellow,
}

impl Paint {
    fn value(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::White => 1.0,
            Self::Yellow => 2.0,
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
    /// Bar `n` of the approach lights, counted outward from the threshold.
    Approach(u32),
    /// PAPI unit `n`, nearest the runway first.
    Papi(usize),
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
}

/// Maps runway coordinates (metres along from its start, across to the right, lift above the
/// surface) onto the physics surface, as ECEF.
struct Frame<'a> {
    runway: &'a Runway,
    surface: &'a dyn TerrainSampler,
    dir: (f64, f64),
    right: (f64, f64),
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
        Self { runway, surface, dir, right }
    }

    fn place(&self, along: f64, across: f64, lift: f64) -> (DVec3, DVec3) {
        let lat = self.runway.lat + self.dir.0 * along + self.right.0 * across;
        let lon = self.runway.lon + self.dir.1 * along + self.right.1 * across;
        on_surface(self.surface, lat, lon, lift, self.runway.elevation)
    }
}

/// A point `lift` metres over the surface, and the geocentric up there. Until the surface has a
/// height for it, the point is laid at `elevation` above the geoid; the app lays everything again
/// every 2 s while tiles stream.
fn on_surface(surface: &dyn TerrainSampler, lat: f64, lon: f64, lift: f64, elevation: f64) -> (DVec3, DVec3) {
    let sample = surface.sample(lat, lon);
    let height = if sample.quality != TerrainQuality::Stale && sample.height_ellipsoid.is_finite() {
        sample.height_ellipsoid
    } else {
        elevation + surface.geoid(lat, lon)
    };
    let up = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
    (DVec3::from(to_ecef(lat, lon, height + lift)), up)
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
/// its start.
fn reciprocal_entry(a: &Runway, b: &Runway) -> bool {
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
        for strip in strips(&airport.runways) {
            let near = Frame::new(&strip.near, surface);
            let far = Frame::new(&strip.far, surface);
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

    fn vertex(&mut self, (ecef, up): (DVec3, DVec3), paint: Paint) -> u32 {
        let index = self.vertices.len() as u32;
        self.vertices.push(Vertex {
            position: (ecef - self.anchor).as_vec3().to_array(),
            paint: paint.value(),
            normal: up.as_vec3().to_array(),
            _pad: 0.0,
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
                self.vertex(frame.place(along, across, ASPHALT_LIFT), Paint::None);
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
            self.vertex(frame.place(along, c0, PAINT_LIFT), Paint::White);
            self.vertex(frame.place(along, c1, PAINT_LIFT), Paint::White);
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

    /// Runway numbers and their side letter, as blocks on a 3-wide, 5-tall grid, read by an
    /// aircraft landing in the `sign` direction. 18 m tall, as FAA designators are.
    fn designator(&mut self, frame: &Frame, text: &str, along: f64, sign: f64) {
        let (number, side): (String, String) = text.chars().partition(char::is_ascii_digit);
        let cell_along = 18.0 / 5.0;
        let cell_across = 1.5;
        let glyph = 3.0 * cell_across;
        let gap = 1.5;
        let draw = |frame: &Frame, geometry: &mut Self, ch: char, start: f64, centre: f64| {
            for (row, bits) in font(ch).iter().enumerate() {
                for col in 0..3 {
                    if bits & (0b100 >> col) == 0 {
                        continue;
                    }
                    // Rows run from the top of the glyph, which faces the far end of the runway.
                    let a0 = start + sign * (18.0 - (row as f64 + 1.0) * cell_along);
                    let a1 = a0 + sign * cell_along;
                    let c0 = sign * (centre - glyph / 2.0 + col as f64 * cell_across);
                    let c1 = c0 + sign * cell_across;
                    geometry.quad(frame, a0.min(a1), a0.max(a1), c0.min(c1), c0.max(c1));
                }
            }
        };
        let digits: Vec<char> = number.chars().collect();
        let width = digits.len() as f64 * glyph + (digits.len().saturating_sub(1)) as f64 * gap;
        for (i, ch) in digits.iter().enumerate() {
            let centre = -width / 2.0 + glyph / 2.0 + i as f64 * (glyph + gap);
            draw(frame, self, *ch, along, centre);
        }
        // The side letter goes beyond the numbers, further down the runway.
        if let Some(letter) = side.chars().next() {
            draw(frame, self, letter, along + sign * 24.0, 0.0);
        }
    }

    /// Edge lights down both sides, and each end's threshold bar. On the strip being flown, the
    /// last 600 m of edge lights are amber, its far end shows red instead of the other end's green
    /// threshold, and its own end gets approach lights and a PAPI.
    fn runway_lights(&mut self, near: &Frame, far: &Frame, active: Option<Active>, icao: &str) {
        let runway = near.runway;
        let half = runway.width / 2.0 + 3.0;
        let length = runway.length;
        let add = |geometry: &mut Self, (ecef, _): (DVec3, DVec3), colour, kind| {
            let (size, intensity_cd) = RUNWAY_LAMP;
            geometry.lights.push(Light { ecef, colour, size, intensity_cd, kind });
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
                add(self, near.place(a, side * half, 0.45), colour, LightKind::Edge);
            }
            a += EDGE_SPACING;
        }
        for (frame, end) in [(near, Active::Near), (far, Active::Far)] {
            let mut c = -half;
            while c <= half {
                if active.is_none_or(|flown| flown == end) {
                    let threshold = frame.runway.displaced.unwrap_or(0.0);
                    add(self, frame.place(threshold, c, 0.4), GREEN, LightKind::Threshold);
                }
                if active == Some(end) {
                    add(self, frame.place(length + 1.0, c, 0.4), RED, LightKind::End);
                }
                c += 3.2;
            }
        }
        match active {
            Some(Active::Near) => self.approach_lights(near, papi_side(icao, &near.runway.id)),
            Some(Active::Far) => self.approach_lights(far, papi_side(icao, &far.runway.id)),
            None => {}
        }
    }

    /// Approach lights and the PAPI for the end `frame` lands on, its PAPI on `side` of the
    /// approach (-1 left, 1 right).
    fn approach_lights(&mut self, frame: &Frame, side: f64) {
        let runway = frame.runway;
        let displaced = runway.displaced.unwrap_or(0.0);
        for bar in 0..12u32 {
            let distance = 60.0 * f64::from(bar + 1);
            for k in -2..=2 {
                let (ecef, _) = frame.place(displaced - distance, 3.0 * f64::from(k), 0.9);
                let (size, intensity_cd) = APPROACH_LAMP;
                let kind = LightKind::Approach(bar);
                self.lights.push(Light { ecef, colour: WHITE, size, intensity_cd, kind });
            }
        }
        for (index, _) in PAPI_SETTINGS.iter().enumerate() {
            let across = side * (runway.width / 2.0 + 15.0 + 9.0 * index as f64);
            let (ecef, _) = frame.place(displaced + PAPI_OFFSET, across, 0.8);
            let (size, intensity_cd) = PAPI_LAMP;
            let kind = LightKind::Papi(index);
            self.lights.push(Light { ecef, colour: WHITE, size, intensity_cd, kind });
        }
    }
}

/// The side of the approach `end`'s PAPI stands on at `icao`: -1 left, 1 right.
pub fn papi_side(icao: &str, end: &str) -> f64 {
    let right =
        PAPI_ON_RIGHT.iter().any(|(airport, id)| airport.eq_ignore_ascii_case(icao) && same_end(id, end));
    if right { 1.0 } else { -1.0 }
}

/// The ellipsoid's up at `ecef`: the direction a level glide path is measured from.
fn geodetic_up(ecef: DVec3) -> DVec3 {
    let at = from_ecef(ecef.to_array());
    -DVec3::from(ned_basis(at.lat, at.lon)[2])
}

/// A PAPI unit's colour seen from `eye`: white above its angle, red below, mixing across a tenth
/// of a degree. The angle is measured from the unit's local level, normal to the ellipsoid; the
/// geocentric direction differs from it by up to a fifth of a degree at mid latitudes.
pub fn papi_colour(unit: DVec3, eye: DVec3, index: usize) -> [f32; 3] {
    let up = geodetic_up(unit);
    let to = eye - unit;
    let height = to.dot(up);
    let ground = (to.length_squared() - height * height).max(1.0).sqrt();
    let angle = height.atan2(ground) - PAPI_SETTINGS[index.min(3)];
    let t = ((angle + 0.05 * DEG) / (0.1 * DEG)).clamp(0.0, 1.0);
    let white = (t * t * (3.0 - 2.0 * t)) as f32;
    [1.0, (0.1 + 0.85 * white).clamp(0.0, 1.0), (0.06 + 0.76 * white).clamp(0.0, 1.0)]
}

/// Block glyphs, three columns of bits per row, top row first.
fn font(ch: char) -> [u8; 5] {
    match ch {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b011, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'C' => [0b111, 0b100, 0b100, 0b100, 0b111],
        _ => [0; 5],
    }
}

#[cfg(test)]
mod tests {
    use vfs_core::types::{TerrainSample, TerrainSurface};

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
        assert_eq!(count(|k| matches!(k, LightKind::Approach(_))), 60);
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
