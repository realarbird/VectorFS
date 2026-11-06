//! Runway geometry on the physics surface: the asphalt strip, its paint and its lights. A port of
//! the web build's `runwayGeometry.ts` and `runwayScene.ts`, extended from the selected runway to
//! every runway at the airport.

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use vfs_core::geodesy::to_ecef;
use vfs_core::math::DEG;
use vfs_core::types::{TerrainQuality, TerrainSampler};
use vfs_world::airports::{Airport, Runway};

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
    /// 0 asphalt, 1 paint.
    pub paint: f32,
    /// Up, ECEF axes.
    pub normal: [f32; 3],
    pub _pad: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightKind {
    Edge,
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
    pub colour: [f32; 3],
    /// Fixture size, metres.
    pub size: f32,
    pub kind: LightKind,
}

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
        let sample = self.surface.sample(lat, lon);
        let height = if sample.quality != TerrainQuality::Stale && sample.height_ellipsoid.is_finite() {
            sample.height_ellipsoid
        } else {
            self.runway.elevation + self.surface.geoid(lat, lon)
        };
        let up = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
        (DVec3::from(to_ecef(lat, lon, height + lift)), up)
    }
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

impl Geometry {
    /// Every runway at `airport`, approach lights and PAPI on `approach`'s end.
    pub fn build(airport: &Airport, approach: Option<&str>, surface: &dyn TerrainSampler) -> Self {
        let Some(first) = airport.runways.first() else { return Self::default() };
        let anchor =
            DVec3::from(to_ecef(first.lat, first.lon, first.elevation + surface.geoid(first.lat, first.lon)));
        let mut geometry = Self { anchor, ..Self::default() };
        for runway in &airport.runways {
            let frame = Frame::new(runway, surface);
            geometry.surface(&frame);
            geometry.markings(&frame);
            geometry.runway_lights(&frame, approach == Some(runway.id.as_str()));
        }
        // An approach to the reciprocal end flies the same runway the other way.
        if let Some(id) = approach
            && !airport.runways.iter().any(|r| r.id == id)
            && let Some(runway) = airport.runways.iter().find(|r| reciprocal(&r.id) == id)
        {
            let reversed = Runway {
                id: id.to_owned(),
                lat: runway.end_lat,
                lon: runway.end_lon,
                end_lat: runway.lat,
                end_lon: runway.lon,
                elevation: runway.end_elevation,
                end_elevation: runway.elevation,
                displaced: None,
                ..runway.clone()
            };
            let frame = Frame::new(&reversed, surface);
            geometry.approach_lights(&frame);
        }
        geometry
    }

