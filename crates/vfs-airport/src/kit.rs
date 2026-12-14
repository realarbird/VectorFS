//! Airport building-kit placement from `layout.toml` onto the catalogue runway and physics surface.
//!
//! Each structure in `[[structures]]` is anchored in the midpoint frame of the physical runway
//! strip built by [`crate::geometry::strips`], oriented in VectorFS Model space (`+X` forward,
//! `+Y` up, `+Z` right per `assets-src/blender/CONVENTIONS.md`) on the local geodetic level at the
//! structure's own `(lat, lon)`, and seated [`SEAT_DEPTH_M`] below the minimum `vfs-world`
//! surface height under its oriented footprint so no corner or edge floats above sloped ground,
//! nor above the drawn terrain between its vertices.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Component, Path, PathBuf};

use glam::{DMat3, DVec3, Mat4};
use serde::Deserialize;
use vfs_core::geodesy::{from_ecef, ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_core::types::{TerrainQuality, TerrainSampler};
use vfs_world::airports::{Airport, metres_per_radian};

use crate::geometry::{same_end, strips};

/// Embedded reference layout for Jackson Hole Airport (`assets-src/airports/KJAC/layout.toml`).
pub const KJAC_LAYOUT_TOML: &str = include_str!("../../../assets-src/airports/KJAC/layout.toml");

/// Maximum spacing between surface height samples across a structure footprint, in metres.
const FOOTPRINT_SAMPLE_STEP_M: f64 = 0.5;
/// How far below the lowest surface under its footprint a structure is seated, in metres. The
/// drawn terrain is flat between its mesh vertices, so where the surface curves it lies a few
/// centimetres off it (1.6 cm below the KJAC terminal's base at zoom 17, with the pavement's
/// shoulder), and a base seated exactly at the surface showed the sky beneath a wall.
pub const SEAT_DEPTH_M: f64 = 0.1;

/// Errors returned when parsing an airport `layout.toml` or anchoring it to a catalogue [`Airport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KitError {
    Io(String),
    Parse(String),
    InvalidLayout(String),
    AirportMismatch { layout_icao: String, airport_icao: String },
    MissingRunwayStrip { primary: String, reciprocal: String },
    TerrainNotReady { id: String },
}

impl fmt::Display for KitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "failed to read airport layout: {msg}"),
            Self::Parse(msg) => write!(f, "failed to parse airport layout TOML: {msg}"),
            Self::InvalidLayout(msg) => write!(f, "invalid airport layout: {msg}"),
            Self::AirportMismatch { layout_icao, airport_icao } => {
                write!(f, "layout ICAO '{layout_icao}' does not match airport '{airport_icao}'")
            }
            Self::MissingRunwayStrip { primary, reciprocal } => {
                write!(f, "catalogue airport has no runway strip matching {primary}/{reciprocal}")
            }
            Self::TerrainNotReady { id } => {
                write!(f, "terrain surface is not ready under structure '{id}'")
            }
        }
    }
}

impl std::error::Error for KitError {}

/// Parsed airport kit layout (`assets-src/airports/<ICAO>/layout.toml`).
#[derive(Debug, Clone, Deserialize)]
pub struct Layout {
    pub schema_version: u32,
    pub icao: String,
    pub name: String,
    pub region: String,
    pub datum_lat_deg: f64,
    pub datum_lon_deg: f64,
    pub datum_elevation_m: f64,
    pub runway_true_heading_deg: f64,
    pub runway: RunwaySpec,
    #[serde(default)]
    pub structures: Vec<StructureSpec>,
}

/// Primary/reciprocal runway specification in `layout.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct RunwaySpec {
    pub id_primary: String,
    pub id_reciprocal: String,
    pub length_m: f64,
    pub width_m: f64,
}

/// Authoring specification for one modular airport building or airfield fixture in `layout.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct StructureSpec {
    pub id: String,
    pub kit_glb: String,
    pub label: String,
    pub along_m: f64,
    pub cross_m: f64,
    pub heading_local_deg: f64,
    pub footprint_x_m: f64,
    pub footprint_z_m: f64,
    pub height_y_m: f64,
}

impl Layout {
    /// Parses and validates the embedded KJAC reference `layout.toml`.
    pub fn kjac() -> Result<Self, KitError> {
        Self::from_toml(KJAC_LAYOUT_TOML)
    }

    /// Reads, parses, and validates a `layout.toml` file from disk.
    pub fn from_path(path: &Path) -> Result<Self, KitError> {
        let text = std::fs::read_to_string(path).map_err(|e| KitError::Io(e.to_string()))?;
        Self::from_toml(&text)
    }

    /// Parses and validates a `layout.toml` document string.
    pub fn from_toml(toml_str: &str) -> Result<Self, KitError> {
        let layout: Self = toml::from_str(toml_str).map_err(|e| KitError::Parse(e.to_string()))?;
        layout.validate()?;
        Ok(layout)
    }

    fn validate(&self) -> Result<(), KitError> {
        if self.schema_version != 1 {
            return Err(KitError::InvalidLayout(format!(
                "unsupported schema_version {} (expected 1)",
                self.schema_version
            )));
        }
        if self.icao.trim().is_empty() {
            return Err(KitError::InvalidLayout("icao must not be empty".to_owned()));
        }
        if ![
            self.datum_lat_deg,
            self.datum_lon_deg,
            self.datum_elevation_m,
            self.runway_true_heading_deg,
            self.runway.length_m,
            self.runway.width_m,
        ]
        .into_iter()
        .all(f64::is_finite)
            || self.datum_lat_deg.abs() > 85.0
            || self.datum_lon_deg.abs() > 180.0
            || self.runway.length_m <= 0.0
            || self.runway.width_m <= 0.0
        {
            return Err(KitError::InvalidLayout("non-finite or out-of-range runway datum".to_owned()));
        }

        let mut seen_ids = BTreeSet::new();
        for s in &self.structures {
            if s.id.trim().is_empty() || !seen_ids.insert(s.id.as_str()) {
                return Err(KitError::InvalidLayout(format!("empty or duplicate structure id '{}'", s.id)));
            }
            if !valid_relative_glb_path(&s.kit_glb) {
                return Err(KitError::InvalidLayout(format!(
                    "structure '{}' has invalid relative kit_glb '{}'",
                    s.id, s.kit_glb
                )));
            }
            if ![s.along_m, s.cross_m, s.heading_local_deg, s.footprint_x_m, s.footprint_z_m, s.height_y_m]
                .into_iter()
                .all(f64::is_finite)
                || s.footprint_x_m <= 0.0
                || s.footprint_z_m <= 0.0
                || s.height_y_m <= 0.0
            {
                return Err(KitError::InvalidLayout(format!(
                    "structure '{}' has non-finite coordinates or non-positive bounds",
                    s.id
                )));
            }
        }
        Ok(())
    }

    /// Computes horizontal geodetic footprints for every structure in this layout anchored to
    /// `airport`'s catalogue runway frame, expanded on all four sides by `margin_m` (>= 0, metres).
    /// Does not require streamed terrain elevation.
    pub fn structure_footprints(
        &self,
        airport: &Airport,
        margin_m: f64,
    ) -> Result<Vec<StructureFootprint>, KitError> {
        if !margin_m.is_finite() || margin_m < 0.0 {
            return Err(KitError::InvalidLayout(format!("invalid footprint margin {margin_m}")));
        }
        if !self.icao.eq_ignore_ascii_case(&airport.icao) {
            return Err(KitError::AirportMismatch {
                layout_icao: self.icao.clone(),
                airport_icao: airport.icao.clone(),
            });
        }
        let frame =
            RunwayFrame::from_catalogue(airport, &self.runway.id_primary, &self.runway.id_reciprocal)?;
        let mut out = Vec::with_capacity(self.structures.len());
        for spec in &self.structures {
            let (lat_rad, lon_rad) = frame.geodetic_at(spec.along_m, spec.cross_m);
            let heading_rad =
                (frame.heading_rad + spec.heading_local_deg * DEG).rem_euclid(std::f64::consts::TAU);
            let corners = footprint_corners_at(
                lat_rad,
                lon_rad,
                heading_rad,
                0.5 * spec.footprint_x_m + margin_m,
                0.5 * spec.footprint_z_m + margin_m,
            );
            out.push(StructureFootprint { id: spec.id.clone(), corners });
        }
        Ok(out)
    }

