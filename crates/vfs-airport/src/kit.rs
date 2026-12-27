//! Airport building-kit placement from `layout.toml` (schema 1 or schema 2) or procedural Tier 2
//! rules onto the catalogue runway and physics surface.
//!
//! Each structure in `[[structures]]` is anchored either in the midpoint frame of a physical
//! runway strip built by `geometry::strips` or directly by geodetic `(lat_deg, lon_deg,
//! heading_true_deg)` in layout schema 2, oriented in VectorFS Model space (`+X` forward, `+Y` up,
//! `+Z` right per `assets-src/blender/CONVENTIONS.md`) on the local geodetic level at the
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
pub use crate::kit_procedural::{
    BEACON_BUILDING_CLEARANCE_M, BEACON_CENTERLINE_CLEARANCE_M, BEACON_PAVEMENT_CLEARANCE_M,
    BuildingFootprint, FEATURED_AIRPORT_ICAOS, FIXTURE_WATER_CLEARANCE_M, MAPPED_WINDSOCK, Near, NearTile,
    PavementObstacles, RUNWAY_SHOULDER_M, WINDSOCK_BUILDING_CLEARANCE_M, WINDSOCK_PAVEMENT_CLEARANCE_M,
    WINDSOCK_RUNWAY_CLEARANCE_M, WaterOutline, is_featured_airport, procedural_kit,
    procedural_kit_with_obstacles,
};

/// Embedded reference layout for Jackson Hole Airport (`assets-src/airports/KJAC/layout.toml`).
pub const KJAC_LAYOUT_TOML: &str = include_str!("../../../assets-src/airports/KJAC/layout.toml");

/// Maximum spacing between surface height samples across a structure footprint, in metres.
const FOOTPRINT_SAMPLE_STEP_M: f64 = 0.5;
/// How far below the lowest surface under its footprint a structure is seated, in metres. The
/// drawn terrain is flat between its mesh vertices, so where the surface curves it lies a few
/// centimetres off it (1.6 cm below the KJAC terminal's base at zoom 17, with the pavement's
/// shoulder), and a base seated exactly at the surface showed the sky beneath a wall.
pub const SEAT_DEPTH_M: f64 = 0.1;

fn default_nan() -> f64 {
    f64::NAN
}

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

/// Data-driven dusk/night emissive profile for a kit structure (`emission_profile` in layout schema 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmissionProfile {
    /// No dusk/night emission.
    #[default]
    None,
    /// Air traffic control tower (cab glow, obstruction light, rooftop rotating beacon).
    Tower,
    /// FBO / GA hangar (apron floodlight hoods and fascia signage).
    Hangar,
    /// Passenger terminal / concourse bay (interior glow, eave floods, fascia/gate signage).
    Terminal,
    /// Freestanding rotating aerodrome beacon tower (green/white beacon lenses and obstruction light).
    Beacon,
    /// Lighted airfield windsock (top red obstruction light).
    Windsock,
    /// Above-ground fuel farm (placard lighting).
    FuelFarm,
    /// Internally lighted airfield taxiway signs.
    TaxiwaySigns,
}

/// Parsed airport kit layout (`assets-src/airports/<ICAO>/layout.toml`, schema 1 or schema 2).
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
///
/// - In **layout schema 1**, every structure anchors in `Layout::runway`'s local frame using
///   `(along_m, cross_m, heading_local_deg)`.
/// - In **layout schema 2**, each structure anchors EITHER by geodetic
///   `(lat_deg, lon_deg, heading_true_deg)` OR by runway-relative
///   `(along_m, cross_m, heading_local_deg)` (with optional `runway = "04L/22R"` selecting a
///   specific strip on multi-runway hubs).
#[derive(Debug, Clone, Deserialize)]
pub struct StructureSpec {
    pub id: String,
    pub kit_glb: String,
    pub label: String,
    #[serde(default = "default_nan")]
    pub along_m: f64,
    #[serde(default = "default_nan")]
    pub cross_m: f64,
    #[serde(default = "default_nan")]
    pub heading_local_deg: f64,
    /// Optional `"<primary>/<reciprocal>"` runway strip override for schema 2 runway-relative anchors.
    #[serde(default)]
    pub runway: Option<String>,
    /// Geodetic latitude in degrees (schema 2 geodetic anchor).
    #[serde(default)]
    pub lat_deg: Option<f64>,
    /// Geodetic longitude in degrees (schema 2 geodetic anchor).
    #[serde(default)]
    pub lon_deg: Option<f64>,
    /// True heading of Model `+X` clockwise from North in degrees (schema 2 geodetic anchor).
    #[serde(default)]
    pub heading_true_deg: Option<f64>,
    pub footprint_x_m: f64,
    pub footprint_z_m: f64,
    pub height_y_m: f64,
    /// Optional data-driven dusk/night lighting profile (schema 2).
    #[serde(default)]
    pub emission_profile: Option<EmissionProfile>,
    /// Optional published/OSM height citation (e.g. FAA/AIP or OSM `height` tag for ATC towers).
    #[serde(default)]
    pub height_source: Option<String>,
}

impl StructureSpec {
    /// Builds a schema-2 geodetically anchored structure specification.
    #[allow(clippy::too_many_arguments)]
    pub fn geodetic(
        id: impl Into<String>,
        kit_glb: impl Into<String>,
        label: impl Into<String>,
        lat_deg: f64,
        lon_deg: f64,
        heading_true_deg: f64,
        footprint_x_m: f64,
        footprint_z_m: f64,
        height_y_m: f64,
        emission_profile: Option<EmissionProfile>,
    ) -> Self {
        Self {
            id: id.into(),
            kit_glb: kit_glb.into(),
            label: label.into(),
            along_m: f64::NAN,
            cross_m: f64::NAN,
            heading_local_deg: f64::NAN,
            runway: None,
            lat_deg: Some(lat_deg),
            lon_deg: Some(lon_deg),
            heading_true_deg: Some(heading_true_deg),
            footprint_x_m,
            footprint_z_m,
            height_y_m,
            emission_profile,
            height_source: None,
        }
    }

    fn has_any_geodetic(&self) -> bool {
        self.lat_deg.is_some() || self.lon_deg.is_some() || self.heading_true_deg.is_some()
    }

    fn has_any_runway_local(&self) -> bool {
        !self.along_m.is_nan() || !self.cross_m.is_nan() || !self.heading_local_deg.is_nan()
    }
}

/// Returns the embedded curated [`Layout`] for `icao` if one exists (`KJAC` today; featured Tier 1
/// hubs are added one by one in Step 6c), or `Ok(None)` when `icao` has no curated layout.
pub fn layout_for(icao: &str) -> Result<Option<Layout>, KitError> {
    if icao.eq_ignore_ascii_case("KJAC") { Ok(Some(Layout::kjac()?)) } else { Ok(None) }
}

impl Layout {
    /// Whether two layouts hold the same values. Not `==`: a structure's unused anchor is NaN, which
    /// equals nothing, itself included. Debug prints a number's every digit.
    pub fn same_as(&self, other: &Self) -> bool {
        format!("{self:?}") == format!("{other:?}")
    }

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