    fn vertex(&mut self, (ecef, up): (DVec3, DVec3), paint: bool) -> u32 {
        let index = self.vertices.len() as u32;
        self.vertices.push(Vertex {
            position: (ecef - self.anchor).as_vec3().to_array(),
            paint: f32::from(u8::from(paint)),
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
                self.vertex(frame.place(along, across, ASPHALT_LIFT), false);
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
            self.vertex(frame.place(along, c0, PAINT_LIFT), true);
            self.vertex(frame.place(along, c1, PAINT_LIFT), true);
            if i < pieces {
                let a = base + i * 2;
                self.indices.extend([a, a + 1, a + 2, a + 1, a + 3, a + 2]);
            }
        }
    }

    fn markings(&mut self, frame: &Frame) {
        let runway = frame.runway;
        let half = runway.width / 2.0;
        let displaced = runway.displaced.unwrap_or(0.0);
        let length = runway.length;
        for (from, sign) in [(displaced, 1.0), (length, -1.0)] {
            let stripes = ((runway.width / 7.0).floor() as u32).max(4);
            for s in 0..stripes {
                let c = -half + 3.0 + (2.0 * half - 6.0) * (f64::from(s) + 0.5) / f64::from(stripes);
                self.quad(frame, from + sign * 6.0, from + sign * 36.0, c - 0.9, c + 0.9);
            }
            for distance in [150.0f64, 300.0, 450.0, 600.0, 750.0, 900.0] {
                let lateral = (half - 4.0).min(9.0);
                let bars = if distance == 300.0 { 1 } else { 3 - ((distance / 300.0).floor() as u32).min(2) };
                for b in 0..bars {
                    for side in [-1.0, 1.0] {
                        let inner = side * (lateral + f64::from(b) * 2.8);
                        let outer = side * (lateral + f64::from(b) * 2.8 + 1.8);
                        self.quad(
                            frame,
                            from + sign * distance,
                            from + sign * (distance + 22.5),
                            inner,
                            outer,
                        );
                    }
                }
            }
            self.quad(frame, from + sign * 300.0, from + sign * 345.0, -half * 0.42, -half * 0.42 + 8.0);
            self.quad(frame, from + sign * 300.0, from + sign * 345.0, half * 0.42 - 8.0, half * 0.42);
        }
        let mut a = displaced + 100.0;
        while a < length - 130.0 {
            self.quad(frame, a, a + 36.0, -0.45, 0.45);
            a += 60.0;
        }
        for side in [-1.0, 1.0] {
            self.quad(frame, 0.0, length, side * (half - 0.9), side * (half - 0.2));
        }
        self.designator(frame, &runway.id, displaced + 44.0, 1.0);
        self.designator(frame, &reciprocal(&runway.id), length - 44.0, -1.0);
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

    fn runway_lights(&mut self, frame: &Frame, active: bool) {
        let runway = frame.runway;
        let half = runway.width / 2.0 + 3.0;
        let length = runway.length;
        let displaced = runway.displaced.unwrap_or(0.0);
        let add = |geometry: &mut Self, (ecef, _): (DVec3, DVec3), colour, size, kind| {
            geometry.lights.push(Light { ecef, colour, size, kind });
        };
        let mut a = 0.0;
        while a <= length {
            for side in [-1.0, 1.0] {
                let colour = if active && length - a < 600.0 { AMBER } else { WHITE };
                add(self, frame.place(a, side * half, 0.45), colour, 1.8, LightKind::Edge);
            }
            a += EDGE_SPACING;
        }
        let mut c = -half;
        while c <= half {
            add(self, frame.place(displaced, c, 0.4), GREEN, 1.6, LightKind::Threshold);
            let far = if active { RED } else { GREEN };
            add(self, frame.place(length + 1.0, c, 0.4), far, 1.6, LightKind::End);
            c += 3.2;
        }
        if active {
            self.approach_lights(frame);
        }
    }

    fn approach_lights(&mut self, frame: &Frame) {
        let runway = frame.runway;
        let displaced = runway.displaced.unwrap_or(0.0);
        for bar in 0..12u32 {
            let distance = 60.0 * f64::from(bar + 1);
            for k in -2..=2 {
                let (ecef, _) = frame.place(displaced - distance, 3.0 * f64::from(k), 0.9);
                self.lights.push(Light { ecef, colour: WHITE, size: 2.2, kind: LightKind::Approach(bar) });
            }
        }
        for (index, _) in PAPI_SETTINGS.iter().enumerate() {
            let across = -(runway.width / 2.0 + 15.0 + 9.0 * index as f64);
            let (ecef, _) = frame.place(displaced + PAPI_OFFSET, across, 0.8);
            self.lights.push(Light { ecef, colour: WHITE, size: 3.6, kind: LightKind::Papi(index) });
        }
    }
}

/// A PAPI unit's colour seen from `eye`: white above its angle, red below, mixing across a tenth
/// of a degree.
pub fn papi_colour(unit: DVec3, eye: DVec3, index: usize) -> [f32; 3] {
    let up = unit.normalize();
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
        let flown = Geometry::build(&airport(), Some("01"), &Flat);
        let units: Vec<DVec3> =
            flown.lights.iter().filter(|l| matches!(l.kind, LightKind::Papi(_))).map(|l| l.ecef).collect();
        // From 3 km out on the approach, at the angle given, above the PAPI's first unit.
        let at = |angle: f64| {
            let unit = units[0];
            let up = unit.normalize();
            let south = DVec3::new(0.0, 0.0, -1.0).reject_from(up).normalize();
            unit + south * 3_000.0 + up * 3_000.0 * angle.tan()
        };
        let whites =
            |eye: DVec3| units.iter().enumerate().filter(|(i, u)| papi_colour(**u, eye, *i)[1] > 0.5).count();
        assert_eq!(whites(at(3.0 * DEG)), 2);
        assert_eq!(whites(at(4.0 * DEG)), 4);
        assert_eq!(whites(at(2.0 * DEG)), 0);
    }
}