    /// `[south, west, north, east]` (radians) round every structure's footprint corners, each
    /// footprint widened by `margin_m`: the box whose ground a placement reads, for
    /// `TerrainSampler::content_over` (docs/design/m8-kit-placement.md).
    pub fn bounds(&self, airport: &Airport, margin_m: f64) -> Result<[f64; 4], KitError> {
        let mut bounds = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for footprint in self.structure_footprints(airport, margin_m)? {
            for (lat, lon) in footprint.corners {
                bounds = [bounds[0].min(lat), bounds[1].min(lon), bounds[2].max(lat), bounds[3].max(lon)];
            }
        }
        if !bounds.iter().all(|v| v.is_finite()) {
            return Err(KitError::InvalidLayout("a layout with no structures has no bounds".into()));
        }
        Ok(bounds)
    }
}

/// Horizontal geodetic footprint quad (`[(lat_rad, lon_rad); 4]`) of one kit structure.
#[derive(Debug, Clone, PartialEq)]
pub struct StructureFootprint {
    pub id: String,
    pub corners: [(f64, f64); 4],
}

fn valid_relative_glb_path(raw: &str) -> bool {
    let path = Path::new(raw);
    if raw.is_empty() || path.is_absolute() || path.extension().and_then(|e| e.to_str()) != Some("glb") {
        return false;
    }
    path.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Comparison metrics between an authored [`Layout`] datum and the catalogue [`RunwayFrame`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutCatalogueDelta {
    /// Ellipsoidal horizontal offset between the catalogue strip midpoint and `layout.toml`'s datum, in metres.
    pub midpoint_offset_m: f64,
    /// Authored runway length in `layout.toml`, in metres.
    pub layout_length_m: f64,
    /// Straight-line WGS84 ellipsoid (`h = 0`) chord distance between catalogue thresholds, in metres.
    pub catalogue_ellipsoid_chord_m: f64,
    /// Midpoint-tangent ellipsoidal arc length between catalogue thresholds, in metres.
    pub catalogue_arc_length_m: f64,
    /// Authored true heading in `layout.toml`, in degrees.
    pub layout_heading_deg: f64,
    /// Catalogue true heading (`primary -> reciprocal` at strip midpoint), in degrees.
    pub catalogue_heading_deg: f64,
}

/// Midpoint-anchored local runway coordinate frame derived from [`strips`].
///
/// Axes match `layout.toml` and [`crate::geometry`]:
/// - `+along_m`: from `id_primary` threshold toward `id_reciprocal` threshold (`0.0` at strip midpoint).
/// - `+cross_m`: perpendicular right of `id_primary -> id_reciprocal` (`+Z` in `layout.toml`, matching
///   `+across` in `geometry::Frame::place` on the primary end).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunwayFrame {
    pub mid_lat_rad: f64,
    pub mid_lon_rad: f64,
    pub start_lat_rad: f64,
    pub start_lon_rad: f64,
    pub end_lat_rad: f64,
    pub end_lon_rad: f64,
    pub start_elevation_m: f64,
    pub end_elevation_m: f64,
    pub length_m: f64,
    pub width_m: f64,
    pub heading_rad: f64,
    metres_lat: f64,
    metres_lon: f64,
    along_ne: [f64; 2],
    cross_ne: [f64; 2],
}

impl RunwayFrame {
    /// Builds the midpoint runway frame for `(primary_id, reciprocal_id)` from `airport`'s catalogue [`strips`].
    pub fn from_catalogue(
        airport: &Airport,
        primary_id: &str,
        reciprocal_id: &str,
    ) -> Result<Self, KitError> {
        let all_strips = strips(&airport.runways);
        let (start, end) = all_strips
            .iter()
            .find_map(|strip| {
                if same_end(&strip.near.id, primary_id) && same_end(&strip.far.id, reciprocal_id) {
                    Some((&strip.near, &strip.far))
                } else if same_end(&strip.far.id, primary_id) && same_end(&strip.near.id, reciprocal_id) {
                    Some((&strip.far, &strip.near))
                } else {
                    None
                }
            })
            .ok_or_else(|| KitError::MissingRunwayStrip {
                primary: primary_id.to_owned(),
                reciprocal: reciprocal_id.to_owned(),
            })?;

        // Use both ends' threshold coordinates directly from their paired entries.
        let start_lat_rad = start.lat;
        let start_lon_rad = start.lon;
        let end_lat_rad = end.lat;
        let end_lon_rad = end.lon;
        let mid_lat_rad = 0.5 * (start_lat_rad + end_lat_rad);
        let mid_lon_rad = 0.5 * (start_lon_rad + end_lon_rad);
        let [metres_lat, metres_lon] = metres_per_radian(mid_lat_rad);
        let dn = (end_lat_rad - start_lat_rad) * metres_lat;
        let de = (end_lon_rad - start_lon_rad) * metres_lon;
        let length_m = dn.hypot(de);
        if !length_m.is_finite() || length_m <= 0.0 || metres_lat <= 0.0 || metres_lon <= 0.0 {
            return Err(KitError::InvalidLayout("degenerate catalogue runway strip".to_owned()));
        }
        let along_ne = [dn / length_m, de / length_m];
        let cross_ne = [-along_ne[1], along_ne[0]];
        let heading_rad = de.atan2(dn).rem_euclid(std::f64::consts::TAU);

        Ok(Self {
            mid_lat_rad,
            mid_lon_rad,
            start_lat_rad,
            start_lon_rad,
            end_lat_rad,
            end_lon_rad,
            start_elevation_m: start.elevation,
            end_elevation_m: end.elevation,
            length_m,
            width_m: start.width,
            heading_rad,
            metres_lat,
            metres_lon,
            along_ne,
            cross_ne,
        })
    }

    /// Maps `(along_m, cross_m)` (unscaled SI metres from the catalogue strip midpoint) to geodetic `(lat_rad, lon_rad)`.
    pub fn geodetic_at(&self, along_m: f64, cross_m: f64) -> (f64, f64) {
        let north_m = along_m * self.along_ne[0] + cross_m * self.cross_ne[0];
        let east_m = along_m * self.along_ne[1] + cross_m * self.cross_ne[1];
        (self.mid_lat_rad + north_m / self.metres_lat, self.mid_lon_rad + east_m / self.metres_lon)
    }

    /// Projects geodetic `(lat_rad, lon_rad)` into `(along_m, cross_m)` in metres from the strip midpoint.
    pub fn project_geodetic(&self, lat_rad: f64, lon_rad: f64) -> (f64, f64) {
        let north_m = (lat_rad - self.mid_lat_rad) * self.metres_lat;
        let east_m = (lon_rad - self.mid_lon_rad) * self.metres_lon;
        let along_m = north_m * self.along_ne[0] + east_m * self.along_ne[1];
        let cross_m = north_m * self.cross_ne[0] + east_m * self.cross_ne[1];
        (along_m, cross_m)
    }

    /// Projects a WGS84 ECEF point back into `(along_m, cross_m)` in the catalogue runway frame.
    pub fn project_ecef(&self, ecef: DVec3) -> (f64, f64) {
        let geo = from_ecef(ecef.to_array());
        self.project_geodetic(geo.lat, geo.lon)
    }

    /// Quantifies the difference between `layout.toml`'s authored datum and this catalogue runway frame.
    pub fn compare_layout(&self, layout: &Layout) -> LayoutCatalogueDelta {
        let layout_lat = layout.datum_lat_deg * DEG;
        let layout_lon = layout.datum_lon_deg * DEG;
        let dn = (self.mid_lat_rad - layout_lat) * self.metres_lat;
        let de = (self.mid_lon_rad - layout_lon) * self.metres_lon;
        let p0 = DVec3::from_array(to_ecef(self.start_lat_rad, self.start_lon_rad, 0.0));
        let p1 = DVec3::from_array(to_ecef(self.end_lat_rad, self.end_lon_rad, 0.0));
        LayoutCatalogueDelta {
            midpoint_offset_m: dn.hypot(de),
            layout_length_m: layout.runway.length_m,
            catalogue_ellipsoid_chord_m: p0.distance(p1),
            catalogue_arc_length_m: self.length_m,
            layout_heading_deg: layout.runway_true_heading_deg,
            catalogue_heading_deg: self.heading_rad / DEG,
        }
    }
}

/// World-space placement of a standalone airport kit `.glb` asset.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedStructure {
    /// Unique structure identifier from `layout.toml` (e.g. `"kjac_terminal"`).
    pub id: String,
    /// Human-readable label from `layout.toml`.
    pub label: String,
    /// Resolved `.glb` path (`<assets_root>/airports/<ICAO>/<kit_glb>`).
    pub kit_glb: PathBuf,
    /// Structure origin (`y_model = 0` footprint center) in WGS84 ECEF metres, seated
    /// [`SEAT_DEPTH_M`] below the minimum surface height under its footprint so no part of the
    /// base floats.
    pub origin_ecef: DVec3,
    /// Orthonormal right-handed rotation (`det = +1`) mapping VectorFS Model space (`+X` forward,
    /// `+Y` up, `+Z` right) onto the local geodetic level at `(lat_rad, lon_rad)` with true heading
    /// `heading_rad = runway_heading_rad + heading_local_deg * DEG`.
    pub model_to_ecef: DMat3,
    /// Geodetic latitude of the footprint center, in radians.
    pub lat_rad: f64,
    /// Geodetic longitude of the footprint center, in radians.
    pub lon_rad: f64,
    /// True heading of Model `+X` clockwise from local geodetic North, in radians.
    pub heading_rad: f64,
    /// The seat: [`SEAT_DEPTH_M`] below the minimum WGS84 ellipsoid surface height under the
    /// footprint, in metres.
    pub base_height_ellipsoid_m: f64,
    /// Surface height spread (`max - min`) across the footprint, in metres.
    pub surface_spread_m: f64,
    /// Worst [`TerrainQuality`] sampled anywhere under the footprint (`Parent < Dem < Patched`),
    /// allowing the caller to re-place structures as finer DEM tiles stream in.
    pub quality: TerrainQuality,
    /// Footprint extent along Model `X` (`[-footprint_x_m/2, +footprint_x_m/2]`), in metres.
    pub footprint_x_m: f64,
    /// Footprint extent along Model `Z` (`[-footprint_z_m/2, +footprint_z_m/2]`), in metres.
    pub footprint_z_m: f64,
    /// Vertical height along Model `+Y`, in metres.
    pub height_y_m: f64,
}