    /// Validates this layout fail-closed against schema 1 or schema 2 invariants.
    pub fn validate(&self) -> Result<(), KitError> {
        if self.schema_version != 1 && self.schema_version != 2 {
            return Err(KitError::InvalidLayout(format!(
                "unsupported schema_version {} (expected 1 or 2)",
                self.schema_version
            )));
        }
        let icao = self.icao.as_str();
        if icao.is_empty()
            || icao.len() > 10
            || icao.starts_with('-')
            || icao.ends_with('-')
            || !icao.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(KitError::InvalidLayout(format!("invalid icao '{}'", self.icao)));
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
            if resolve_kit_glb_for_schema(Path::new(""), &self.icao, &s.kit_glb, self.schema_version).is_err()
            {
                return Err(KitError::InvalidLayout(format!(
                    "structure '{}' has invalid relative kit_glb '{}'",
                    s.id, s.kit_glb
                )));
            }
            if ![s.footprint_x_m, s.footprint_z_m, s.height_y_m].into_iter().all(f64::is_finite)
                || s.footprint_x_m <= 0.0
                || s.footprint_z_m <= 0.0
                || s.height_y_m <= 0.0
            {
                return Err(KitError::InvalidLayout(format!(
                    "structure '{}' has non-finite or non-positive bounds",
                    s.id
                )));
            }

            if self.schema_version == 1 {
                if s.has_any_geodetic() || s.runway.is_some() {
                    return Err(KitError::InvalidLayout(format!(
                        "structure '{}' uses schema 2 anchor fields in schema_version 1",
                        s.id
                    )));
                }
                if ![s.along_m, s.cross_m, s.heading_local_deg].into_iter().all(f64::is_finite) {
                    return Err(KitError::InvalidLayout(format!(
                        "structure '{}' has non-finite runway-local coordinates",
                        s.id
                    )));
                }
            } else {
                let any_geo = s.has_any_geodetic();
                let any_local = s.has_any_runway_local();
                if any_geo && (any_local || s.runway.is_some()) {
                    return Err(KitError::InvalidLayout(format!(
                        "structure '{}' mixes geodetic and runway-relative anchor fields",
                        s.id
                    )));
                }
                if any_geo {
                    let (Some(lat), Some(lon), Some(hdg)) = (s.lat_deg, s.lon_deg, s.heading_true_deg) else {
                        return Err(KitError::InvalidLayout(format!(
                            "structure '{}' has incomplete geodetic anchor (requires lat_deg, lon_deg, heading_true_deg)",
                            s.id
                        )));
                    };
                    if ![lat, lon, hdg].into_iter().all(f64::is_finite)
                        || lat.abs() > 85.0
                        || lon.abs() > 180.0
                    {
                        return Err(KitError::InvalidLayout(format!(
                            "structure '{}' has non-finite or out-of-range geodetic coordinates",
                            s.id
                        )));
                    }
                } else {
                    if ![s.along_m, s.cross_m, s.heading_local_deg].into_iter().all(f64::is_finite) {
                        return Err(KitError::InvalidLayout(format!(
                            "structure '{}' must provide finite (along_m, cross_m, heading_local_deg) or geodetic coordinates",
                            s.id
                        )));
                    }
                    if let Some(pair) = &s.runway {
                        split_runway_pair(pair).ok_or_else(|| {
                            KitError::InvalidLayout(format!(
                                "structure '{}' has invalid runway pair '{pair}' (expected '<primary>/<reciprocal>')",
                                s.id
                            ))
                        })?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Computes horizontal geodetic footprints for every structure in this layout anchored to
    /// `airport`, expanded on all four sides by `margin_m` (>= 0, metres). Does not require
    /// streamed terrain elevation.
    pub fn structure_footprints(
        &self,
        airport: &Airport,
        margin_m: f64,
    ) -> Result<Vec<StructureFootprint>, KitError> {
        self.validate()?;
        if !margin_m.is_finite() || margin_m < 0.0 {
            return Err(KitError::InvalidLayout(format!("invalid footprint margin {margin_m}")));
        }
        if !self.icao.eq_ignore_ascii_case(&airport.icao) {
            return Err(KitError::AirportMismatch {
                layout_icao: self.icao.clone(),
                airport_icao: airport.icao.clone(),
            });
        }
        let default_frame =
            RunwayFrame::from_catalogue(airport, &self.runway.id_primary, &self.runway.id_reciprocal)?;
        let mut out = Vec::with_capacity(self.structures.len());
        for spec in &self.structures {
            let (lat_rad, lon_rad, heading_rad) = resolve_structure_pose(spec, airport, &default_frame)?;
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

fn split_runway_pair(pair: &str) -> Option<(&str, &str)> {
    let (primary, reciprocal) = pair.split_once('/')?;
    if primary.is_empty() || reciprocal.is_empty() || reciprocal.contains('/') {
        return None;
    }
    Some((primary, reciprocal))
}

fn resolve_structure_pose(
    spec: &StructureSpec,
    airport: &Airport,
    default_frame: &RunwayFrame,
) -> Result<(f64, f64, f64), KitError> {
    if let (Some(lat_deg), Some(lon_deg), Some(heading_true_deg)) =
        (spec.lat_deg, spec.lon_deg, spec.heading_true_deg)
    {
        return Ok((
            lat_deg * DEG,
            lon_deg * DEG,
            (heading_true_deg * DEG).rem_euclid(std::f64::consts::TAU),
        ));
    }
    let frame = match &spec.runway {
        Some(pair) => {
            let (primary, reciprocal) = split_runway_pair(pair).ok_or_else(|| {
                KitError::InvalidLayout(format!("structure '{}' has invalid runway pair '{pair}'", spec.id))
            })?;
            RunwayFrame::from_catalogue(airport, primary, reciprocal)?
        }
        None => *default_frame,
    };
    let (lat_rad, lon_rad) = frame.geodetic_at(spec.along_m, spec.cross_m);
    let heading_rad = (frame.heading_rad + spec.heading_local_deg * DEG).rem_euclid(std::f64::consts::TAU);
    Ok((lat_rad, lon_rad, heading_rad))
}

fn is_clean_relative_glb(raw: &str) -> bool {
    if raw.is_empty() || raw.contains('\\') || raw.contains(':') {
        return false;
    }
    let path = Path::new(raw);
    if path.is_absolute() || path.extension().and_then(|e| e.to_str()) != Some("glb") {
        return false;
    }
    path.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Validates and resolves a `kit_glb` path under `assets_root` for layout `icao`.
///
/// Accepts:
/// - `"kit/<file>.glb"` -> `<assets_root>/airports/<ICAO>/kit/<file>.glb`
/// - `"common/kit/<file>.glb"` or `"airports/common/kit/<file>.glb"` ->
///   `<assets_root>/airports/common/kit/<file>.glb`
/// - `"airports/<ICAO>/kit/<file>.glb"` -> `<assets_root>/airports/<ICAO>/kit/<file>.glb`
///
/// Rejects path traversal (`..`, `.`), absolute paths, backslashes, drive prefixes, non-`.glb`
/// files, and cross-airport paths.
pub fn resolve_kit_glb_path(assets_root: &Path, icao: &str, raw: &str) -> Result<PathBuf, KitError> {
    resolve_kit_glb_for_schema(assets_root, icao, raw, 2)
}

/// Validates and resolves a `kit_glb` path under `assets_root` for layout `icao` using the given
/// `schema_version`'s path rules (schema 1 accepts paths relative to `airports/<ICAO>/`; schema 2
/// requires `kit/`, `common/kit/`, `airports/common/kit/`, or `airports/<ICAO>/kit/`).
pub fn resolve_kit_glb_for_schema(
    assets_root: &Path,
    icao: &str,
    raw: &str,
    schema_version: u32,
) -> Result<PathBuf, KitError> {
    if !is_clean_relative_glb(raw) {
        return Err(KitError::InvalidLayout(format!("invalid relative kit_glb '{raw}'")));
    }
    let parts: Vec<&str> = raw.split('/').collect();
    if schema_version == 1 {
        return Ok(assets_root.join("airports").join(icao).join(raw));
    }
    match parts.as_slice() {
        ["kit", file] if !file.is_empty() => {
            Ok(assets_root.join("airports").join(icao).join("kit").join(file))
        }
        ["common", "kit", file] if !file.is_empty() => {
            Ok(assets_root.join("airports").join("common").join("kit").join(file))
        }
        ["airports", "common", "kit", file] if !file.is_empty() => {
            Ok(assets_root.join("airports").join("common").join("kit").join(file))
        }
        ["airports", target_icao, "kit", file]
            if target_icao.eq_ignore_ascii_case(icao) && !file.is_empty() =>
        {
            Ok(assets_root.join("airports").join(icao).join("kit").join(file))
        }
        _ => Err(KitError::InvalidLayout(format!(
            "kit_glb '{raw}' must resolve under airports/{icao}/kit/ or airports/common/kit/"
        ))),
    }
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

/// Midpoint-anchored local runway coordinate frame derived from `geometry::strips`.
///
/// Axes match `layout.toml` and `geometry`:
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
    pub start_displaced_m: f64,
    pub end_displaced_m: f64,
    pub length_m: f64,
    pub width_m: f64,
    pub heading_rad: f64,
    metres_lat: f64,
    metres_lon: f64,
    along_ne: [f64; 2],
    cross_ne: [f64; 2],
}

impl RunwayFrame {
    /// Builds the midpoint runway frame directly from a pair of runway end entries (preserving
    /// distinct parallel strips even when they share the same designators).
    pub fn from_ends(
        start: &vfs_world::airports::Runway,
        end: &vfs_world::airports::Runway,
    ) -> Result<Self, KitError> {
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
            start_displaced_m: start.displaced.unwrap_or(0.0),
            end_displaced_m: end.displaced.unwrap_or(0.0),
            length_m,
            width_m: start.width,
            heading_rad,
            metres_lat,
            metres_lon,
            along_ne,
            cross_ne,
        })
    }

    /// Builds the midpoint runway frame for `(primary_id, reciprocal_id)` from `airport`'s catalogue `geometry::strips`.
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

        Self::from_ends(start, end)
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
    /// Optional data-driven dusk/night lighting profile (schema 2; `None` in schema 1).
    pub emission_profile: Option<EmissionProfile>,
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

pub(crate) fn footprint_corners_at(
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

/// Places every structure in `layout` onto `airport` and `surface`.
///
/// Supports both layout schema 1 (runway-relative anchors under `layout.runway`, bit-identical
/// to [`place_kjac_kit`]) and layout schema 2 (geodetic `(lat_deg, lon_deg, heading_true_deg)` or
/// per-structure named runway anchors, plus `airports/common/kit/` asset paths).
/// Returns [`KitError::TerrainNotReady`] if any sample under a structure's footprint is
/// [`TerrainQuality::Stale`] or non-finite, and records the worst [`TerrainQuality`] sampled under
/// each footprint on [`PlacedStructure::quality`].
/// `assets_root` prefixes `airports/<ICAO>/kit/` or `airports/common/kit/` (pass `Path::new("")`
/// for paths relative to `$VFS_ASSETS_OUT`).
pub fn place_kit(
    layout: &Layout,
    airport: &Airport,
    surface: &dyn TerrainSampler,
    assets_root: &Path,
) -> Result<(RunwayFrame, Vec<PlacedStructure>), KitError> {
    layout.validate()?;
    if !layout.icao.eq_ignore_ascii_case(&airport.icao) {
        return Err(KitError::AirportMismatch {
            layout_icao: layout.icao.clone(),
            airport_icao: airport.icao.clone(),
        });
    }
    let frame =
        RunwayFrame::from_catalogue(airport, &layout.runway.id_primary, &layout.runway.id_reciprocal)?;
    let mut placed = Vec::with_capacity(layout.structures.len());

    for spec in &layout.structures {
        let (lat_rad, lon_rad, heading_rad) = resolve_structure_pose(spec, airport, &frame)?;
        let kit_glb =
            resolve_kit_glb_for_schema(assets_root, &layout.icao, &spec.kit_glb, layout.schema_version)?;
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
            kit_glb,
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
            emission_profile: spec.emission_profile,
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

    use crate::kit_procedural::{
        quad_to_multipolygon_clearance, quad_to_polygon_clearance, quad_to_quad_distance,
        segment_to_quad_distance,
    };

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

    // -----------------------------------------------------------------------
    // M8 Part 6 Frozen Gates 6.1, 6.2, 6.3
    // -----------------------------------------------------------------------

    #[derive(Debug)]
    struct FlatSampler {
        height_ellipsoid: f64,
    }

    impl TerrainSampler for FlatSampler {
        fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
            TerrainSample {
                height_ellipsoid: self.height_ellipsoid,
                height_msl: self.height_ellipsoid,
                normal: [0.0, 0.0, 1.0],
                friction: 0.8,
                surface: TerrainSurface::Grass,
                quality: TerrainQuality::Dem,
                tile_key: "flat".to_owned(),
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

    fn make_runway_pair(
        mid_lat_rad: f64,
        mid_lon_rad: f64,
        heading_deg: f64,
        length_m: f64,
        width_m: f64,
        id_primary: &str,
        id_reciprocal: &str,
    ) -> [vfs_world::airports::Runway; 2] {
        let [m_lat, m_lon] = metres_per_radian(mid_lat_rad);
        let hdg = heading_deg * DEG;
        let (sin_h, cos_h) = hdg.sin_cos();
        let half = 0.5 * length_m;
        let p_lat = mid_lat_rad - half * cos_h / m_lat;
        let p_lon = mid_lon_rad - half * sin_h / m_lon;
        let r_lat = mid_lat_rad + half * cos_h / m_lat;
        let r_lon = mid_lon_rad + half * sin_h / m_lon;
        let recip_hdg = ((heading_deg + 180.0).rem_euclid(360.0)) * DEG;
        [
            vfs_world::airports::Runway {
                id: id_primary.to_owned(),
                lat: p_lat,
                lon: p_lon,
                end_lat: r_lat,
                end_lon: r_lon,
                elevation: 100.0,
                end_elevation: 100.0,
                width: width_m,
                length: length_m,
                heading: hdg,
                displaced: None,
                undulation: None,
                dress: None,
            },
            vfs_world::airports::Runway {
                id: id_reciprocal.to_owned(),
                lat: r_lat,
                lon: r_lon,
                end_lat: p_lat,
                end_lon: p_lon,
                elevation: 100.0,
                end_elevation: 100.0,
                width: width_m,
                length: length_m,
                heading: recip_hdg,
                displaced: None,
                undulation: None,
                dress: None,
            },
        ]
    }

    fn synthetic_airport(icao: &str, runways: Vec<vfs_world::airports::Runway>) -> Airport {
        Airport {
            icao: icao.to_owned(),
            name: format!("Synthetic {icao}"),
            lat: 40.0 * DEG,
            lon: -105.0 * DEG,
            elevation: 100.0,
            runways,
        }
    }

    fn box_ring(
        frame: &RunwayFrame,
        along_min: f64,
        along_max: f64,
        cross_min: f64,
        cross_max: f64,
    ) -> Vec<(f64, f64)> {
        let p0 = frame.geodetic_at(along_min, cross_min);
        let p1 = frame.geodetic_at(along_max, cross_min);
        let p2 = frame.geodetic_at(along_max, cross_max);
        let p3 = frame.geodetic_at(along_min, cross_max);
        vec![p0, p1, p2, p3, p0]
    }

    /// Gate 6.1: `place_kit` on `KJAC_LAYOUT_TOML` (and `layout_for("KJAC")`) produces bit-identical
    /// ECEF origins, `model_to_ecef` matrices, and footprint vertices to `d50df6f0`'s `place_kjac_kit`
    /// on Linux (and within 1 mm / 1e-6 elsewhere where platform `sin_cos` may differ by ULPs).
    #[test]
    fn gate_6_1_place_kit_kjac_is_bit_identical_to_place_kjac_kit() {
        struct PinnedPlacement {
            id: &'static str,
            kit_glb: &'static str,
            origin_ecef: [u64; 3],
            model_to_ecef: [u64; 9],
            seat: u64,
            spread: u64,
        }
        struct PinnedFootprint {
            id: &'static str,
            corners: [(u64, u64); 4],
        }

        // Captured directly from `d50df6f0` on Linux x86_64.
        const PINNED_PLACED: [PinnedPlacement; 7] = [
            PinnedPlacement {
                id: "kjac_terminal",
                kit_glb: "/assets/airports/KJAC/kit/kjac_terminal.glb",
                origin_ecef: [0xc139000d4c309958, 0xc15082317ff6b085, 0x4150b307f3aea902],
                model_to_ecef: [
                    0xbfe990fc154b0358,
                    0x3fe19a24c08ba60f,
                    0x3fcf1ea3d13e8880,
                    0xbfd068ba8c8a3f12,
                    0xbfe5abcbd06b831a,
                    0x3fe611b74f3486c6,
                    0x3fe16883596b704c,
                    0x3fdf465ed7fdc394,
                    0x3fe5d3be01cc4859,
                ],
                seat: 0x409e6fe7b5f0bbb8,
                spread: 0x3ff0bcfa9a57fc00,
            },
            PinnedPlacement {
                id: "kjac_fbo_hangar",
                kit_glb: "/assets/airports/KJAC/kit/kjac_fbo_hangar.glb",
                origin_ecef: [0xc13900610f14ea6e, 0xc150824b19afd622, 0x4150b2e66f07d63d],
                model_to_ecef: [
                    0xbfe990f6cc734a8b,
                    0x3fe19a263d658248,
                    0x3fcf1edbd121191d,
                    0xbfd068f1e7eede2f,
                    0xbfe5abedebed97f0,
                    0x3fe6118b86a916d0,
                    0x3fe1687e10a7422a,
                    0x3fdf45fcf4a861d9,
                    0x3fe5d3e548e1abc4,
                ],
                seat: 0x409e695ac548e36d,
                spread: 0x3ff4914d37f65800,
            },
            PinnedPlacement {
                id: "kjac_t_hangars",
                kit_glb: "/assets/airports/KJAC/kit/kjac_t_hangars.glb",
                origin_ecef: [0xc138fe4477296cd1, 0xc15081cf35474d1c, 0x4150b3948c99d805],
                model_to_ecef: [
                    0xbfe9912dffefec9d,
                    0x3fe199f6481c461a,
                    0x3fcf1db833a01e9c,
                    0xbfd0678d8150683f,
                    0xbfe5ab4933c33559,
                    0x3fe6126f7f962321,
                    0x3fe16880f86d7eb2,
                    0x3fdf483167df420c,
                    0x3fe5d318bf778d49,
                ],
                seat: 0x409e81ff568b7726,
                spread: 0x3ff4dfefa9bfb000,
            },
            PinnedPlacement {
                id: "kjac_tower_arff",
                kit_glb: "/assets/airports/KJAC/kit/kjac_tower_arff.glb",
                origin_ecef: [0xc138ffa07d30174d, 0xc1508221fc05f73f, 0x4150b3216f8af050],
                model_to_ecef: [
                    0xbfe9910bfe2bce53,
                    0x3fe19a12605a7bee,
                    0x3fcf1e78fc7ed832,
                    0xbfd06872fd1fe280,
                    0xbfe5abb7421dd9a7,
                    0x3fe611d8cb952108,
                    0x3fe1687cd8aaedea,
                    0x3fdf46c12f2006b0,
                    0x3fe5d39ff7345453,
                ],
                seat: 0x409e7168ada5543a,
                spread: 0x3ff5b0c4c4284000,
            },
            PinnedPlacement {
                id: "kjac_fuel_farm",
                kit_glb: "/assets/airports/KJAC/kit/kjac_fuel_farm.glb",
                origin_ecef: [0xc138fe0c59de769e, 0xc15081c262039f1b, 0x4150b3a6ab110a67],
                model_to_ecef: [
                    0xbfe99133be18269b,
                    0x3fe199f14939502a,
                    0x3fcf1d99eaa1aef7,
                    0xbfd0676878bac5cb,
                    0xbfe5ab3819540c1e,
                    0x3fe612872b8a7f4b,
                    0x3fe1688142af162d,
                    0x3fdf486c09b9f500,
                    0x3fe5d303819313ca,
                ],
                seat: 0x409e85793a0d904d,
                spread: 0x3fed793e4ee7b800,
            },
            PinnedPlacement {
                id: "kjac_windsock",
                kit_glb: "/assets/airports/KJAC/kit/kjac_windsock.glb",
                origin_ecef: [0xc138fed4790452f8, 0xc15081a8b1bc34f1, 0x4150b3ad8018bd9d],
                model_to_ecef: [
                    0x3fe168b5be54e1f0,
                    0x3fdf480d6d1af05e,
                    0x3fe5d2fb8b93c600,
                    0xbfd067ebb4d9821f,
                    0xbfe5ab1639235baf,
                    0x3fe612900a9fc71f,
                    0x3fe990faf4673709,
                    0xbfe19a450627b002,
                    0xbfcf1d8e90fcc7f1,
                ],
                seat: 0x409e87be6201e0fa,
                spread: 0x3fb2142ac29b8000,
            },
            PinnedPlacement {
                id: "kjac_taxiway_signs",
                kit_glb: "/assets/airports/KJAC/kit/kjac_taxiway_signs.glb",
                origin_ecef: [0xc138fdcce304636a, 0xc150817ce1ce1286, 0x4150b3f1e3aee518],
                model_to_ecef: [
                    0x3fe04692cccf14b5,
                    0xbfe671536a6e0a37,
                    0xbfdff6d9bd245fce,
                    0xbfd0673e1275950d,
                    0xbfe5aadbe18e0f9d,
                    0x3fe612e992bc5acf,
                    0xbfea4d81ddee3e2e,
                    0xbfcc8600435fd8e8,
                    0xbfe0c5c01919ca52,
                ],
                seat: 0x409e919d8588b533,
                spread: 0x3fc57903be0dc000,
            },
        ];

        const PINNED_FOOTPRINTS: [PinnedFootprint; 7] = [
            PinnedFootprint {
                id: "kjac_terminal",
                corners: [
                    (0x3fe85a34e90f15cc, 0xbffeec6708825e25),
                    (0x3fe85a3967ccb6b4, 0xbffeec6fb5df4b24),
                    (0x3fe85a64f95290f8, 0xbffeec65068783ad),
                    (0x3fe85a607a94f010, 0xbffeec5c592a96ae),
                ],
            },
            PinnedFootprint {
                id: "kjac_fbo_hangar",
                corners: [
                    (0x3fe85a04e9d6b9bd, 0xbffeec6dd4181659),
                    (0x3fe85a091dd3b4c6, 0xbffeec75f1195f80),
                    (0x3fe85a1c0bbb70d3, 0xbffeec714cb2fd5f),
                    (0x3fe85a17d7be75ca, 0xbffeec692fb1b438),
                ],
            },
            PinnedFootprint {
                id: "kjac_t_hangars",
                corners: [
                    (0x3fe85b3e4e8e57e0, 0xbffeec254c07b656),
                    (0x3fe85b40bd7ee171, 0xbffeec29fead9602),
                    (0x3fe85b585301fc5a, 0xbffeec2435d67082),
                    (0x3fe85b55e41172c9, 0xbffeec1f833090d6),
                ],
            },
            PinnedFootprint {
                id: "kjac_tower_arff",
                corners: [
                    (0x3fe85a731ecc2cc3, 0xbffeec528eecb34b),
                    (0x3fe85a7637a16cd2, 0xbffeec58896c5b46),
                    (0x3fe85a8340275cc7, 0xbffeec555724242d),
                    (0x3fe85a8027521cb8, 0xbffeec4f5ca47c32),
                ],
            },
            PinnedFootprint {
                id: "kjac_fuel_farm",
                corners: [
                    (0x3fe85b668f12ef86, 0xbffeec1be7ecd280),
                    (0x3fe85b68c561f265, 0xbffeec202d41f0c5),
                    (0x3fe85b7175ba949a, 0xbffeec1e0bad3d9a),
                    (0x3fe85b6f3f6b91bb, 0xbffeec19c6581f55),
                ],
            },
            PinnedFootprint {
                id: "kjac_windsock",
                corners: [
                    (0x3fe85b7729fef98b, 0xbffeec50e494f2a2),
                    (0x3fe85b7a4467c2b3, 0xbffeec5021bafe1a),
                    (0x3fe85b795c38026b, 0xbffeec4e61762d78),
                    (0x3fe85b7641cf3943, 0xbffeec4f24502200),
                ],
            },
            PinnedFootprint {
                id: "kjac_taxiway_signs",
                corners: [
                    (0x3fe85bf5a886a086, 0xbffeec25812639d4),
                    (0x3fe85bf479fed3c9, 0xbffeec24a6a83078),
                    (0x3fe85bf22fdbbdba, 0xbffeec26270531dc),
                    (0x3fe85bf35e638a77, 0xbffeec2701833b38),
                ],
            },
        ];

        let (kjac, surface) = kjac_world_surface();
        let layout_b = layout_for("KJAC").expect("layout_for KJAC").expect("KJAC has layout");
        assert!(layout_for("KBOS").expect("layout_for KBOS").is_none());

        let (_frame_b, placed_b) =
            place_kit(&layout_b, &kjac, surface.as_ref(), Path::new("/assets")).expect("place_kit");
        assert_eq!(placed_b.len(), PINNED_PLACED.len());

        for (got, pin) in placed_b.iter().zip(&PINNED_PLACED) {
            assert_eq!(got.id, pin.id);
            assert_eq!(got.kit_glb, Path::new(pin.kit_glb));
            assert_eq!(got.emission_profile, None);
            if cfg!(target_os = "linux") {
                for k in 0..3 {
                    assert_eq!(
                        got.origin_ecef[k].to_bits(),
                        pin.origin_ecef[k],
                        "{} origin[{k}] bits",
                        pin.id
                    );
                }
                for (k, (&got_v, &pin_bits)) in
                    got.model_to_ecef.to_cols_array().iter().zip(&pin.model_to_ecef).enumerate()
                {
                    assert_eq!(got_v.to_bits(), pin_bits, "{} mat[{k}] bits", pin.id);
                }
                assert_eq!(got.base_height_ellipsoid_m.to_bits(), pin.seat, "{} seat bits", pin.id);
                assert_eq!(got.surface_spread_m.to_bits(), pin.spread, "{} spread bits", pin.id);
            } else {
                for k in 0..3 {
                    assert!(
                        (got.origin_ecef[k] - f64::from_bits(pin.origin_ecef[k])).abs() <= 1e-3,
                        "{} origin[{k}] within 1 mm",
                        pin.id
                    );
                }
                for (k, (&got_v, &pin_bits)) in
                    got.model_to_ecef.to_cols_array().iter().zip(&pin.model_to_ecef).enumerate()
                {
                    assert!(
                        (got_v - f64::from_bits(pin_bits)).abs() <= 1e-6,
                        "{} mat[{k}] within 1e-6",
                        pin.id
                    );
                }
                assert!(
                    (got.base_height_ellipsoid_m - f64::from_bits(pin.seat)).abs() <= 1e-3,
                    "{} seat within 1 mm",
                    pin.id
                );
                assert!(
                    (got.surface_spread_m - f64::from_bits(pin.spread)).abs() <= 1e-3,
                    "{} spread within 1 mm",
                    pin.id
                );
            }
        }

        let fp_b = layout_b.structure_footprints(&kjac, 2.0).expect("fp_b");
        assert_eq!(fp_b.len(), PINNED_FOOTPRINTS.len());
        for (got, pin) in fp_b.iter().zip(&PINNED_FOOTPRINTS) {
            assert_eq!(got.id, pin.id);
            for (k, (&(glat, glon), &(plat_b, plon_b))) in got.corners.iter().zip(&pin.corners).enumerate() {
                if cfg!(target_os = "linux") {
                    assert_eq!(glat.to_bits(), plat_b, "{} corner[{k}] lat bits", pin.id);
                    assert_eq!(glon.to_bits(), plon_b, "{} corner[{k}] lon bits", pin.id);
                } else {
                    assert!(
                        (glat - f64::from_bits(plat_b)).abs() <= 1e-6,
                        "{} corner[{k}] lat within 1e-6",
                        pin.id
                    );
                    assert!(
                        (glon - f64::from_bits(plon_b)).abs() <= 1e-6,
                        "{} corner[{k}] lon within 1e-6",
                        pin.id
                    );
                }
            }
        }
    }

    /// Gate 6.2a: Layout schema 2 validation fails closed on path traversal, bad schema versions,
    /// invalid coordinates, mixed/incomplete anchors, non-positive bounds, duplicate IDs, and
    /// ICAO mismatch, while accepting geodetic, named-runway, and common-kit structures.
    #[test]
    fn gate_6_2_schema2_validation_fails_closed() {
        let base_header = r#"
schema_version = 2
icao = "KBOS"
name = "Boston Logan International"
region = "US-MA"
datum_lat_deg = 42.3643
datum_lon_deg = -71.0052
datum_elevation_m = 6.0
runway_true_heading_deg = 135.0

[runway]
id_primary = "15R"
id_reciprocal = "33L"
length_m = 3073.0
width_m = 45.72
"#;

        // Valid schema 2 with geodetic anchor + named-runway anchor + common/kit & airport/kit paths + emission profiles.
        let valid_toml = format!(
            r#"{base_header}
[[structures]]
id = "kbos_atc_tower"
kit_glb = "common/kit/common_atc_tower.glb"
label = "Boston Logan ATC Tower"
lat_deg = 42.3662
lon_deg = -71.0176
heading_true_deg = 37.5
footprint_x_m = 22.0
footprint_z_m = 22.0
height_y_m = 87.0
emission_profile = "tower"
height_source = "FAA Airport Diagram 285 ft AGL"

[[structures]]
id = "kbos_windsock"
kit_glb = "airports/common/kit/common_windsock.glb"
label = "RWY 04L Windsock"
runway = "04L/22R"
along_m = -400.0
cross_m = 85.0
heading_local_deg = 0.0
footprint_x_m = 6.0
footprint_z_m = 4.2
height_y_m = 6.8
emission_profile = "windsock"

[[structures]]
id = "kbos_hangar"
kit_glb = "kit/kbos_hangar.glb"
label = "Signature GA Hangar"
along_m = 200.0
cross_m = -180.0
heading_local_deg = 90.0
footprint_x_m = 30.0
footprint_z_m = 40.0
height_y_m = 12.0
emission_profile = "hangar"
"#
        );
        let layout = Layout::from_toml(&valid_toml).expect("valid schema 2 parses");
        assert_eq!(layout.structures.len(), 3);
        assert_eq!(layout.structures[0].emission_profile, Some(EmissionProfile::Tower));
        assert_eq!(layout.structures[1].emission_profile, Some(EmissionProfile::Windsock));
        assert_eq!(layout.structures[2].emission_profile, Some(EmissionProfile::Hangar));

        let kbos = find_airport("KBOS").expect("KBOS in catalogue");
        let kjac = find_airport("KJAC").expect("KJAC in catalogue");
        let flat = FlatSampler { height_ellipsoid: 6.0 };

        // Rejects airport_icao != layout.icao.
        assert!(matches!(
            place_kit(&layout, &kjac, &flat, Path::new("/out")),
            Err(KitError::AirportMismatch { .. })
        ));

        let (_frame, placed) = place_kit(&layout, &kbos, &flat, Path::new("/out")).expect("place KBOS s2");
        assert_eq!(placed[0].kit_glb, Path::new("/out/airports/common/kit/common_atc_tower.glb"));
        assert_eq!(placed[1].kit_glb, Path::new("/out/airports/common/kit/common_windsock.glb"));
        assert_eq!(placed[2].kit_glb, Path::new("/out/airports/KBOS/kit/kbos_hangar.glb"));
        assert_eq!(placed[0].emission_profile, Some(EmissionProfile::Tower));
        assert!((placed[0].lat_rad - 42.3662 * DEG).abs() < 1e-12);
        assert!((placed[0].lon_rad - (-71.0176) * DEG).abs() < 1e-12);
        assert!((placed[0].heading_rad - 37.5 * DEG).abs() < 1e-12);

        // Named-runway anchor ("04L/22R") places relative to KBOS 04L/22R, not default 15R/33L.
        let rwy04l = RunwayFrame::from_catalogue(&kbos, "04L", "22R").expect("KBOS 04L/22R");
        let (a04, c04) = rwy04l.project_ecef(placed[1].origin_ecef);
        assert!((a04 - (-400.0)).hypot(c04 - 85.0) < 0.01, "04L/22R roundtrip ({a04}, {c04})");

        // Fail-closed path traversal, cross-airport, absolute, and non-GLB checks.
        for bad_glb in [
            "../common/kit/common_windsock.glb",
            "kit/../common_windsock.glb",
            "common/kit/../../evil.glb",
            "/etc/passwd.glb",
            r"kit\evil.glb",
            "C:/kit/evil.glb",
            "airports/KJAC/kit/kjac_terminal.glb",
            "common/kit/not_a_glb.gltf",
            "random/dir/model.glb",
            "",
        ] {
            let mut bad = layout.clone();
            bad.structures[0].kit_glb = bad_glb.to_owned();
            assert!(bad.validate().is_err(), "expected kit_glb '{bad_glb}' to fail validation");
            assert!(
                resolve_kit_glb_path(Path::new("/out"), "KBOS", bad_glb).is_err(),
                "expected resolve_kit_glb_path '{bad_glb}' to fail"
            );
        }

        // Unknown schema_version.
        for bad_ver in [0, 3, 99] {
            let mut bad = layout.clone();
            bad.schema_version = bad_ver;
            assert!(bad.validate().is_err(), "schema_version {bad_ver} must fail");
        }

        // Invalid coordinates (NaN, Inf, out-of-range lat/lon).
        for (lat, lon, hdg) in [
            (f64::NAN, -71.0, 0.0),
            (42.0, f64::INFINITY, 0.0),
            (42.0, -71.0, f64::NAN),
            (85.5, -71.0, 0.0),
            (-86.0, -71.0, 0.0),
            (42.0, 181.0, 0.0),
            (42.0, -181.0, 0.0),
        ] {
            let mut bad = layout.clone();
            bad.structures[0].lat_deg = Some(lat);
            bad.structures[0].lon_deg = Some(lon);
            bad.structures[0].heading_true_deg = Some(hdg);
            assert!(bad.validate().is_err(), "coords ({lat}, {lon}, {hdg}) must fail");
        }

        // Mixed geodetic + runway-local anchor must fail.
        {
            let mut bad = layout.clone();
            bad.structures[0].along_m = 10.0;
            assert!(bad.validate().is_err(), "mixed geodetic + along_m must fail");
        }

        // Incomplete geodetic anchor must fail.
        {
            let mut bad = layout.clone();
            bad.structures[0].heading_true_deg = None;
            assert!(bad.validate().is_err(), "missing heading_true_deg must fail");
        }

        // Non-positive footprint or height must fail.
        for (fx, fz, hy) in [(0.0, 10.0, 5.0), (10.0, -1.0, 5.0), (10.0, 10.0, 0.0), (f64::NAN, 10.0, 5.0)] {
            let mut bad = layout.clone();
            bad.structures[0].footprint_x_m = fx;
            bad.structures[0].footprint_z_m = fz;
            bad.structures[0].height_y_m = hy;
            assert!(bad.validate().is_err(), "bounds ({fx}, {fz}, {hy}) must fail");
        }

        // Duplicate structure ID must fail.
        {
            let mut bad = layout.clone();
            bad.structures[1].id = bad.structures[0].id.clone();
            assert!(bad.validate().is_err(), "duplicate ID must fail");
        }

        // Schema 2 anchor fields forbidden in schema 1.
        {
            let mut bad = Layout::kjac().unwrap();
            bad.structures[0].lat_deg = Some(43.6);
            assert!(bad.validate().is_err(), "schema 2 fields in schema 1 must fail");
        }
    }

    /// Gate 6.2b: `SEAT_DEPTH_M = 0.1 m` seating on sloped + bowl terrain across all 4 footprint
    /// corners AND a `2 m` interior grid of a rotated geodetic schema-2 structure (no sample floats).
    #[test]
    fn gate_6_2_schema2_geodetic_rotated_seating_across_corners_and_2m_interior_grid() {
        let kbos = find_airport("KBOS").expect("KBOS in catalogue");
        let center_lat = 42.3662 * DEG;
        let center_lon = -71.0176 * DEG;
        let [m_lat, m_lon] = metres_per_radian(center_lat);

        // Sloped plane + localized interior dip (deepest point inside the footprint, not just at a corner).
        #[derive(Debug)]
        struct SlopedBowlSampler {
            lat0: f64,
            lon0: f64,
            m_lat: f64,
            m_lon: f64,
        }
        impl TerrainSampler for SlopedBowlSampler {
            fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
                let dn = (lat - self.lat0) * self.m_lat;
                let de = (lon - self.lon0) * self.m_lon;
                let slope = 0.06 * dn - 0.04 * de;
                let bowl = -1.2 * (-((dn - 2.0).powi(2) + (de + 1.5).powi(2)) / 9.0).exp();
                let h = 15.0 + slope + bowl;
                TerrainSample {
                    height_ellipsoid: h,
                    height_msl: h,
                    normal: [0.0, 0.0, 1.0],
                    friction: 0.8,
                    surface: TerrainSurface::Grass,
                    quality: TerrainQuality::Dem,
                    tile_key: "sloped-bowl".to_owned(),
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

        let mut layout = Layout {
            schema_version: 2,
            icao: "KBOS".to_owned(),
            name: "Boston Logan".to_owned(),
            region: "US-MA".to_owned(),
            datum_lat_deg: 42.3643,
            datum_lon_deg: -71.0052,
            datum_elevation_m: 6.0,
            runway_true_heading_deg: 135.0,
            runway: RunwaySpec {
                id_primary: "15R".to_owned(),
                id_reciprocal: "33L".to_owned(),
                length_m: 3073.0,
                width_m: 45.72,
            },
            structures: vec![StructureSpec::geodetic(
                "rotated_terminal_bay",
                "common/kit/common_terminal_bay.glb",
                "Rotated Terminal Bay",
                42.3662,
                -71.0176,
                37.5,
                32.0,
                20.0,
                14.0,
                Some(EmissionProfile::Terminal),
            )],
        };
        layout.validate().expect("valid layout");

        let sampler = SlopedBowlSampler { lat0: center_lat, lon0: center_lon, m_lat, m_lon };
        let (_frame, placed) = place_kit(&layout, &kbos, &sampler, Path::new("")).expect("place rotated");
        assert_eq!(placed.len(), 1);
        let p = &placed[0];
        let actual_alt = from_ecef(p.origin_ecef.to_array()).altitude;
        assert!((actual_alt - p.base_height_ellipsoid_m).abs() < 1e-6);

        // Verify all 4 footprint corners.
        let mut lowest_check = f64::INFINITY;
        for (clat, clon) in p.footprint_corners_geodetic() {
            let h = sampler.sample(clat, clon).height_ellipsoid;
            lowest_check = lowest_check.min(h);
            assert!(
                p.base_height_ellipsoid_m + SEAT_DEPTH_M <= h + 1e-6,
                "corner floated: base+seat {:.4} > terrain {:.4}",
                p.base_height_ellipsoid_m + SEAT_DEPTH_M,
                h
            );
        }

        // Verify 2 m interior grid across the entire rotated footprint.
        let mut mx = -0.5 * p.footprint_x_m;
        while mx <= 0.5 * p.footprint_x_m + 1e-9 {
            let mut mz = -0.5 * p.footprint_z_m;
            while mz <= 0.5 * p.footprint_z_m + 1e-9 {
                let (lat, lon) = p.footprint_point_geodetic(mx, mz);
                let h = sampler.sample(lat, lon).height_ellipsoid;
                lowest_check = lowest_check.min(h);
                assert!(
                    p.base_height_ellipsoid_m + SEAT_DEPTH_M <= h + 1e-6,
                    "interior ({mx:.1}, {mz:.1}) floated: base+seat {:.4} > terrain {:.4}",
                    p.base_height_ellipsoid_m + SEAT_DEPTH_M,
                    h
                );
                mz += 2.0;
            }
            mx += 2.0;
        }
        // Seat sits within 1 cm of SEAT_DEPTH_M below the true minimum (0.5 m sampling captures the bowl).
        assert!(
            p.base_height_ellipsoid_m <= lowest_check - SEAT_DEPTH_M + 1e-6,
            "seat {:.4} should be <= {:.4}",
            p.base_height_ellipsoid_m,
            lowest_check - SEAT_DEPTH_M
        );
        assert!(p.surface_spread_m > 1.0, "expected spread > 1 m, got {:.3}", p.surface_spread_m);
        layout.structures.clear();
    }

    /// Helper that independently verifies every Gate 6.3 clearance invariant on a procedural layout
    /// using literal frozen clearance numbers (so weakening a constant in `kit_procedural.rs` fails).
    fn assert_procedural_clearances(
        airport: &Airport,
        layout: &Layout,
        pavement: Option<PavementObstacles<'_>>,
        buildings: &[BuildingFootprint],
    ) {
        let [m_lat, m_lon] = metres_per_radian(airport.lat);
        let project =
            |lat: f64, lon: f64| -> [f64; 2] { [(lon - airport.lon) * m_lon, (lat - airport.lat) * m_lat] };

        struct RwyBox {
            center_a: [f64; 2],
            center_b: [f64; 2],
            strip_quad: [[f64; 2]; 4],
        }

        let rwy_data: Vec<RwyBox> = strips(&airport.runways)
            .into_iter()
            .filter_map(|s| {
                let rf = RunwayFrame::from_ends(&s.near, &s.far).ok()?;
                let center_a = project(rf.start_lat_rad, rf.start_lon_rad);
                let center_b = project(rf.end_lat_rad, rf.end_lon_rad);
                let hl = 0.5 * rf.length_m;
                let hw = 0.5 * rf.width_m + 3.0;
                let strip_quad = [
                    rf.geodetic_at(-hl, -hw),
                    rf.geodetic_at(hl, -hw),
                    rf.geodetic_at(hl, hw),
                    rf.geodetic_at(-hl, hw),
                ]
                .map(|(la, lo)| project(la, lo));
                Some(RwyBox { center_a, center_b, strip_quad })
            })
            .collect();

        let footprints = layout.structure_footprints(airport, 0.0).expect("valid footprints");
        let quads: Vec<[[f64; 2]; 4]> =
            footprints.iter().map(|fp| fp.corners.map(|(la, lo)| project(la, lo))).collect();
        for i in 0..quads.len() {
            for j in (i + 1)..quads.len() {
                let pair_d = quad_to_quad_distance(&quads[i], &quads[j]);
                assert!(
                    pair_d >= 20.0 - 1e-6,
                    "{}: fixture pair separation {pair_d:.2} m < 20.0 m",
                    airport.icao
                );
            }
        }

        for (spec, quad) in layout.structures.iter().zip(&quads) {
            let is_beacon = spec.id == "procedural_beacon_tower";
            let min_rwy_strip = rwy_data
                .iter()
                .map(|r| quad_to_quad_distance(quad, &r.strip_quad))
                .fold(f64::INFINITY, f64::min);
            let min_rwy_cl = rwy_data
                .iter()
                .map(|r| segment_to_quad_distance(r.center_a, r.center_b, quad))
                .fold(f64::INFINITY, f64::min);

            if is_beacon {
                assert!(
                    min_rwy_cl >= 150.0 - 1e-6,
                    "{} {}: beacon centerline clearance {min_rwy_cl:.2} m < 150.0 m",
                    airport.icao,
                    spec.id
                );
                assert!(
                    min_rwy_strip >= 20.0 - 1e-6,
                    "{} {}: beacon strip clearance {min_rwy_strip:.2} m < 20.0 m",
                    airport.icao,
                    spec.id
                );
            } else {
                assert!(
                    min_rwy_strip >= 20.0 - 1e-6,
                    "{} {}: windsock strip clearance {min_rwy_strip:.2} m < 20.0 m",
                    airport.icao,
                    spec.id
                );
            }

            if let Some(pav) = pavement {
                let req = if is_beacon { 25.0 } else { 20.0 };
                for twy in pav.taxiways {
                    let pts: Vec<[f64; 2]> = twy.points.iter().map(|p| project(p[0], p[1])).collect();
                    let min_d = pts
                        .windows(2)
                        .map(|e| (segment_to_quad_distance(e[0], e[1], quad) - 0.5 * twy.width_m).max(0.0))
                        .fold(f64::INFINITY, f64::min);
                    assert!(
                        min_d >= req - 1e-6,
                        "{} {}: taxiway clearance {min_d:.2} m < {req} m",
                        airport.icao,
                        spec.id
                    );
                }
                for apron in pav.aprons {
                    let rings: Vec<Vec<[f64; 2]>> =
                        apron.rings.iter().map(|r| r.iter().map(|p| project(p[0], p[1])).collect()).collect();
                    let d = quad_to_multipolygon_clearance(quad, &rings);
                    assert!(
                        d >= req - 1e-6,
                        "{} {}: apron clearance {d:.2} m < {req} m",
                        airport.icao,
                        spec.id
                    );
                }
            }

            let req_bld = 10.0;
            for bld in buildings {
                let mut ring: Vec<[f64; 2]> = bld.ring.iter().map(|&(la, lo)| project(la, lo)).collect();
                if ring.first() != ring.last() {
                    ring.push(ring[0]);
                }
                let d = quad_to_polygon_clearance(quad, &ring);
                assert!(
                    d >= req_bld - 1e-6,
                    "{} {}: building clearance {d:.2} m < {req_bld} m",
                    airport.icao,
                    spec.id
                );
            }
        }
    }

    /// Gate W1 of m8-fixtures-and-water.md: water made for one runway, 2,000 m by 45. Without any, its
    /// windsock stands 700 m before its middle, 67.5 m to a side, and its tower at its middle, 165 m to one.
    #[test]
    fn guessed_fixtures_keep_out_of_the_water() {
        let pair = make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 2000.0, 45.0, "09", "27");
        let airport = synthetic_airport("TWET", pair.to_vec());
        let frame = RunwayFrame::from_catalogue(&airport, "09", "27").unwrap();
        // Boxes by metres along and across the runway: the outline, then the land in it.
        let piece = |boxes: &[[f64; 4]]| WaterOutline {
            rings: boxes.iter().map(|b| box_ring(&frame, b[0], b[1], b[2], b[3])).collect(),
        };
        // Where each fixture stands, along and across, in tenths of a metre.
        let kit = |water: &[WaterOutline]| -> Vec<(String, [i64; 2])> {
            let water: Vec<_> = water.iter().collect();
            let layout = procedural_kit(&airport, None, Near { water: &water, ..Near::default() }, true);
            let place = |s: &StructureSpec| {
                let at = frame.project_geodetic(s.lat_deg.unwrap() * DEG, s.lon_deg.unwrap() * DEG);
                (s.id.clone(), [at.0, at.1].map(|m| (10.0 * m).round() as i64))
            };
            layout.structures.iter().map(place).collect()
        };
        let both = |sock: [i64; 2], tower: [i64; 2]| {
            vec![("procedural_windsock".to_owned(), sock), ("procedural_beacon_tower".to_owned(), tower)]
        };
        const FAR: f64 = 4_000.0;
        // The windsock's footprint is 6 m along the runway and 4.2 across, and the tower's 6 by 6.
        let open = kit(&[]);
        let [sock, tower] = [open[0].1, open[1].1];
        assert_eq!([sock[1].abs(), tower[1].abs()], [675, 1_650]);
        assert_eq!(open, both([-7_000, sock[1]], [0, tower[1]]));
        let side = |sign: f64, from: f64, to: f64| {
            let (a, b) = (sign * from, sign * to);
            [-FAR, FAR, a.min(b), a.max(b)]
        };
        let [sock_side, tower_side] = [sock[1], tower[1]].map(|across| f64::from(across.signum() as i32));

        // The sea on the side each would have taken: they take the other.
        for sign in [sock_side, tower_side] {
            let sea = [piece(&[side(sign, 40.0, FAR)])];
            let to = |at: [i64; 2]| [at[0], -(sign as i64) * at[1].abs()];
            assert_eq!(kit(&sea), both(to(sock), to(tower)));
        }
        // On both, out to 300 m: farther out, and the windsock's farthest place is 217.5 m, so none.
        let straits = [piece(&[side(1.0, 40.0, 300.0)]), piece(&[side(-1.0, 40.0, 300.0)])];
        let found = kit(&straits);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].0.as_str(), found[0].1[1].abs()), ("procedural_beacon_tower", 3_500));
        // Everywhere: none.
        let sea = [-FAR, FAR, -FAR, FAR];
        assert_eq!(kit(&[piece(&[sea])]), []);
        // An island in it, as a hole: as without water. And a lake on the island where the tower was.
        let island = piece(&[sea, [-1_500.0, 1_500.0, -400.0, 400.0]]);
        assert_eq!(kit(std::slice::from_ref(&island)), open);
        let across = 0.1 * tower[1] as f64;
        let lake = piece(&[[-20.0, 20.0, across - 20.0, across + 20.0]]);
        assert_eq!(kit(&[island, lake]), both(sock, [0, -tower[1]]));

        // A shore as near as may be, and 0.1 m nearer: beyond each, and past its end.
        for (at, half, i) in [(sock, [3.0, 2.1], 0), (tower, [3.0, 3.0], 1)] {
            let [along, exact] = [0.1 * at[0] as f64, 0.1 * at[1].abs() as f64];
            let out = f64::from(at[1].signum() as i32);
            for (gap, stays) in [(10.1, true), (9.9, false)] {
                let beyond = piece(&[side(out, exact + half[1] + gap, FAR)]);
                assert_eq!(kit(&[beyond])[i].1 == at, stays, "{i} beyond, {gap}");
                let end = along + half[0] + gap;
                let past = piece(&[[end, end + 30.0, out * exact - 1.0, out * exact + 1.0]]);
                assert_eq!(kit(&[past])[i].1 == at, stays, "{i} past its end, {gap}");
            }
        }
        // An outline that's no ring is no water.
        assert_eq!(
            kit(&[WaterOutline { rings: vec![] }, WaterOutline { rings: vec![vec![(0.7, -1.8)]] }]),
            open
        );
    }

    /// Gate 6.3: Procedural placement safety across featured exclusion, settled gating, determinism,
    /// synthetic single-runway, crossing-runway, duplicate-designator parallel strips, displaced
    /// thresholds, hyphenated idents, invalid strips, tight both-sides clearance thresholds,
    /// clearer-side scoring, fixture pair separation, crowded-apron, and all 6 table airports.
    #[test]
    fn gate_6_3_procedural_kit_safety_and_clearances() {
        // 1. All 6 featured table airports have only their mapped windsocks, even when settled.
        for icao in FEATURED_AIRPORT_ICAOS {
            assert!(is_featured_airport(icao));
            let airport = find_airport(icao).expect("featured airport in catalogue");
            let layout = procedural_kit(&airport, None, Near::default(), true);
            assert!(
                layout.structures.iter().all(|s| s.id.starts_with(MAPPED_WINDSOCK)),
                "nothing is guessed at featured airport {icao} until its Step 6c"
            );
        }

        // 2. Single-runway synthetic airport: unsettled returns empty; settled places windsock near
        //    primary TDZ (~300 m from threshold) and beacon >= 150 m from centerline, deterministically.
        let single = synthetic_airport(
            "TSGL",
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 2000.0, 45.0, "09", "27").to_vec(),
        );
        assert!(
            procedural_kit(&single, None, Near::default(), false).structures.is_empty(),
            "unsettled must be empty"
        );

        let single_a = procedural_kit(&single, None, Near::default(), true);
        let single_b = procedural_kit(&single, None, Near::default(), true);
        assert_eq!(single_a.structures.len(), 2);
        assert_eq!(single_a.structures[0].lat_deg, single_b.structures[0].lat_deg);
        assert_eq!(single_a.structures[0].lon_deg, single_b.structures[0].lon_deg);
        assert_eq!(single_a.structures[1].lat_deg, single_b.structures[1].lat_deg);
        assert_eq!(single_a.structures[1].lon_deg, single_b.structures[1].lon_deg);
        assert_procedural_clearances(&single, &single_a, None, &[]);

        // Windsock sits near primary TDZ (~300 m from threshold -> along ~ -700 m on 2000 m runway).
        let rf_single = RunwayFrame::from_catalogue(&single, "09", "27").unwrap();
        let ws = &single_a.structures[0];
        let bc = &single_a.structures[1];
        let (ws_along, ws_cross) =
            rf_single.project_geodetic(ws.lat_deg.unwrap() * DEG, ws.lon_deg.unwrap() * DEG);
        let (bc_along, bc_cross) =
            rf_single.project_geodetic(bc.lat_deg.unwrap() * DEG, bc.lon_deg.unwrap() * DEG);
        assert!((ws_along - (-700.0)).abs() < 5.0, "expected windsock near TDZ (-700 m), got {ws_along:.1}");
        assert!((ws_cross.abs() - 67.5).abs() < 2.0, "expected lateral ~67.5 m, got {ws_cross:.1}");
        assert!(bc_along.abs() < 1e-3, "expected beacon near midpoint, got {bc_along:.1}");
        assert!((bc_cross.abs() - 165.0).abs() < 1.0, "expected beacon lateral ~165 m, got {bc_cross:.1}");

        // 2b. A hyphenated ident, as OurAirports has them, validates cleanly (nobody has this one).
        let hyphen = synthetic_airport(
            "ZZ-0001",
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 2000.0, 45.0, "09", "27").to_vec(),
        );
        let hyphen_layout = procedural_kit(&hyphen, None, Near::default(), true);
        assert_eq!(hyphen_layout.structures.len(), 2);
        hyphen_layout.validate().expect("ZZ-0001 must pass Layout::validate");
        for bad_icao in ["", "-US01", "US01-", "US/01", "ABCDEFGHIJK"] {
            let mut bad = hyphen_layout.clone();
            bad.icao = bad_icao.to_owned();
            assert!(bad.validate().is_err(), "icao '{bad_icao}' must fail validate");
        }

        // 2c. Duplicate-designator parallel strips ("18"/"36" spaced 107.5 m apart): both strips must
        //     be cleared independently using RunwayFrame::from_ends.
        let [m_lat, m_lon] = metres_per_radian(40.0 * DEG);
        let dup_offset_lon = 107.5 / m_lon;
        let mut dup_rwys =
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 180.0, 2000.0, 45.0, "18", "36").to_vec();
        dup_rwys.extend(make_runway_pair(
            40.0 * DEG,
            -105.0 * DEG + dup_offset_lon,
            180.0,
            2000.0,
            45.0,
            "18",
            "36",
        ));
        let dup = synthetic_airport("TDUP", dup_rwys);
        let dup_layout = procedural_kit(&dup, None, Near::default(), true);
        assert_eq!(dup_layout.structures.len(), 2);
        assert_procedural_clearances(&dup, &dup_layout, None, &[]);

        // 2d. Degenerate second strip returns empty layout instead of silently skipping it.
        let mut deg_rwys =
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 2000.0, 45.0, "09", "27").to_vec();
        let mut bad_pair =
            make_runway_pair(40.0 * DEG + 150.0 / m_lat, -105.0 * DEG, 90.0, 0.0, 45.0, "09L", "27R");
        bad_pair[0].end_lat = bad_pair[0].lat;
        bad_pair[0].end_lon = bad_pair[0].lon;
        bad_pair[1].lat = bad_pair[0].lat;
        bad_pair[1].lon = bad_pair[0].lon;
        deg_rwys.extend(bad_pair);
        let degenerate = synthetic_airport("TDEG", deg_rwys);
        assert!(
            procedural_kit(&degenerate, None, Near::default(), true).structures.is_empty(),
            "degenerate strip must yield empty layout rather than silently skipping clearance"
        );

        // 2e. Displaced threshold: 3000 m runway with 600 m displaced -> windsock ~300 m past
        //     displaced threshold (along ~ -600 m, not -1200 m).
        let mut disp_rwys =
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 3000.0, 45.0, "09", "27").to_vec();
        disp_rwys[0].displaced = Some(600.0);
        let displaced = synthetic_airport("TDSP", disp_rwys);
        let disp_layout = procedural_kit(&displaced, None, Near::default(), true);
        assert_eq!(disp_layout.structures.len(), 2);
        let rf_disp = RunwayFrame::from_catalogue(&displaced, "09", "27").unwrap();
        let (disp_ws_along, _) = rf_disp.project_geodetic(
            disp_layout.structures[0].lat_deg.unwrap() * DEG,
            disp_layout.structures[0].lon_deg.unwrap() * DEG,
        );
        assert!(
            (disp_ws_along - (-600.0)).abs() < 5.0,
            "expected displaced windsock near -600 m, got {disp_ws_along:.1}"
        );
        assert_procedural_clearances(&displaced, &disp_layout, None, &[]);

        // 3. Crossing-runway synthetic airport (09/27 crossed by 18/36).
        let mut crossing_rwys =
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 2400.0, 45.0, "09", "27").to_vec();
        crossing_rwys.extend(make_runway_pair(40.0 * DEG, -105.0 * DEG, 180.0, 1800.0, 45.0, "18", "36"));
        let crossing = synthetic_airport("TXRW", crossing_rwys);
        let cross_layout = procedural_kit(&crossing, None, Near::default(), true);
        assert_eq!(cross_layout.structures.len(), 2);
        assert_procedural_clearances(&crossing, &cross_layout, None, &[]);

        // Helper checking whether a structure stayed at (along, ±cross) or shifted.
        let at_preferred = |s: &StructureSpec, along: f64, abs_cross: f64| -> bool {
            let (a, c) = rf_single.project_geodetic(s.lat_deg.unwrap() * DEG, s.lon_deg.unwrap() * DEG);
            (a - along).abs() < 1.0 && (c.abs() - abs_cross).abs() < 1.0
        };

        // 4a. Windsock building clearance (10.0 m): block BOTH sides at 9.5 m (shifts) vs 10.5 m (holds).
        //     Preferred windsock spans along [-703.0, -697.0], |cross| [65.4, 69.6].
        let ws_bld_tight = vec![
            BuildingFootprint { ring: box_ring(&rf_single, -705.0, -695.0, 79.1, 89.1) },
            BuildingFootprint { ring: box_ring(&rf_single, -705.0, -695.0, -89.1, -79.1) },
        ];
        let ws_bld_tight_out = procedural_kit(&single, None, Near::buildings(&ws_bld_tight), true);
        assert!(!at_preferred(&ws_bld_tight_out.structures[0], -700.0, 67.5), "ws must shift at 9.5 m bld");
        assert_procedural_clearances(&single, &ws_bld_tight_out, None, &ws_bld_tight);

        let ws_bld_clear = vec![
            BuildingFootprint { ring: box_ring(&rf_single, -705.0, -695.0, 80.1, 90.1) },
            BuildingFootprint { ring: box_ring(&rf_single, -705.0, -695.0, -90.1, -80.1) },
        ];
        let ws_bld_clear_out = procedural_kit(&single, None, Near::buildings(&ws_bld_clear), true);
        assert!(at_preferred(&ws_bld_clear_out.structures[0], -700.0, 67.5), "ws must hold at 10.5 m bld");

        // 4b. Beacon building clearance (10.0 m): block BOTH sides at 9.5 m (shifts) vs 10.5 m (holds).
        //     Preferred beacon spans along [-3.0, 3.0], |cross| [162.0, 168.0].
        let bc_bld_tight = vec![
            BuildingFootprint { ring: box_ring(&rf_single, -5.0, 5.0, 177.5, 187.5) },
            BuildingFootprint { ring: box_ring(&rf_single, -5.0, 5.0, -187.5, -177.5) },
        ];
        let bc_bld_tight_out = procedural_kit(&single, None, Near::buildings(&bc_bld_tight), true);
        assert!(!at_preferred(&bc_bld_tight_out.structures[1], 0.0, 165.0), "bc must shift at 9.5 m bld");
        assert_procedural_clearances(&single, &bc_bld_tight_out, None, &bc_bld_tight);

        let bc_bld_clear = vec![
            BuildingFootprint { ring: box_ring(&rf_single, -5.0, 5.0, 178.5, 188.5) },
            BuildingFootprint { ring: box_ring(&rf_single, -5.0, 5.0, -188.5, -178.5) },
        ];
        let bc_bld_clear_out = procedural_kit(&single, None, Near::buildings(&bc_bld_clear), true);
        assert!(at_preferred(&bc_bld_clear_out.structures[1], 0.0, 165.0), "bc must hold at 10.5 m bld");

        // 4c. Windsock runway strip + shoulder (20.0 m + 3.0 m): parallel runways on BOTH sides.
        let make_parallel_rwy = |cross_center: f64, id_p: &str, id_r: &str| {
            let (la, lo) = rf_single.geodetic_at(0.0, cross_center);
            make_runway_pair(la, lo, 90.0, 2000.0, 40.0, id_p, id_r)
        };
        let mut ws_rwy_tight_rwys =
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 2000.0, 45.0, "09", "27").to_vec();
        ws_rwy_tight_rwys.extend(make_parallel_rwy(112.1, "09R", "27L")); // strip edge 89.1 -> 19.5 m
        ws_rwy_tight_rwys.extend(make_parallel_rwy(-112.1, "09L", "27R"));
        let ws_rwy_tight = synthetic_airport("TWRT", ws_rwy_tight_rwys);
        let ws_rwy_tight_out = procedural_kit(&ws_rwy_tight, None, Near::default(), true);
        assert!(
            !at_preferred(&ws_rwy_tight_out.structures[0], -700.0, 67.5),
            "ws must shift at 19.5 m strip clearance (incl. 3.0 m shoulder)"
        );
        assert_procedural_clearances(&ws_rwy_tight, &ws_rwy_tight_out, None, &[]);

        let mut ws_rwy_clear_rwys =
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 2000.0, 45.0, "09", "27").to_vec();
        ws_rwy_clear_rwys.extend(make_parallel_rwy(113.1, "09R", "27L")); // strip edge 90.1 -> 20.5 m
        ws_rwy_clear_rwys.extend(make_parallel_rwy(-113.1, "09L", "27R"));
        let ws_rwy_clear = synthetic_airport("TWRC", ws_rwy_clear_rwys);
        let ws_rwy_clear_out = procedural_kit(&ws_rwy_clear, None, Near::default(), true);
        assert!(
            at_preferred(&ws_rwy_clear_out.structures[0], -700.0, 67.5),
            "ws must hold at 20.5 m strip clearance"
        );

        // 4d. Beacon runway centerline clearance (150.0 m): parallel centerlines on BOTH sides.
        let mut bc_cl_tight_rwys =
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 2000.0, 45.0, "09", "27").to_vec();
        bc_cl_tight_rwys.extend(make_parallel_rwy(12.5, "09R", "27L")); // cl 149.5 m from 162.0
        bc_cl_tight_rwys.extend(make_parallel_rwy(-12.5, "09L", "27R"));
        let bc_cl_tight = synthetic_airport("TBCT", bc_cl_tight_rwys);
        let bc_cl_tight_out = procedural_kit(&bc_cl_tight, None, Near::default(), true);
        assert!(
            !at_preferred(&bc_cl_tight_out.structures[1], 0.0, 165.0),
            "beacon must shift at 149.5 m centerline clearance"
        );
        assert_procedural_clearances(&bc_cl_tight, &bc_cl_tight_out, None, &[]);

        let mut bc_cl_clear_rwys =
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 2000.0, 45.0, "09", "27").to_vec();
        bc_cl_clear_rwys.extend(make_parallel_rwy(11.5, "09R", "27L")); // cl 150.5 m from 162.0
        bc_cl_clear_rwys.extend(make_parallel_rwy(-11.5, "09L", "27R"));
        let bc_cl_clear = synthetic_airport("TBCC", bc_cl_clear_rwys);
        let bc_cl_clear_out = procedural_kit(&bc_cl_clear, None, Near::default(), true);
        assert!(
            at_preferred(&bc_cl_clear_out.structures[1], 0.0, 165.0),
            "beacon must hold at 150.5 m centerline clearance"
        );

        // 4e. Wide taxiways (24.0 m -> half-width 12.0 m) on BOTH sides test both half-width and
        //     pavement clearances (20.0 m windsock, 25.0 m beacon).
        let make_twy_pair = |cross_center: f64, width_m: f64| -> Vec<vfs_world::pavement::Taxiway> {
            [cross_center, -cross_center]
                .into_iter()
                .map(|c| {
                    let (la0, lo0) = rf_single.geodetic_at(-950.0, c);
                    let (la1, lo1) = rf_single.geodetic_at(950.0, c);
                    vfs_world::pavement::Taxiway {
                        name: Some("P".to_owned()),
                        points: vec![[la0, lo0], [la1, lo1]],
                        width_m,
                    }
                })
                .collect()
        };
        let ws_twy_tight = make_twy_pair(101.1, 24.0); // edge 89.1 -> 19.5 m from 69.6
        let ws_twy_tight_pav = PavementObstacles { taxiways: &ws_twy_tight, aprons: &[] };
        let ws_twy_tight_out =
            procedural_kit_with_obstacles(&single, Some(ws_twy_tight_pav), Near::default(), true);
        assert!(
            !at_preferred(&ws_twy_tight_out.structures[0], -700.0, 67.5),
            "ws must shift at 19.5 m taxiway edge clearance"
        );
        assert_procedural_clearances(&single, &ws_twy_tight_out, Some(ws_twy_tight_pav), &[]);