impl PlacedStructure {
    /// Returns the `f32` 4x4 matrix mapping VectorFS Model space (`+X` forward, `+Y` up, `+Z` right)
    /// into camera-relative ECEF metres (`origin_ecef - eye_ecef` subtracted in `f64` first).
    pub fn model_to_camera_ecef(&self, eye_ecef: DVec3) -> Mat4 {
        let rel_translation = (self.origin_ecef - eye_ecef).as_vec3();
        let rot = self.model_to_ecef.as_mat3();
        Mat4::from_cols(
            rot.x_axis.extend(0.0),
            rot.y_axis.extend(0.0),
            rot.z_axis.extend(0.0),
            rel_translation.extend(1.0),
        )
    }

    /// Geodetic `(lat_rad, lon_rad)` of a horizontal Model-space offset `(model_x_m, model_z_m)`.
    pub fn footprint_point_geodetic(&self, model_x_m: f64, model_z_m: f64) -> (f64, f64) {
        let [metres_lat, metres_lon] = metres_per_radian(self.lat_rad);
        let (sin_h, cos_h) = self.heading_rad.sin_cos();
        // Model +X = (cos_h North, sin_h East); Model +Z = (-sin_h North, cos_h East).
        let north_m = model_x_m * cos_h - model_z_m * sin_h;
        let east_m = model_x_m * sin_h + model_z_m * cos_h;
        (self.lat_rad + north_m / metres_lat, self.lon_rad + east_m / metres_lon)
    }

    /// Geodetic `(lat_rad, lon_rad)` coordinates of the 4 oriented footprint corners in CCW/CW ring order.
    pub fn footprint_corners_geodetic(&self) -> [(f64, f64); 4] {
        footprint_corners_at(
            self.lat_rad,
            self.lon_rad,
            self.heading_rad,
            0.5 * self.footprint_x_m,
            0.5 * self.footprint_z_m,
        )
    }
}

fn footprint_corners_at(
    lat_rad: f64,
    lon_rad: f64,
    heading_rad: f64,
    half_x_m: f64,
    half_z_m: f64,
) -> [(f64, f64); 4] {
    let [metres_lat, metres_lon] = metres_per_radian(lat_rad);
    let (sin_h, cos_h) = heading_rad.sin_cos();
    let corner = |mx: f64, mz: f64| {
        let north_m = mx * cos_h - mz * sin_h;
        let east_m = mx * sin_h + mz * cos_h;
        (lat_rad + north_m / metres_lat, lon_rad + east_m / metres_lon)
    };
    [
        corner(-half_x_m, -half_z_m),
        corner(half_x_m, -half_z_m),
        corner(half_x_m, half_z_m),
        corner(-half_x_m, half_z_m),
    ]
}

/// Builds the right-handed Model-to-ECEF rotation (`det = +1`) on the local geodetic level at
/// `(lat_rad, lon_rad)` for `heading_rad` clockwise from local North.
pub fn model_to_ecef_rotation(lat_rad: f64, lon_rad: f64, heading_rad: f64) -> DMat3 {
    let [north, east, down] = ned_basis(lat_rad, lon_rad).map(DVec3::from_array);
    let (sin_h, cos_h) = heading_rad.sin_cos();
    let forward = north * cos_h + east * sin_h;
    let up = -down;
    let right = -north * sin_h + east * cos_h;
    DMat3::from_cols(forward, up, right)
}

fn quality_rank(q: TerrainQuality) -> u8 {
    match q {
        TerrainQuality::Stale => 0,
        TerrainQuality::Parent => 1,
        TerrainQuality::Dem => 2,
        TerrainQuality::Patched => 3,
    }
}

fn worse_quality(a: TerrainQuality, b: TerrainQuality) -> TerrainQuality {
    if quality_rank(a) <= quality_rank(b) { a } else { b }
}

fn sample_footprint_point(
    surface: &dyn TerrainSampler,
    id: &str,
    lat_rad: f64,
    lon_rad: f64,
) -> Result<(f64, TerrainQuality), KitError> {
    // `sample`'s height and quality, without its normal (docs/design/m8-kit-placement.md).
    let (height_ellipsoid, quality) = surface.height_and_quality(lat_rad, lon_rad);
    if quality == TerrainQuality::Stale || !height_ellipsoid.is_finite() {
        return Err(KitError::TerrainNotReady { id: id.to_owned() });
    }
    Ok((height_ellipsoid, quality))
}

/// Places every structure in `layout` onto `airport`'s catalogue runway frame and `surface`.
///
/// `along_m` and `cross_m` are kept in unscaled SI metres from the catalogue strip midpoint so
/// building dimensions and apron setbacks stay metric and `RunwayFrame::project_ecef` recovers
/// `(along_m, cross_m)` directly. Returns [`KitError::TerrainNotReady`] if any sample under a
/// structure's footprint is [`TerrainQuality::Stale`] or non-finite, and records the worst
/// [`TerrainQuality`] sampled under each footprint on [`PlacedStructure::quality`].
/// `assets_root` prefixes `airports/<ICAO>/<kit_glb>` (pass `Path::new("")` for paths relative to
/// `$VFS_ASSETS_OUT`).
pub fn place_kit(
    layout: &Layout,
    airport: &Airport,
    surface: &dyn TerrainSampler,
    assets_root: &Path,
) -> Result<(RunwayFrame, Vec<PlacedStructure>), KitError> {
    if !layout.icao.eq_ignore_ascii_case(&airport.icao) {
        return Err(KitError::AirportMismatch {
            layout_icao: layout.icao.clone(),
            airport_icao: airport.icao.clone(),
        });
    }
    let frame =
        RunwayFrame::from_catalogue(airport, &layout.runway.id_primary, &layout.runway.id_reciprocal)?;
    let airport_dir = assets_root.join("airports").join(&layout.icao);
    let mut placed = Vec::with_capacity(layout.structures.len());

    for spec in &layout.structures {
        let (lat_rad, lon_rad) = frame.geodetic_at(spec.along_m, spec.cross_m);
        let heading_rad =
            (frame.heading_rad + spec.heading_local_deg * DEG).rem_euclid(std::f64::consts::TAU);
        let model_to_ecef = model_to_ecef_rotation(lat_rad, lon_rad, heading_rad);

        let [metres_lat, metres_lon] = metres_per_radian(lat_rad);
        let (sin_h, cos_h) = heading_rad.sin_cos();
        let steps_x = ((spec.footprint_x_m / FOOTPRINT_SAMPLE_STEP_M).ceil() as usize).max(2);
        let steps_z = ((spec.footprint_z_m / FOOTPRINT_SAMPLE_STEP_M).ceil() as usize).max(2);

        let mut min_h = f64::INFINITY;
        let mut max_h = f64::NEG_INFINITY;
        let mut worst_q = TerrainQuality::Patched;
        for ix in 0..=steps_x {
            let mx = -0.5 * spec.footprint_x_m + spec.footprint_x_m * (ix as f64 / steps_x as f64);
            for iz in 0..=steps_z {
                let mz = -0.5 * spec.footprint_z_m + spec.footprint_z_m * (iz as f64 / steps_z as f64);
                let north_m = mx * cos_h - mz * sin_h;
                let east_m = mx * sin_h + mz * cos_h;
                let (h, q) = sample_footprint_point(
                    surface,
                    &spec.id,
                    lat_rad + north_m / metres_lat,
                    lon_rad + east_m / metres_lon,
                )?;
                min_h = min_h.min(h);
                max_h = max_h.max(h);
                worst_q = worse_quality(worst_q, q);
            }
        }
        // Always include the exact footprint center as well.
        let (center_h, center_q) = sample_footprint_point(surface, &spec.id, lat_rad, lon_rad)?;
        min_h = min_h.min(center_h);
        max_h = max_h.max(center_h);
        worst_q = worse_quality(worst_q, center_q);

        let seat = min_h - SEAT_DEPTH_M;
        let origin_ecef = DVec3::from_array(to_ecef(lat_rad, lon_rad, seat));
        placed.push(PlacedStructure {
            id: spec.id.clone(),
            label: spec.label.clone(),
            kit_glb: airport_dir.join(&spec.kit_glb),
            origin_ecef,
            model_to_ecef,
            lat_rad,
            lon_rad,
            heading_rad,
            base_height_ellipsoid_m: seat,
            surface_spread_m: (max_h - min_h).max(0.0),
            quality: worst_q,
            footprint_x_m: spec.footprint_x_m,
            footprint_z_m: spec.footprint_z_m,
            height_y_m: spec.height_y_m,
        });
    }

    Ok((frame, placed))
}