        let ws_twy_clear = make_twy_pair(102.1, 24.0); // edge 90.1 -> 20.5 m from 69.6
        let ws_twy_clear_pav = PavementObstacles { taxiways: &ws_twy_clear, aprons: &[] };
        let ws_twy_clear_out =
            procedural_kit_with_obstacles(&single, Some(ws_twy_clear_pav), Near::default(), true);
        assert!(
            at_preferred(&ws_twy_clear_out.structures[0], -700.0, 67.5),
            "ws must hold at 20.5 m taxiway edge clearance"
        );

        let bc_twy_tight = make_twy_pair(204.5, 24.0); // edge 192.5 -> 24.5 m from 168.0
        let bc_twy_tight_pav = PavementObstacles { taxiways: &bc_twy_tight, aprons: &[] };
        let bc_twy_tight_out =
            procedural_kit_with_obstacles(&single, Some(bc_twy_tight_pav), Near::default(), true);
        assert!(
            !at_preferred(&bc_twy_tight_out.structures[1], 0.0, 165.0),
            "beacon must shift at 24.5 m taxiway edge clearance"
        );
        assert_procedural_clearances(&single, &bc_twy_tight_out, Some(bc_twy_tight_pav), &[]);

        let bc_twy_clear = make_twy_pair(205.5, 24.0); // edge 193.5 -> 25.5 m from 168.0
        let bc_twy_clear_pav = PavementObstacles { taxiways: &bc_twy_clear, aprons: &[] };
        let bc_twy_clear_out =
            procedural_kit_with_obstacles(&single, Some(bc_twy_clear_pav), Near::default(), true);
        assert!(
            at_preferred(&bc_twy_clear_out.structures[1], 0.0, 165.0),
            "beacon must hold at 25.5 m taxiway edge clearance"
        );

        // 4f. Clearer-side choice: both sides clear >= 10.0 m, one side has 15.0 m clearance, other
        //     side is open -> must choose the open side.
        let ws_plus_tight =
            vec![BuildingFootprint { ring: box_ring(&rf_single, -705.0, -695.0, 84.6, 94.6) }];
        let ws_plus_out = procedural_kit(&single, None, Near::buildings(&ws_plus_tight), true);
        let (_, c_neg) = rf_single.project_geodetic(
            ws_plus_out.structures[0].lat_deg.unwrap() * DEG,
            ws_plus_out.structures[0].lon_deg.unwrap() * DEG,
        );
        assert!(c_neg < 0.0, "must choose open - side over constrained + side, got {c_neg:.1}");
        let ws_minus_tight =
            vec![BuildingFootprint { ring: box_ring(&rf_single, -705.0, -695.0, -94.6, -84.6) }];
        let ws_minus_out = procedural_kit(&single, None, Near::buildings(&ws_minus_tight), true);
        let (_, c_pos) = rf_single.project_geodetic(
            ws_minus_out.structures[0].lat_deg.unwrap() * DEG,
            ws_minus_out.structures[0].lon_deg.unwrap() * DEG,
        );
        assert!(c_pos > 0.0, "must choose open + side over constrained - side, got {c_pos:.1}");