/// Convenience entry point placing the embedded KJAC reference kit onto `airport` and `surface`.
pub fn place_kjac_kit(
    airport: &Airport,
    surface: &dyn TerrainSampler,
    assets_root: &Path,
) -> Result<(RunwayFrame, Vec<PlacedStructure>), KitError> {
    let layout = Layout::kjac()?;
    place_kit(&layout, airport, surface, assets_root)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use serde_json::Value;
    use vfs_core::types::{TerrainSample, TerrainSurface};
    use vfs_world::airports::find_airport;
    use vfs_world::geoid::Geoid;
    use vfs_world::surface::SurfaceSnapshot;
    use vfs_world::tiles::{TerrainTile, TileKey};

    use super::*;

    /// Explicit allowlist of fixture IDs permitted to stand on paved taxiways/aprons, with
    /// engineering justification. All 7 KJAC structures stand on landside/infield ground, so this
    /// allowlist is empty.
    const PAVEMENT_STANDING_FIXTURES: &[(&str, &str)] = &[];

    fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root")
            .to_path_buf()
    }

    /// Builds the full production KJAC [`SurfaceSnapshot`] with EGM96 geoid, all pinned KJAC
    /// Terrarium DEM tiles (`z5`..`z14`), and `set_airport(&kjac)` (runway + OSM pavement flattening).
    fn kjac_world_surface() -> (Airport, Arc<SurfaceSnapshot>) {
        let root = repo_root();
        let kjac = find_airport("KJAC").expect("KJAC in catalogue");
        let geoid_bytes =
            fs::read(root.join("public/assets/geoid-egm96-15.pgm")).expect("read geoid-egm96-15.pgm");
        let geoid = Arc::new(Geoid::parse_pgm(&geoid_bytes).expect("parse EGM96 PGM"));
        let mut surface = SurfaceSnapshot::new(geoid);

        let world_dir = root.join("crates/vfs-world");
        let manifest: Value = serde_json::from_slice(
            &fs::read(world_dir.join("tests/fixtures/manifest.json")).expect("manifest"),
        )
        .expect("manifest JSON");
        let region = manifest["regions"]
            .as_array()
            .expect("regions")
            .iter()
            .find(|r| r["icao"] == "KJAC")
            .expect("KJAC fixture region");
        for key in region["keys"].as_array().expect("keys") {
            let key_str = key.as_str().expect("tile key string");
            let parts: Vec<u32> = key_str.split('/').map(|s| s.parse().expect("u32")).collect();
            let tile = TerrainTile::from_png(
                TileKey::new(parts[0] as u8, parts[1], parts[2]).expect("valid TileKey"),
                &fs::read(world_dir.join(format!("tests/fixtures/tiles/{key_str}.png"))).expect("tile PNG"),
            )
            .expect("decode Terrarium tile");
            surface.insert_tile(Arc::new(tile)).expect("insert DEM tile");
        }
        surface.set_airport(&kjac).expect("activate KJAC runway and OSM pavement");
        assert!(surface.has_pavement(), "KJAC offline OSM pavement must be active");
        (kjac, Arc::new(surface))
    }

    fn seg_distance_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len2 = dx * dx + dy * dy;
        let t = if len2 == 0.0 {
            0.0
        } else {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
        };
        (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
    }

    fn cross_2d(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    }

    fn segments_intersect_2d(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
        let (ab_c, ab_d) = (cross_2d(a, b, c), cross_2d(a, b, d));
        let (cd_a, cd_b) = (cross_2d(c, d, a), cross_2d(c, d, b));
        let spans = |x: f64, y: f64| (x <= 0.0 && y >= 0.0) || (x >= 0.0 && y <= 0.0);
        spans(ab_c, ab_d)
            && spans(cd_a, cd_b)
            && (0..2).all(|i| a[i].min(b[i]) <= c[i].max(d[i]) && c[i].min(d[i]) <= a[i].max(b[i]))
    }

    fn point_in_ring_2d(p: [f64; 2], closed_ring: &[[f64; 2]]) -> bool {
        let mut inside = false;
        for edge in closed_ring.windows(2) {
            let (a, b) = (edge[0], edge[1]);
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) {
                inside = !inside;
            }
        }
        inside
    }

    fn close_quad(corners: [[f64; 2]; 4]) -> [[f64; 2]; 5] {
        [corners[0], corners[1], corners[2], corners[3], corners[0]]
    }

    /// Exact minimum distance between a 2D line segment `[a, b]` and a closed polygon `quad` (`0.0` if intersecting or inside).
    fn segment_to_quad_distance(a: [f64; 2], b: [f64; 2], quad: &[[f64; 2]; 4]) -> f64 {
        let ring = close_quad(*quad);
        for edge in ring.windows(2) {
            if segments_intersect_2d(a, b, edge[0], edge[1]) {
                return 0.0;
            }
        }
        if point_in_ring_2d(a, &ring) || point_in_ring_2d(b, &ring) {
            return 0.0;
        }
        let d_seg_to_verts = quad.iter().map(|&v| seg_distance_2d(v, a, b)).fold(f64::INFINITY, f64::min);
        let d_ends_to_edges = ring
            .windows(2)
            .map(|e| seg_distance_2d(a, e[0], e[1]).min(seg_distance_2d(b, e[0], e[1])))
            .fold(f64::INFINITY, f64::min);
        d_seg_to_verts.min(d_ends_to_edges)
    }

    /// Exact minimum distance between two convex quadrilaterals (`0.0` if overlapping or touching).
    fn quad_to_quad_distance(q1: &[[f64; 2]; 4], q2: &[[f64; 2]; 4]) -> f64 {
        let r1 = close_quad(*q1);
        let r2 = close_quad(*q2);
        for e1 in r1.windows(2) {
            for e2 in r2.windows(2) {
                if segments_intersect_2d(e1[0], e1[1], e2[0], e2[1]) {
                    return 0.0;
                }
            }
        }
        if point_in_ring_2d(q1[0], &r2) || point_in_ring_2d(q2[0], &r1) {
            return 0.0;
        }
        let d1 =
            r1.windows(2).map(|e| segment_to_quad_distance(e[0], e[1], q2)).fold(f64::INFINITY, f64::min);
        let d2 =
            r2.windows(2).map(|e| segment_to_quad_distance(e[0], e[1], q1)).fold(f64::INFINITY, f64::min);
        d1.min(d2)
    }

    /// Exact clearance between convex `quad` and a multipolygon (`rings[0]` outer, `rings[1..]` holes).
    /// Returns `0.0` if `quad` overlaps any paved part of the multipolygon.
    fn quad_to_multipolygon_clearance(quad: &[[f64; 2]; 4], rings: &[Vec<[f64; 2]>]) -> f64 {
        let q_ring = close_quad(*quad);
        for ring in rings {
            for r_edge in ring.windows(2) {
                for q_edge in q_ring.windows(2) {
                    if segments_intersect_2d(q_edge[0], q_edge[1], r_edge[0], r_edge[1]) {
                        return 0.0;
                    }
                }
            }
        }
        // With no crossing edges, check whether `quad` sits inside the paved interior (`outer \ holes`)
        // or encloses the outer polygon.
        let q0_paved =
            point_in_ring_2d(quad[0], &rings[0]) && !rings[1..].iter().any(|h| point_in_ring_2d(quad[0], h));
        if q0_paved || point_in_ring_2d(rings[0][0], &q_ring) {
            return 0.0;
        }
        rings
            .iter()
            .flat_map(|r| r.windows(2))
            .map(|e| segment_to_quad_distance(e[0], e[1], quad))
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn kjac_layout_reconciles_with_catalogue_runway_and_round_trips_within_one_cm() {
        let layout = Layout::kjac().expect("parse KJAC layout.toml");
        assert_eq!(layout.structures.len(), 7, "expected 7 KJAC kit structures (kjac_papi4 omitted)");
        let (kjac, surface) = kjac_world_surface();
        let (frame, placed) =
            place_kit(&layout, &kjac, surface.as_ref(), Path::new("")).expect("place KJAC kit");

        let delta = frame.compare_layout(&layout);
        // Midpoint agrees within < 0.1 m; catalogue ellipsoid threshold-to-threshold distance is 1922.63 m vs 1925.0 m.
        assert!(delta.midpoint_offset_m < 0.1, "midpoint offset {:.4} m", delta.midpoint_offset_m);
        assert!(
            (delta.catalogue_ellipsoid_chord_m - 1922.63).abs() < 0.02,
            "catalogue ellipsoid chord {:.4} m",
            delta.catalogue_ellipsoid_chord_m
        );
        assert!(
            (delta.catalogue_arc_length_m - 1922.63).abs() < 0.02,
            "catalogue arc length {:.4} m",
            delta.catalogue_arc_length_m
        );
        assert!(
            (delta.catalogue_heading_deg - layout.runway_true_heading_deg).abs() < 0.05,
            "catalogue heading {:.6} deg vs layout {:.6} deg",
            delta.catalogue_heading_deg,
            layout.runway_true_heading_deg
        );

        assert_eq!(placed.len(), 7);
        for (spec, p) in layout.structures.iter().zip(&placed) {
            assert_eq!(p.kit_glb, Path::new("airports/KJAC").join(&spec.kit_glb));
            assert!(
                matches!(p.quality, TerrainQuality::Dem | TerrainQuality::Patched),
                "{} unexpected quality {:?}",
                p.id,
                p.quality
            );

            // Orthonormal right-handed Model-to-ECEF rotation on the local geodetic level at the structure.
            let gram = p.model_to_ecef.transpose() * p.model_to_ecef;
            for col in 0..3 {
                assert!(
                    (gram.col(col) - DMat3::IDENTITY.col(col)).length() < 1e-12,
                    "{} non-orthonormal column {col}",
                    p.id
                );
            }
            assert!(
                (p.model_to_ecef.determinant() - 1.0).abs() < 1e-12,
                "{} det={}",
                p.id,
                p.model_to_ecef.determinant()
            );

            let [north, east, down] = ned_basis(p.lat_rad, p.lon_rad).map(DVec3::from_array);
            let expected_heading =
                (frame.heading_rad + spec.heading_local_deg * DEG).rem_euclid(std::f64::consts::TAU);
            let expected_fwd = north * expected_heading.cos() + east * expected_heading.sin();
            let expected_up = -down;
            let expected_right = expected_fwd.cross(expected_up);
            assert!((p.model_to_ecef.x_axis - expected_fwd).length() < 1e-12, "{} +X forward", p.id);
            assert!((p.model_to_ecef.y_axis - expected_up).length() < 1e-12, "{} +Y geodetic up", p.id);
            assert!((p.model_to_ecef.z_axis - expected_right).length() < 1e-12, "{} +Z right", p.id);

            // Round-trip projection back into the catalogue runway frame within < 1 cm (0.01 m).
            let (recovered_along, recovered_cross) = frame.project_ecef(p.origin_ecef);
            let err_m = (recovered_along - spec.along_m).hypot(recovered_cross - spec.cross_m);
            println!(
                "kit {:20} base_ellip={:8.3}m spread={:6.3}m quality={:?} roundtrip_err={:.3e}m",
                p.id, p.base_height_ellipsoid_m, p.surface_spread_m, p.quality, err_m
            );
            assert!(
                err_m < 0.01,
                "{}: round-trip error {:.6} m exceeds 1 cm (got ({recovered_along:.4}, {recovered_cross:.4}), expected ({:.4}, {:.4}))",
                p.id,
                err_m,
                spec.along_m,
                spec.cross_m
            );
        }
        println!(
            "delta midpoint={:.4}m chord={:.4}m arc={:.4}m cat_hdg={:.4}deg layout_hdg={:.4}deg",
            delta.midpoint_offset_m,
            delta.catalogue_ellipsoid_chord_m,
            delta.catalogue_arc_length_m,
            delta.catalogue_heading_deg,
            delta.layout_heading_deg,
        );
    }

    #[test]
    fn every_footprint_sits_at_lowest_surface_height_so_nothing_floats() {
        let layout = Layout::kjac().expect("parse KJAC layout.toml");
        let (kjac, surface) = kjac_world_surface();
        let (_, placed) = place_kit(&layout, &kjac, surface.as_ref(), Path::new("")).expect("place kit");

        for p in &placed {
            assert!(p.surface_spread_m.is_finite() && p.surface_spread_m >= 0.0);
            assert!(
                matches!(p.quality, TerrainQuality::Dem | TerrainQuality::Patched),
                "{}: expected Dem or Patched quality on full KJAC snapshot, got {:?}",
                p.id,
                p.quality
            );
            let actual_alt = from_ecef(p.origin_ecef.to_array()).altitude;
            assert!(
                (actual_alt - p.base_height_ellipsoid_m).abs() < 1e-6,
                "{}: origin altitude {actual_alt} != base_height {}",
                p.id,
                p.base_height_ellipsoid_m
            );

            // Independent fine 1 m verification sweep across the footprint on the live world surface.
            let nx = ((p.footprint_x_m / 1.0).ceil() as usize).max(4);
            let nz = ((p.footprint_z_m / 1.0).ceil() as usize).max(4);
            for ix in 0..=nx {
                let mx = -0.5 * p.footprint_x_m + p.footprint_x_m * (ix as f64 / nx as f64);
                for iz in 0..=nz {
                    let mz = -0.5 * p.footprint_z_m + p.footprint_z_m * (iz as f64 / nz as f64);
                    let (lat, lon) = p.footprint_point_geodetic(mx, mz);
                    let sample = surface.sample(lat, lon);
                    assert_ne!(
                        sample.quality,
                        TerrainQuality::Stale,
                        "{}: unexpected stale surface at ({mx}, {mz})",
                        p.id
                    );
                    // Allow <= 5 mm bilinear interpolation ripple between non-coincident 0.5 m and 1.0 m grids on z14 DEM.
                    // The sampled minimum is the seat plus its depth: checking the seat alone would
                    // leave SEAT_DEPTH_M of slack and miss a coarsened sampling.
                    let sampled_min = p.base_height_ellipsoid_m + SEAT_DEPTH_M;
                    assert!(
                        sampled_min <= sample.height_ellipsoid + 0.005,
                        "{}: sampled minimum {:.4} m (seat + {SEAT_DEPTH_M} m) above surface {:.4} m at ({mx:.1}, {mz:.1})",
                        p.id,
                        sampled_min,
                        sample.height_ellipsoid
                    );
                }
            }
        }

        // Also check an exact linear slope sampler to prove the minimum corner and spread are exact.
        #[derive(Debug)]
        struct TiltedNorth {
            lat0: f64,
        }
        impl TerrainSampler for TiltedNorth {
            fn sample(&self, lat: f64, _lon: f64) -> TerrainSample {
                let h = 2_000.0 + (lat - self.lat0) * 6_366_000.0 * 0.05;
                TerrainSample {
                    height_ellipsoid: h,
                    height_msl: h,
                    normal: [0.0, 0.0, 1.0],
                    friction: 0.8,
                    surface: TerrainSurface::Grass,
                    quality: TerrainQuality::Dem,
                    tile_key: "synthetic".to_owned(),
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
        let tilted = TiltedNorth { lat0: kjac.lat };
        let (_, tilted_placed) = place_kit(&layout, &kjac, &tilted, Path::new("")).expect("tilted place");
        for p in &tilted_placed {
            assert_eq!(p.quality, TerrainQuality::Dem);
            let mut lowest = f64::INFINITY;
            for (clat, clon) in p.footprint_corners_geodetic() {
                let ch = tilted.sample(clat, clon).height_ellipsoid;
                lowest = lowest.min(ch);
                assert!(
                    p.base_height_ellipsoid_m <= ch + 1e-6,
                    "{}: base {:.6} > corner {:.6}",
                    p.id,
                    p.base_height_ellipsoid_m,
                    ch
                );
            }
            // On a plane the lowest ground under the footprint is a corner: the seat lies exactly
            // SEAT_DEPTH_M under it.
            assert!(
                (p.base_height_ellipsoid_m - (lowest - SEAT_DEPTH_M)).abs() < 1e-6,
                "{}: seat {:.6}, lowest corner {:.6}",
                p.id,
                p.base_height_ellipsoid_m,
                lowest
            );
            assert!(p.surface_spread_m > 0.0, "{}: expected positive spread on tilted plane", p.id);
        }
    }

    #[test]
    fn stale_terrain_returns_not_ready_without_fallback_and_parent_quality_is_reported() {
        let layout = Layout::kjac().expect("parse KJAC layout.toml");
        let (kjac, surface) = kjac_world_surface();
        let (_, baseline) = place_kit(&layout, &kjac, surface.as_ref(), Path::new("")).expect("baseline");
        let target = baseline.iter().find(|p| p.id == "kjac_tower_arff").expect("tower arff");
        let target_corner = target.footprint_corners_geodetic()[0];

        #[derive(Debug)]
        struct SelectiveQualitySampler<'a> {
            inner: &'a dyn TerrainSampler,
            target_lat: f64,
            target_lon: f64,
            override_quality: TerrainQuality,
            override_height: Option<f64>,
        }
        impl TerrainSampler for SelectiveQualitySampler<'_> {
            fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
                let mut s = self.inner.sample(lat, lon);
                if (lat - self.target_lat).hypot(lon - self.target_lon) < 1e-8 {
                    s.quality = self.override_quality;
                    if let Some(h) = self.override_height {
                        s.height_ellipsoid = h;
                    }
                }
                s
            }
            fn geoid(&self, lat: f64, lon: f64) -> f64 {
                self.inner.geoid(lat, lon)
            }
            fn ready(&self, lat: f64, lon: f64) -> bool {
                self.inner.ready(lat, lon)
            }
        }

        // 1. A single Stale sample under one footprint corner fails closed with KitError::TerrainNotReady.
        let stale_sampler = SelectiveQualitySampler {
            inner: surface.as_ref(),
            target_lat: target_corner.0,
            target_lon: target_corner.1,
            override_quality: TerrainQuality::Stale,
            override_height: None,
        };
        let err = place_kit(&layout, &kjac, &stale_sampler, Path::new(""))
            .expect_err("Stale sample under footprint must fail with TerrainNotReady");
        assert!(
            matches!(&err, KitError::TerrainNotReady { id } if id == "kjac_tower_arff"),
            "expected TerrainNotReady for kjac_tower_arff, got {err:?}"
        );

        // 2. A non-finite height sample also fails closed with KitError::TerrainNotReady.
        let nan_sampler = SelectiveQualitySampler {
            inner: surface.as_ref(),
            target_lat: target_corner.0,
            target_lon: target_corner.1,
            override_quality: TerrainQuality::Dem,
            override_height: Some(f64::NAN),
        };
        let nan_err = place_kit(&layout, &kjac, &nan_sampler, Path::new(""))
            .expect_err("NaN sample under footprint must fail with TerrainNotReady");
        assert!(
            matches!(&nan_err, KitError::TerrainNotReady { id } if id == "kjac_tower_arff"),
            "expected TerrainNotReady for kjac_tower_arff on NaN height, got {nan_err:?}"
        );

        // 3. A Parent sample under one footprint corner is reported as TerrainQuality::Parent on that
        //    structure (worst quality across the footprint) so the app knows to re-place once z14 arrives.
        let parent_sampler = SelectiveQualitySampler {
            inner: surface.as_ref(),
            target_lat: target_corner.0,
            target_lon: target_corner.1,
            override_quality: TerrainQuality::Parent,
            override_height: None,
        };
        let (_, placed_with_parent) =
            place_kit(&layout, &kjac, &parent_sampler, Path::new("")).expect("Parent sample succeeds");
        for p in &placed_with_parent {
            if p.id == "kjac_tower_arff" {
                assert_eq!(p.quality, TerrainQuality::Parent);
            } else {
                assert!(
                    matches!(p.quality, TerrainQuality::Dem | TerrainQuality::Patched),
                    "{}: expected Dem/Patched, got {:?}",
                    p.id,
                    p.quality
                );
            }
        }
    }

    #[test]
    fn footprints_stay_clear_of_runway_strip_and_osm_pavement_and_each_other() {
        let layout = Layout::kjac().expect("parse KJAC layout.toml");
        let (kjac, surface) = kjac_world_surface();
        let (frame, placed) = place_kit(&layout, &kjac, surface.as_ref(), Path::new("")).expect("place kit");

        // 1. Clear of the catalogue runway strip (`[-length/2, +length/2] x [-width/2, +width/2]`).
        let hl = 0.5 * frame.length_m;
        let hw = 0.5 * frame.width_m;
        let rwy_quad = [[-hl, -hw], [hl, -hw], [hl, hw], [-hl, hw]];
        let rwy_obbs: Vec<[[f64; 2]; 4]> = placed
            .iter()
            .map(|p| {
                p.footprint_corners_geodetic().map(|(lat, lon)| {
                    let (a, c) = frame.project_geodetic(lat, lon);
                    [a, c]
                })
            })
            .collect();

        for (p, quad) in placed.iter().zip(&rwy_obbs) {
            let rwy_clearance = quad_to_quad_distance(quad, &rwy_quad);
            assert!(
                rwy_clearance > 0.0,
                "{} overlaps or touches the catalogue runway strip (clearance = {rwy_clearance:.3} m)",
                p.id
            );
        }

        // 2. Pairwise footprint non-overlap across all structures.
        for i in 0..placed.len() {
            for j in (i + 1)..placed.len() {
                let dist = quad_to_quad_distance(&rwy_obbs[i], &rwy_obbs[j]);
                assert!(
                    dist > 0.0,
                    "footprints '{}' and '{}' overlap (distance = {dist:.3} m)",
                    placed[i].id,
                    placed[j].id
                );
            }
        }

        // 3. Clear of every taxiway corridor and apron multipolygon in `pavement.json`.
        let pavement_path = repo_root().join("crates/vfs-world/data/pavement/KJAC/pavement.json");
        let pavement: Value =
            serde_json::from_slice(&fs::read(pavement_path).expect("read pavement.json")).expect("JSON");
        let origin_deg = pavement["origin"].as_array().expect("origin");
        let orig_lat = origin_deg[0].as_f64().expect("origin lat") * DEG;
        let orig_lon = origin_deg[1].as_f64().expect("origin lon") * DEG;
        let [pav_m_lat, pav_m_lon] = metres_per_radian(orig_lat);
        let project_pav = |lat_rad: f64, lon_rad: f64| -> [f64; 2] {
            [(lon_rad - orig_lon) * pav_m_lon, (lat_rad - orig_lat) * pav_m_lat]
        };

        let features = pavement["features"].as_array().expect("pavement features");
        assert!(!features.is_empty());

        for p in &placed {
            let allowed_on_pavement = PAVEMENT_STANDING_FIXTURES
                .iter()
                .any(|(allowed_id, reason)| !reason.is_empty() && *allowed_id == p.id);
            if allowed_on_pavement {
                continue;
            }
            let quad_pav = p.footprint_corners_geodetic().map(|(lat, lon)| project_pav(lat, lon));
            for feat in features {
                let src = &feat["source"];
                let feat_id =
                    format!("{}/{}", src["type"].as_str().unwrap_or("?"), src["id"].as_u64().unwrap_or(0));
                let geom = &feat["geometry"];
                match geom["kind"].as_str().expect("geometry kind") {
                    "corridor" => {
                        let radius = 0.5 * geom["width_m"].as_f64().expect("width_m");
                        let pts: Vec<[f64; 2]> = geom["points"]
                            .as_array()
                            .expect("corridor points")
                            .iter()
                            .map(|pt| {
                                project_pav(
                                    pt[0].as_f64().expect("lat") * DEG,
                                    pt[1].as_f64().expect("lon") * DEG,
                                )
                            })
                            .collect();
                        let min_dist = pts
                            .windows(2)
                            .map(|seg| segment_to_quad_distance(seg[0], seg[1], &quad_pav) - radius)
                            .fold(f64::INFINITY, f64::min);
                        assert!(
                            min_dist > 0.0,
                            "{} intrudes into OSM taxiway corridor {feat_id} by {:.3} m",
                            p.id,
                            -min_dist
                        );
                    }
                    "polygon" => {
                        let rings: Vec<Vec<[f64; 2]>> = geom["rings"]
                            .as_array()
                            .expect("polygon rings")
                            .iter()
                            .map(|ring| {
                                ring.as_array()
                                    .expect("ring")
                                    .iter()
                                    .map(|pt| {
                                        project_pav(
                                            pt[0].as_f64().expect("lat") * DEG,
                                            pt[1].as_f64().expect("lon") * DEG,
                                        )
                                    })
                                    .collect()
                            })
                            .collect();
                        let clearance = quad_to_multipolygon_clearance(&quad_pav, &rings);
                        assert!(
                            clearance > 0.0,
                            "{} overlaps OSM apron multipolygon {feat_id} (clearance = {clearance:.3} m)",
                            p.id
                        );
                    }
                    other => panic!("unexpected pavement geometry kind '{other}'"),
                }
            }
        }
    }

    #[test]
    fn runway_frame_cross_sign_matches_near_and_far_across_convention_and_omits_kit_papi() {
        let layout = Layout::kjac().expect("parse KJAC layout.toml");
        let (kjac, surface) = kjac_world_surface();
        let (frame, placed) = place_kit(&layout, &kjac, surface.as_ref(), Path::new("")).expect("place kit");

        // `kjac_papi4` is omitted from `layout.toml` so `place_kit` never emits a duplicate PAPI rack.
        assert_eq!(placed.len(), 7);
        assert!(placed.iter().all(|p| p.id != "kjac_papi4"), "kjac_papi4 must not be placed by kit");

        // Verify the `+Z` (`+cross_m`) side convention between the RWY 01 -> 19 frame and RWY 19 -> 01 frame:
        // - In the RWY 01 -> 19 frame (`frame`), `+cross_m > 0` is East-Southeast (right of RWY 01, left of RWY 19).
        // - In the opposite RWY 19 -> 01 frame (`rwy19_frame`), `+cross_m > 0` is West-Northwest (right of RWY 19,
        //   which maps to `-cross_m < 0` in `frame`).
        let rwy19_frame = RunwayFrame::from_catalogue(&kjac, "19", "01").expect("RWY 19 -> 01 frame");
        let (east_lat, east_lon) = frame.geodetic_at(300.0, 40.0);
        let (rwy19_along_east, rwy19_cross_east) = rwy19_frame.project_geodetic(east_lat, east_lon);
        assert!((rwy19_along_east - (-300.0)).abs() < 0.01);
        assert!(
            (rwy19_cross_east - (-40.0)).abs() < 0.01,
            "+40 m right of RWY 01 (East) must be -40 m (left) of RWY 19, got {rwy19_cross_east:.4}"
        );

        let (west_lat, west_lon) = rwy19_frame.geodetic_at(-662.5, 38.0);
        let (rwy01_along_west, rwy01_cross_west) = frame.project_geodetic(west_lat, west_lon);
        assert!((rwy01_along_west - 662.5).abs() < 0.01);
        assert!(
            (rwy01_cross_west - (-38.0)).abs() < 0.01,
            "+38 m right of RWY 19 (West) must be -38 m in the RWY 01 -> 19 frame, got {rwy01_cross_west:.4}"
        );
    }

    #[test]
    fn kit_glb_bounds_fit_within_declared_footprints_when_baked_assets_are_present() {
        let Some(assets_out) = std::env::var_os("VFS_ASSETS_OUT").map(PathBuf::from) else {
            return;
        };
        if !assets_out.join("airports/KJAC/kit").is_dir() {
            return;
        }
        let layout = Layout::kjac().expect("parse KJAC layout.toml");
        let (kjac, surface) = kjac_world_surface();
        let (_, placed) = place_kit(&layout, &kjac, surface.as_ref(), &assets_out).expect("place kit");

        for p in &placed {
            assert!(p.kit_glb.is_file(), "missing expected kit GLB {}", p.kit_glb.display());
            let bytes = fs::read(&p.kit_glb).expect("read GLB");
            assert!(bytes.len() >= 20 && &bytes[0..4] == b"glTF", "invalid GLB header");
            let json_len = u32::from_le_bytes(bytes[12..16].try_into().expect("json_len")) as usize;
            let gltf: Value = serde_json::from_slice(&bytes[20..20 + json_len]).expect("glTF JSON");

            let nodes = gltf["nodes"].as_array().expect("nodes");
            let meshes = gltf["meshes"].as_array().expect("meshes");
            let accessors = gltf["accessors"].as_array().expect("accessors");

            fn accumulate_bounds(
                node_idx: usize,
                offset: [f64; 3],
                nodes: &[Value],
                meshes: &[Value],
                accessors: &[Value],
                mins: &mut [f64; 3],
                maxs: &mut [f64; 3],
            ) {
                let node = &nodes[node_idx];
                let t = node["translation"]
                    .as_array()
                    .map(|a| {
                        [
                            a[0].as_f64().unwrap_or(0.0),
                            a[1].as_f64().unwrap_or(0.0),
                            a[2].as_f64().unwrap_or(0.0),
                        ]
                    })
                    .unwrap_or([0.0; 3]);
                let cur = [offset[0] + t[0], offset[1] + t[1], offset[2] + t[2]];
                if let Some(mesh_idx) = node["mesh"].as_u64()
                    && let Some(prims) = meshes[mesh_idx as usize]["primitives"].as_array()
                {
                    for prim in prims {
                        let pos_idx = prim["attributes"]["POSITION"].as_u64().expect("POSITION") as usize;
                        let mn = accessors[pos_idx]["min"].as_array().expect("min");
                        let mx = accessors[pos_idx]["max"].as_array().expect("max");
                        for k in 0..3 {
                            mins[k] = mins[k].min(mn[k].as_f64().expect("f64") + cur[k]);
                            maxs[k] = maxs[k].max(mx[k].as_f64().expect("f64") + cur[k]);
                        }
                    }
                }
                if let Some(children) = node["children"].as_array() {
                    for ch in children {
                        if let Some(ci) = ch.as_u64() {
                            accumulate_bounds(ci as usize, cur, nodes, meshes, accessors, mins, maxs);
                        }
                    }
                }
            }

            let mut mins = [f64::INFINITY; 3];
            let mut maxs = [f64::NEG_INFINITY; 3];
            for root in gltf["scenes"][0]["nodes"].as_array().expect("scene root nodes") {
                accumulate_bounds(
                    root.as_u64().expect("root idx") as usize,
                    [0.0; 3],
                    nodes,
                    meshes,
                    accessors,
                    &mut mins,
                    &mut maxs,
                );
            }
            let tol = 0.02;
            assert!(
                mins[0] >= -0.5 * p.footprint_x_m - tol && maxs[0] <= 0.5 * p.footprint_x_m + tol,
                "{}: GLB X=[{:.2}, {:.2}] exceeds footprint_x_m={:.2}",
                p.id,
                mins[0],
                maxs[0],
                p.footprint_x_m
            );
            assert!(
                mins[2] >= -0.5 * p.footprint_z_m - tol && maxs[2] <= 0.5 * p.footprint_z_m + tol,
                "{}: GLB Z=[{:.2}, {:.2}] exceeds footprint_z_m={:.2}",
                p.id,
                mins[2],
                maxs[2],
                p.footprint_z_m
            );
            assert!(mins[1].abs() <= tol, "{}: GLB ground min_y={:.3} is not at y=0", p.id, mins[1]);
        }
    }

    #[test]
    fn structure_footprints_match_placed_corners_and_expand_by_margin() {
        let (kjac, surface) = kjac_world_surface();
        let kbos = find_airport("KBOS").expect("KBOS in catalogue");
        let layout = Layout::kjac().expect("parse KJAC layout");
        assert!(layout.structure_footprints(&kbos, 0.0).is_err());
        assert!(layout.structure_footprints(&kjac, -1.0).is_err());

        let (_frame, placed) =
            place_kit(&layout, &kjac, surface.as_ref(), Path::new("/tmp")).expect("place kit");
        let exact = layout.structure_footprints(&kjac, 0.0).expect("exact footprints");
        let padded = layout.structure_footprints(&kjac, 2.0).expect("padded footprints");
        assert_eq!(exact.len(), placed.len());
        assert_eq!(padded.len(), placed.len());

        for (fp, p) in exact.iter().zip(&placed) {
            assert_eq!(fp.id, p.id);
            let placed_corners = p.footprint_corners_geodetic();
            for (a, b) in fp.corners.iter().zip(&placed_corners) {
                assert!((a.0 - b.0).abs() < 1e-12 && (a.1 - b.1).abs() < 1e-12);
            }
        }
        for (e, p) in exact.iter().zip(&padded) {
            let span = |c: &[(f64, f64); 4]| (c[0].0 - c[2].0).hypot(c[0].1 - c[2].1);
            assert!(
                span(&p.corners) > span(&e.corners),
                "padded footprint must strictly exceed exact footprint"
            );
        }
    }

    // ---- docs/design/m8-kit-placement.md, gates 1 to 3 ----

    /// Forwards only `sample` (and the two required reads), so placement through it takes
    /// `height_and_quality`'s default: today's read.
    #[derive(Debug)]
    struct SampleOnly<'a>(&'a dyn TerrainSampler);

    impl TerrainSampler for SampleOnly<'_> {
        fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
            self.0.sample(lat, lon)
        }
        fn geoid(&self, lat: f64, lon: f64) -> f64 {
            self.0.geoid(lat, lon)
        }
        fn ready(&self, lat: f64, lon: f64) -> bool {
            self.0.ready(lat, lon)
        }
    }

    fn quality_index(quality: TerrainQuality) -> usize {
        match quality {
            TerrainQuality::Patched => 0,
            TerrainQuality::Dem => 1,
            TerrainQuality::Parent => 2,
            TerrainQuality::Stale => 3,
        }
    }

    /// Compares the cheaper read with `sample` at every point of an `n` by `n` grid over
    /// `[south, west, north, east]`, bit for bit, and counts each quality met.
    fn compare_reads(
        surface: &dyn TerrainSampler,
        [south, west, north, east]: [f64; 4],
        n: usize,
    ) -> [usize; 4] {
        let mut counts = [0; 4];
        for i in 0..n {
            let lat = south + (north - south) * (i as f64 + 0.5) / n as f64;
            for j in 0..n {
                let lon = west + (east - west) * (j as f64 + 0.5) / n as f64;
                let full = surface.sample(lat, lon);
                let (height, quality) = surface.height_and_quality(lat, lon);
                assert_eq!(
                    height.to_bits(),
                    full.height_ellipsoid.to_bits(),
                    "height at ({lat}, {lon}): {height} against sample's {}",
                    full.height_ellipsoid
                );
                assert_eq!(quality, full.quality, "quality at ({lat}, {lon})");
                counts[quality_index(quality)] += 1;
            }
        }
        counts
    }

    fn kjac_geoid() -> Arc<Geoid> {
        let bytes = fs::read(repo_root().join("public/assets/geoid-egm96-15.pgm")).expect("read geoid");
        Arc::new(Geoid::parse_pgm(&bytes).expect("parse EGM96 PGM"))
    }

    /// Gate 1: the cheaper read is `sample`'s height and quality, bit for bit, on the fixture
    /// surface over its nine z11 tiles and the kit's box, and on empty snapshots (Stale).
    #[test]
    fn height_and_quality_is_samples_height_and_quality_bit_for_bit() {
        use vfs_world::surface::HeldSurface;
        let (kjac, surface) = kjac_world_surface();
        let kit_box = Layout::kjac().unwrap().bounds(&kjac, 2.0).unwrap();
        // The fixture's z11 tiles: x 393 to 395, y 746 to 748.
        let n = 2048.0_f64;
        let lat_of = |y: f64| (std::f64::consts::PI * (1.0 - 2.0 * y / n)).sinh().atan();
        let lon_of = |x: f64| x / n * std::f64::consts::TAU - std::f64::consts::PI;
        let z11_box = [lat_of(749.0), lon_of(393.0), lat_of(746.0), lon_of(396.0)];

        let mut fixture = compare_reads(surface.as_ref(), z11_box, 300);
        let in_box = compare_reads(surface.as_ref(), kit_box, 200);
        for (total, more) in fixture.iter_mut().zip(in_box) {
            *total += more;
        }
        eprintln!(
            "fixture reads: Patched {}, Dem {}, Parent {}, Stale {}",
            fixture[0], fixture[1], fixture[2], fixture[3]
        );
        for (name, count) in [("Patched", fixture[0]), ("Dem", fixture[1]), ("Parent", fixture[2])] {
            assert!(count >= 100, "the fixture grids met {name} {count} times, fewer than 100");
        }

        let empty = SurfaceSnapshot::new(kjac_geoid());
        let mut held = SurfaceSnapshot::new(kjac_geoid());
        held.set_fallback(Some(HeldSurface { height_msl: 1_900.0, tile_key: "14/3152/5981".into() }))
            .unwrap();
        let mut stale = compare_reads(&empty, kit_box, 50);
        let more = compare_reads(&held, kit_box, 50);
        for (total, more) in stale.iter_mut().zip(more) {
            *total += more;
        }
        eprintln!("empty reads: Stale {}", stale[3]);
        assert!(stale[3] >= 100, "the empty snapshots met Stale {} times, fewer than 100", stale[3]);
    }

    /// Every float of a placement, by its bits, with its strings and quality.
    fn placement_bits(placed: &PlacedStructure) -> (String, String, PathBuf, TerrainQuality, Vec<u64>) {
        let mut bits: Vec<u64> = placed.origin_ecef.to_array().iter().map(|v| v.to_bits()).collect();
        bits.extend(placed.model_to_ecef.to_cols_array().iter().map(|v| v.to_bits()));
        bits.extend(
            [
                placed.lat_rad,
                placed.lon_rad,
                placed.heading_rad,
                placed.base_height_ellipsoid_m,
                placed.surface_spread_m,
                placed.footprint_x_m,
                placed.footprint_z_m,
                placed.height_y_m,
            ]
            .iter()
            .map(|v| v.to_bits()),
        );
        (placed.id.clone(), placed.label.clone(), placed.kit_glb.clone(), placed.quality, bits)
    }

    /// Gate 2: placing through the cheaper read gives what placing through `sample` does, field
    /// for field and bit for bit, and the same refusal where the terrain isn't ready.
    #[test]
    fn placement_through_the_cheaper_read_is_the_same() {
        let (kjac, surface) = kjac_world_surface();
        let root = Path::new("/tmp");
        let (frame, direct) = place_kjac_kit(&kjac, surface.as_ref(), root).expect("place directly");
        let (frame_before, before) =
            place_kjac_kit(&kjac, &SampleOnly(surface.as_ref()), root).expect("place through sample");
        assert_eq!(format!("{frame:?}"), format!("{frame_before:?}"), "the runway frame");
        assert_eq!(direct.len(), before.len());
        assert_eq!(direct.len(), Layout::kjac().unwrap().structures.len());
        for (now, then) in direct.iter().zip(&before) {
            assert_eq!(placement_bits(now), placement_bits(then), "structure {}", now.id);
        }

        let empty = SurfaceSnapshot::new(kjac_geoid());
        let refused = place_kjac_kit(&kjac, &empty, root).expect_err("an empty surface isn't ready");
        let refused_before =
            place_kjac_kit(&kjac, &SampleOnly(&empty), root).expect_err("nor through sample");
        assert!(matches!(refused, KitError::TerrainNotReady { .. }), "{refused:?}");
        assert_eq!(refused, refused_before);
    }

    /// Gate 3, timing, run in release: `cargo test --release -p vfs-airport --lib
    /// placement_through_the_cheaper_read_costs -- --ignored --nocapture`. The median of 15
    /// direct placements is at most a quarter of the median of 15 through `sample`.
    #[test]
    #[ignore = "timing: run in release, by hand (docs/design/m8-kit-placement.md, gate 3)"]
    fn placement_through_the_cheaper_read_costs_at_most_a_quarter() {
        use std::time::Instant;
        let (kjac, surface) = kjac_world_surface();
        let root = Path::new("/tmp");
        let median = |sampler: &dyn TerrainSampler| {
            place_kjac_kit(&kjac, sampler, root).expect("warm");
            let mut ms: Vec<f64> = (0..15)
                .map(|_| {
                    let started = Instant::now();
                    place_kjac_kit(&kjac, sampler, root).expect("place");
                    started.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            ms.sort_by(f64::total_cmp);
            (ms[7], ms[0], ms[14])
        };
        let before = median(&SampleOnly(surface.as_ref()));
        let now = median(surface.as_ref());
        eprintln!(
            "through sample: median {:.1} ms (min {:.1}, max {:.1}); direct: median {:.1} ms (min {:.1}, max {:.1}); ratio {:.3}",
            before.0,
            before.1,
            before.2,
            now.0,
            now.1,
            now.2,
            now.0 / before.0
        );
        assert!(now.0 <= 0.25 * before.0, "direct {:.1} ms against {:.1} ms through sample", now.0, before.0);
    }
}