        let bc_plus_tight = vec![BuildingFootprint { ring: box_ring(&rf_single, -5.0, 5.0, 183.0, 193.0) }];
        let bc_plus_out = procedural_kit(&single, None, Near::buildings(&bc_plus_tight), true);
        let (_, bc_c_neg) = rf_single.project_geodetic(
            bc_plus_out.structures[1].lat_deg.unwrap() * DEG,
            bc_plus_out.structures[1].lon_deg.unwrap() * DEG,
        );
        assert!(bc_c_neg < 0.0, "beacon must choose open - side over constrained + side, got {bc_c_neg:.1}");
        let bc_minus_tight =
            vec![BuildingFootprint { ring: box_ring(&rf_single, -5.0, 5.0, -193.0, -183.0) }];
        let bc_minus_out = procedural_kit(&single, None, Near::buildings(&bc_minus_tight), true);
        let (_, bc_c_pos) = rf_single.project_geodetic(
            bc_minus_out.structures[1].lat_deg.unwrap() * DEG,
            bc_minus_out.structures[1].lon_deg.unwrap() * DEG,
        );
        assert!(bc_c_pos > 0.0, "beacon must choose open + side over constrained - side, got {bc_c_pos:.1}");

        // 4g. Fixture-to-fixture 20.0 m separation: on a 900 m runway, windsock lands at (-150, +142.5)
        //     (17.4 m from beacon candidate (-150, +165.0)); blocking beacon's along = 0 and -150/-side
        //     must push beacon from (-150, +165.0) to (-150, +200.0).
        let short = synthetic_airport(
            "TSHT",
            make_runway_pair(40.0 * DEG, -105.0 * DEG, 90.0, 900.0, 45.0, "09", "27").to_vec(),
        );
        let rf_short = RunwayFrame::from_catalogue(&short, "09", "27").unwrap();
        let pair_blds = vec![
            // Push windsock outward to cross = +142.5 (142.5 - 2.1 = 140.4 >= 110 + 10 = 120) and block - side.
            BuildingFootprint { ring: box_ring(&rf_short, -170.0, -130.0, 50.0, 130.0) },
            BuildingFootprint { ring: box_ring(&rf_short, -170.0, -130.0, -160.0, -50.0) },
            // Block beacon's preferred along = 0.0 on both sides.
            BuildingFootprint { ring: box_ring(&rf_short, -5.0, 5.0, 155.0, 210.0) },
            BuildingFootprint { ring: box_ring(&rf_short, -5.0, 5.0, -210.0, -155.0) },
            // Block beacon's (-150, -165) and (-150, -200) so it tries (-150, +165) first.
            BuildingFootprint { ring: box_ring(&rf_short, -160.0, -140.0, -220.0, -155.0) },
        ];
        let pair_out = procedural_kit(&short, None, Near::buildings(&pair_blds), true);
        assert_eq!(pair_out.structures.len(), 2);
        let (pws_a, pws_c) = rf_short.project_geodetic(
            pair_out.structures[0].lat_deg.unwrap() * DEG,
            pair_out.structures[0].lon_deg.unwrap() * DEG,
        );
        let (pbc_a, pbc_c) = rf_short.project_geodetic(
            pair_out.structures[1].lat_deg.unwrap() * DEG,
            pair_out.structures[1].lon_deg.unwrap() * DEG,
        );
        assert!(
            (pws_a - (-150.0)).abs() < 1.0 && (pws_c - 142.5).abs() < 1.0,
            "ws at ({pws_a:.1}, {pws_c:.1})"
        );
        assert!(
            !((pbc_a - (-150.0)).abs() < 1.0 && (pbc_c - 165.0).abs() < 1.0),
            "beacon must not sit 17.4 m from windsock at (-150, 165), got ({pbc_a:.1}, {pbc_c:.1})"
        );
        assert_procedural_clearances(&short, &pair_out, None, &pair_blds);

        // 5. Crowded synthetic fixture: massive apron covering all candidate zones -> empty placement cleanly.
        let giant_apron = vfs_world::pavement::Apron {
            name: Some("Crowded apron".to_owned()),
            rings: vec![
                box_ring(&rf_single, -1500.0, 1500.0, -700.0, 700.0)
                    .into_iter()
                    .map(|(la, lo)| [la, lo])
                    .collect(),
            ],
        };
        let crowded_pav = PavementObstacles { taxiways: &[], aprons: &[giant_apron] };
        let crowded = procedural_kit_with_obstacles(&single, Some(crowded_pav), Near::default(), true);
        assert!(crowded.structures.is_empty(), "crowded airport must skip cleanly without panicking");

        // 6. Real multi-runway geometry checks across all 6 table airports (cloned under non-featured ICAOs).
        let flat = FlatSampler { height_ellipsoid: 50.0 };
        let kjac = find_airport("KJAC").unwrap();
        let kjac_pav = vfs_world::pavement::PavementLayout::for_airport(&kjac).unwrap();
        for (idx, icao) in FEATURED_AIRPORT_ICAOS.iter().enumerate() {
            let mut cloned = find_airport(icao).expect("table airport");
            cloned.icao = format!("T{idx:03}");
            let pav_ref = if *icao == "KJAC" { kjac_pav.as_ref() } else { None };
            let layout = procedural_kit(&cloned, pav_ref, Near::default(), true);
            assert!(
                !layout.structures.is_empty(),
                "expected at least one procedural fixture on {icao} geometry"
            );
            assert_procedural_clearances(&cloned, &layout, pav_ref.map(PavementObstacles::from), &[]);
            let (_frame, placed) = place_kit(&layout, &cloned, &flat, Path::new("/out")).expect("place_kit");
            for p in &placed {
                assert!(
                    p.kit_glb.starts_with(Path::new("/out/airports/common/kit")),
                    "expected common kit path, got {}",
                    p.kit_glb.display()
                );
                assert!((p.model_to_ecef.determinant() - 1.0).abs() < 1e-12);
            }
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
