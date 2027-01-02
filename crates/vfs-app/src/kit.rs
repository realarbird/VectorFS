//! Runtime loading, terrain-seated placement, and dusk/night lighting of modular airport kit `.glb`
//! structures (curated Tier 1 `layout.toml` schema 1/2 and Tier 2 `procedural_kit` fixtures).
//!
//! Each standalone structure under `$VFS_ASSETS_OUT/airports/<ICAO>/kit/` or
//! `$VFS_ASSETS_OUT/airports/common/kit/` is uploaded as a static [`AircraftModelPass`] that casts
//! into the terrain sun-shadow cascades. Structures stay hidden until `vfs_airport::place_kit`
//! succeeds with non-`Stale` terrain samples across every footprint, and are re-placed whenever a
//! newer terrain snapshot arrives (including `Parent` -> `Dem`/`Patched` and finer DEM zoom
//! refinement).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use vfs_airport::{
    EmissionProfile, KitError, Layout, MAPPED_WINDSOCK, Near, PlacedStructure, layout_for, place_kit,
    procedural_kit, resolve_kit_glb_for_schema,
};
use vfs_core::geodesy::ned_basis;
use vfs_core::math::DEG;
use vfs_core::types::{TerrainQuality, TerrainSampler};
use vfs_model::{
    AircraftModelPass, BODY_TO_MODEL_DMAT3, BodyTransform, Emission, GlbAsset, JointValues, ModelController,
    ModelSetup, PartPose, Visibility,
};
use vfs_render::glam::{DVec3, Vec3};
use vfs_render::{GeometryPass, Gpu, PassSlot, Renderer};
use vfs_scenery::ExclusionPolygon;
use vfs_world::airports::Airport;
use vfs_world::pavement::PavementLayout;

use crate::pavement::PavementLoad;

/// Minimum interval between re-placements when streamed tiles publish new snapshots after initial
/// placement, matching the runway pass's 2-second cadence.
const REPLACE_INTERVAL: Duration = Duration::from_secs(2);
/// FAA civil land airport rotating beacon speed: 12 RPM (24 alternating white/green flashes per minute).
const BEACON_RAD_PER_S: f64 = 0.4 * std::f64::consts::PI;
/// Margin added around each loaded kit footprint when suppressing overlapping OSM building
/// extrusions, accommodating minor OSM digitization offsets without reaching neighbouring buildings.
const EXCLUSION_MARGIN_M: f64 = 2.0;
/// Margin round each footprint in the box whose ground a placement reads, for the skip on an
/// unchanged box (docs/design/m8-kit-placement.md). `content_over` widens it further.
const CONTENT_MARGIN_M: f64 = 2.0;

/// The authored assets (`crate::locations`) when either `airports/<ICAO>/kit/` or
/// `airports/common/kit/` exists.
pub fn assets_root_for(icao: &str) -> Option<PathBuf> {
    assets_root_for_in(crate::locations::get().assets.as_ref()?, icao)
}

fn assets_root_for_in(assets_out: &Path, icao: &str) -> Option<PathBuf> {
    let has_airport = assets_out.join("airports").join(icao).join("kit").is_dir();
    let has_common = assets_out.join("airports").join("common").join("kit").is_dir();
    (has_airport || has_common).then(|| assets_out.to_path_buf())
}

/// Converts a [`PlacedStructure`]'s local-level Model-to-ECEF frame (`+X` forward, `+Y` up, `+Z`
/// right) into the [`BodyTransform`] expected by [`AircraftModelPass`], whose renderer multiplies
/// `body_to_ecef * MODEL_TO_BODY_DMAT3`.
pub fn structure_body_transform(placed: &PlacedStructure) -> BodyTransform {
    BodyTransform::new(placed.origin_ecef, placed.model_to_ecef * BODY_TO_MODEL_DMAT3)
}

/// Smooth dusk/night lighting factor in `0.0..=1.0` from `sin(sun_elevation)`.
///
/// Zero in full daylight (`>= +3°` sun elevation), ramping smoothly through sunset and twilight to
/// `1.0` once the sun is `~4.6°` below the horizon.
pub fn dusk_factor(sun_elevation_sin: f32) -> f32 {
    if !sun_elevation_sin.is_finite() {
        return 0.0;
    }
    let t = ((0.052 - sun_elevation_sin) / (0.052 - (-0.08))).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Sine of the local solar elevation angle at `airport` for `sun_ecef` (unit ECEF vector toward sun).
pub fn sun_elevation_sin(airport: &Airport, sun_ecef: [f64; 3]) -> f32 {
    let [_, _, down] = ned_basis(airport.lat, airport.lon);
    let up = -DVec3::from_array(down);
    DVec3::from_array(sun_ecef).dot(up) as f32
}

/// Right-handed rotation angle around Model `+Y` (`windsock_swivel`) so the sock cone (authored
/// extending along Model `+X`) points downwind from `wind_from_deg` (true meteorological direction
/// the wind blows *from*, degrees clockwise from North).
pub fn windsock_yaw_rad(structure_heading_rad: f64, wind_from_deg: f64) -> f32 {
    if !structure_heading_rad.is_finite() || !wind_from_deg.is_finite() {
        return 0.0;
    }
    let downwind_rad = (wind_from_deg + 180.0) * DEG;
    // Rotating Model +X around +Y by +alpha produces cos(alpha)*X - sin(alpha)*Z, turning
    // counter-clockwise (decreasing true heading). Negating the heading delta aligns +X downwind.
    (structure_heading_rad - downwind_rad).rem_euclid(std::f64::consts::TAU) as f32
}

/// Deterministic rotating aerodrome beacon angle (radians about Model `+Y`) at simulation time `t`.
pub fn beacon_angle_rad(sim_time_s: f64) -> f32 {
    if !sim_time_s.is_finite() {
        return 0.0;
    }
    (sim_time_s * BEACON_RAD_PER_S).rem_euclid(std::f64::consts::TAU) as f32
}

/// The least light on a lighted wind cone's top: 2 foot-candles, FAA AC 150/5345-27E, 3.6.1
/// (docs/design/m8-lit-windsock.md).
const WINDSOCK_LIGHT_LUX: f32 = 21.5;

/// Dusk/night emissive luminance scaling (`cd/m²` per unit authored glTF `emissiveFactor`) for one
/// kit structure. Uses data-driven [`EmissionProfile`] when present (schema 2 / procedural kit),
/// falling back to [`structure_emission`] when `profile` is `None` (schema 1, bit-identical).
pub fn emission_for_profile(profile: Option<EmissionProfile>, id: &str, dusk: f32) -> Emission {
    let Some(profile) = profile else {
        return structure_emission(id, dusk);
    };
    let d = dusk.clamp(0.0, 1.0);
    let mut emission = Emission::dark();
    if d <= 0.0 {
        return emission;
    }
    let mut set = |prefix: String, nits: f32| {
        emission.lamps.insert(prefix, nits * d);
    };
    match profile {
        EmissionProfile::None => {}
        EmissionProfile::Tower => {
            set(format!("{id}_cab_interior"), 70.0);
            set(format!("{id}_beacon_lens_"), 450.0);
            set(format!("{id}_obstruction_light"), 100.0);
            set("common_atc_tower_cab_interior".to_owned(), 70.0);
            set("common_atc_tower_beacon_lens_".to_owned(), 450.0);
            set("common_atc_tower_obstruction_light".to_owned(), 100.0);
        }
        EmissionProfile::Beacon => {
            set(format!("{id}_beacon_lens_"), 450.0);
            set(format!("{id}_obstruction_light"), 100.0);
            set("common_beacon_tower_beacon_lens_".to_owned(), 450.0);
            set("common_beacon_tower_obstruction_light".to_owned(), 100.0);
        }
        EmissionProfile::Windsock => {
            set(format!("{id}_obstruction_light"), 100.0);
            set("common_windsock_obstruction_light".to_owned(), 100.0);
            // The lamps over the sock, as the glow of a white cloth under them.
            set("common_windsock_band_".to_owned(), WINDSOCK_LIGHT_LUX / std::f32::consts::PI);
        }
        EmissionProfile::Hangar => {
            set(format!("{id}_flood_hood_"), 120.0);
            set(format!("{id}_sign_fascia"), 220.0);
            set("common_ga_hangar_flood_hood_".to_owned(), 120.0);
            set("common_ga_hangar_sign_fascia".to_owned(), 220.0);
        }
        EmissionProfile::Terminal => {
            set(format!("{id}_interior_concourse"), 70.0);
            set(format!("{id}_eave_flood_"), 120.0);
            set(format!("{id}_sign_fascia"), 220.0);
            set(format!("{id}_gate_sign_"), 220.0);
            set("common_terminal_bay_interior_concourse".to_owned(), 70.0);
            set("common_terminal_bay_eave_flood_".to_owned(), 120.0);
        }
        EmissionProfile::FuelFarm => {
            set(format!("{id}_placard_"), 200.0);
            set("common_fuel_farm_placard_".to_owned(), 200.0);
        }
        EmissionProfile::TaxiwaySigns => {
            set(format!("{id}_face_"), 110.0);
        }
    }
    emission
}

/// Legacy ID-based dusk/night emissive lookup for KJAC schema-1 structures.
pub fn structure_emission(id: &str, dusk: f32) -> Emission {
    let d = dusk.clamp(0.0, 1.0);
    let mut emission = Emission::dark();
    if d <= 0.0 {
        return emission;
    }
    let mut set = |prefix: &str, nits: f32| {
        emission.lamps.insert(prefix.to_owned(), nits * d);
    };
    match id {
        "kjac_terminal" => {
            // Warm interior concourse (`concourse_warm`, factor ~0.65 -> ~45 cd/m², matching town windows).
            set("kjac_terminal_interior_concourse", 70.0);
            // Under-eave apron floodlight lenses (`emit_flood_white`, strength 4.5 -> ~540 cd/m²).
            set("kjac_terminal_eave_flood_", 120.0);
            // Backlit fascia & gate signs (`mat_sign_*`, factor 0.18 -> ~40 cd/m²).
            set("kjac_terminal_sign_fascia", 220.0);
            set("kjac_terminal_gate_sign_", 220.0);
        }
        "kjac_fbo_hangar" => {
            set("kjac_fbo_hangar_flood_hood_", 120.0);
            set("kjac_fbo_hangar_sign_fascia", 220.0);
        }
        "kjac_fuel_farm" => {
            set("kjac_fuel_farm_placard_", 200.0);
        }
        "kjac_taxiway_signs" => {
            // FAA L-858 internally lighted mandatory hold-short (`19-01`) & location (`A4`) signs
            // (`emissiveFactor = 0.85` modulated by `kjac_signage.png` -> ~94 cd/m² white legend).
            set("kjac_taxiway_signs_face_", 110.0);
        }
        "kjac_tower_arff" => {
            // Rotating green/white aerodrome beacon lenses (strength ~4.5-4.8 -> ~2,100 cd/m²).
            set("kjac_tower_arff_beacon_lens_", 450.0);
        }
        "kjac_windsock" => {
            // Top red obstruction light (`emit_papi_red`, strength 6.0 -> ~600 cd/m²).
            set("kjac_windsock_obstruction_light", 100.0);
        }
        _ => {}
    }
    emission
}

struct KitStructure {
    id: String,
    emission_profile: Option<EmissionProfile>,
    controller: ModelController,
    true_heading_rad: Option<f64>,
    quality: Option<TerrainQuality>,
}

impl KitStructure {
    fn has_beacon(&self) -> bool {
        matches!(self.emission_profile, Some(EmissionProfile::Tower | EmissionProfile::Beacon))
            || self.id == "kjac_tower_arff"
    }

    /// By its name too: an unlit airport's has no light to know it by.
    fn has_windsock(&self) -> bool {
        matches!(self.emission_profile, Some(EmissionProfile::Windsock))
            || matches!(self.id.as_str(), "kjac_windsock" | "procedural_windsock")
            || self.id.starts_with(MAPPED_WINDSOCK)
    }
}

/// The layout `airport`'s kit is loaded from: its curated one, or once the pavement has settled the
/// procedural one, or `None` where there's nothing to place.
fn chosen_layout(
    airport: &Airport,
    pavement: Option<&PavementLayout>,
    near: Near<'_>,
    pavement_settled: bool,
) -> Result<Option<Layout>> {
    let layout = match layout_for(&airport.icao)? {
        Some(curated) => curated,
        None => {
            let procedural = procedural_kit(airport, pavement, near, pavement_settled);
            if !procedural.structures.is_empty()
                && let Err(error) = procedural.validate()
            {
                log::warn!(
                    "{} airport kit: procedural layout failed validation, skipping: {error}",
                    airport.icao
                );
                return Ok(None);
            }
            procedural
        }
    };
    Ok((!layout.structures.is_empty()).then_some(layout))
}

/// The window's kit: what's drawn, the airport it's for, and its place among the renderer's passes.
///
/// No kit stops a flight or leaves one half changed. A new one is loaded before the old one goes,
/// and one that doesn't load is logged and flown without.
pub struct WindowKit {
    slot: PassSlot,
    /// The airport the kit is for, whether or not it has one.
    icao: Option<String>,
    kit: Option<AirportKit>,
    /// Whether the flight that's to start still has its Tier 2 fixtures to place.
    to_place: bool,
    /// What the airplane's model is drawn with, lent to every kit.
    lent: Option<ModelSetup>,
}

impl WindowKit {
    /// None yet. It'll be drawn after the passes `renderer` has, and ahead of those it's given next:
    /// a cockpit's glass has to go over a tower's. `aircraft` is one of those. Its pipelines are lent
    /// to every kit: making a set was most of what the frame that starts a flight took
    /// (docs/design/m8-start-frame.md).
    pub fn beside(renderer: &mut Renderer, aircraft: &AircraftModelPass) -> Self {
        Self {
            slot: renderer.add_slot(),
            icao: None,
            kit: None,
            to_place: false,
            lent: Some(aircraft.setup()),
        }
    }

    /// One that's lent nothing, so each kit makes its own pipelines.
    #[cfg(test)]
    pub fn new(renderer: &mut Renderer) -> Self {
        Self { slot: renderer.add_slot(), icao: None, kit: None, to_place: false, lent: None }
    }

    pub fn kit_mut(&mut self) -> Option<&mut AirportKit> {
        self.kit.as_mut()
    }

    pub fn kit(&self) -> Option<&AirportKit> {
        self.kit.as_ref()
    }

    /// The footprints at `airport` the scenery leaves its own buildings out of.
    #[cfg(test)]
    fn exclusions(&self, airport: &Airport) -> Vec<ExclusionPolygon> {
        self.kit.as_ref().map_or_else(Vec::new, |kit| kit.exclusion_polygons(airport))
    }

    /// Takes `airport`'s curated kit in place of another airport's.
    pub fn move_to(
        &mut self,
        gpu: &Gpu,
        renderer: &mut Renderer,
        assets: Option<PathBuf>,
        airport: &Airport,
    ) {
        if self.icao.as_deref().is_some_and(|icao| icao.eq_ignore_ascii_case(&airport.icao)) {
            return;
        }
        self.icao = Some(airport.icao.clone());
        self.swap(gpu, renderer, assets, chosen_layout(airport, None, Near::default(), false));
    }

    /// A flight from `airport` is to start.
    pub fn begin(&mut self, airport: &Airport) {
        if let Some(kit) = &mut self.kit {
            kit.set_airport(airport);
        }
        self.to_place = matches!(layout_for(&airport.icao), Ok(None));
    }

    /// Places the Tier 2 fixtures of an airport without a curated kit, once for each flight and in
    /// the frame that starts it: nothing the flight will have can come after, and nothing moves
    /// while it's flown. Where the pavement hasn't settled, or the last flight's fixtures stand
    /// where these would, what's there stays. Returns whether the kit changed.
    pub fn place(
        &mut self,
        gpu: &Gpu,
        renderer: &mut Renderer,
        assets: Option<PathBuf>,
        airport: &Airport,
        pavement: Option<&PavementLoad>,
    ) -> bool {
        if !std::mem::take(&mut self.to_place) || !pavement.is_none_or(PavementLoad::settled) {
            return false;
        }
        let paved = pavement.and_then(PavementLoad::drawn);
        let tiles = pavement.map_or_else(Vec::new, PavementLoad::near);
        let layout = chosen_layout(airport, paved, Near::tiles(&tiles), true);
        if let Ok(layout) = &layout
            && match (&self.kit, layout) {
                (Some(kit), Some(layout)) => kit.layout.same_as(layout),
                (kit, layout) => kit.is_none() && layout.is_none(),
            }
        {
            return false;
        }
        self.swap(gpu, renderer, assets, layout);
        true
    }

    /// Loads `layout`'s kit, and only then lets the one there go. Without one, or with one that
    /// doesn't load, there's none.
    fn swap(
        &mut self,
        gpu: &Gpu,
        renderer: &mut Renderer,
        assets: Option<PathBuf>,
        layout: Result<Option<Layout>>,
    ) {
        let mut passes = Vec::new();
        let loaded = layout.and_then(|layout| match (assets, layout) {
            (Some(assets), Some(layout)) => {
                let (view_layout, lent) = (renderer.view_layout(), self.lent.as_ref());
                AirportKit::from_layout_in(gpu, view_layout, lent, assets, layout, |pass| passes.push(pass))
            }
            _ => Ok(None),
        });
        self.kit = loaded.unwrap_or_else(|error| {
            let icao = self.icao.as_deref().unwrap_or_default();
            log::error!("{icao} airport kit: not loaded, so the flight goes without: {error:#}");
            passes.clear();
            None
        });
        renderer.fill_slot(self.slot, passes);
    }
}

/// Manages the loaded airport building-kit passes and their terrain-refinement lifecycle for a
/// curated Tier 1 `Layout` or a Tier 2 procedural layout.
pub struct AirportKit {
    assets_root: PathBuf,
    layout: Layout,
    expected_count: usize,
    structures: Vec<KitStructure>,
    placed: bool,
    settled: bool,
    last_surface: Option<Arc<dyn TerrainSampler>>,
    last_attempt: Option<Instant>,
    /// `content_over` of the buildings' box on the surface last placed on, or attempted: a
    /// surface with the same value would place them the same, so it isn't placed.
    kept_content: Option<u64>,
    last_dusk: Option<f32>,
    logged_waiting: bool,
}

impl AirportKit {
    /// Loads the kit for `airport`: uses curated `vfs_airport::layout_for(&airport.icao)` when
    /// available, otherwise falls back to Tier 2 `procedural_kit` once pavement has settled.
    ///
    /// Returns `Ok(None)` cleanly if the layout has no structures, `VFS_ASSETS_OUT` is unset, or
    /// none of the layout's `.glb` files are built yet (soft-fail, never blocks flight start).
    pub fn for_airport(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        airport: &Airport,
        pavement: Option<&PavementLayout>,
        near: Near<'_>,
        pavement_settled: bool,
        add_pass: impl FnMut(Box<dyn GeometryPass>),
    ) -> Result<Option<Self>> {
        let Some(assets_root) = assets_root_for(&airport.icao) else {
            return Ok(None);
        };
        Self::for_airport_in(
            gpu,
            view_layout,
            assets_root,
            airport,
            pavement,
            near,
            pavement_settled,
            add_pass,
        )
    }

    /// Same as [`Self::for_airport`], with an explicit `assets_root` directory.
    #[allow(clippy::too_many_arguments)]
    pub fn for_airport_in(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        assets_root: PathBuf,
        airport: &Airport,
        pavement: Option<&PavementLayout>,
        near: Near<'_>,
        pavement_settled: bool,
        add_pass: impl FnMut(Box<dyn GeometryPass>),
    ) -> Result<Option<Self>> {
        match chosen_layout(airport, pavement, near, pavement_settled)? {
            Some(layout) => Self::from_layout_in(gpu, view_layout, None, assets_root, layout, add_pass),
            None => Ok(None),
        }
    }

    /// Loads the KJAC kit `.glb` assets from an explicit `assets_root` (containing `airports/KJAC/kit/*.glb`).
    #[cfg(test)]
    pub fn from_assets_root(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        assets_root: PathBuf,
        add_pass: impl FnMut(Box<dyn GeometryPass>),
    ) -> Result<Option<Self>> {
        let layout = Layout::kjac()?;
        Self::from_layout_in(gpu, view_layout, None, assets_root, layout, add_pass)
    }

    /// Loads any validated schema-1 or schema-2 [`Layout`] from `assets_root`, resolving both
    /// `airports/<ICAO>/kit/*.glb` and `airports/common/kit/*.glb` and soft-failing on missing
    /// `.glb` files. The models are drawn with `lent`, or with pipelines of the kit's own where
    /// there's none or it's another renderer's.
    pub fn from_layout_in(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        lent: Option<&ModelSetup>,
        assets_root: PathBuf,
        layout: Layout,
        mut add_pass: impl FnMut(Box<dyn GeometryPass>),
    ) -> Result<Option<Self>> {
        layout.validate()?;
        let expected_count = layout.structures.len();
        let mut structures = Vec::with_capacity(expected_count);
        let mut missing = Vec::new();
        let icao = layout.icao.clone();
        // An airport has the same windsock many times over: a file is read once, and every model is
        // drawn with the pipelines lent, or else the first one's.
        let mut assets: BTreeMap<PathBuf, Arc<GlbAsset>> = BTreeMap::new();
        let mut passes: Vec<AircraftModelPass> = Vec::with_capacity(expected_count);
        let mut setup = lent.filter(|lent| lent.fits(gpu, view_layout)).cloned();

        for spec in &layout.structures {
            let glb_path =
                match resolve_kit_glb_for_schema(&assets_root, &icao, &spec.kit_glb, layout.schema_version) {
                    Ok(path) => path,
                    Err(error) => {
                        log::warn!("{icao} airport kit: invalid path for '{}': {error}", spec.id);
                        missing.push(spec.id.clone());
                        continue;
                    }
                };
            if !glb_path.is_file() {
                missing.push(spec.id.clone());
                continue;
            }
            let asset = match assets.get(&glb_path) {
                Some(asset) => Ok(Arc::clone(asset)),
                None => GlbAsset::load_from_path(&glb_path).map(Arc::new),
            };
            let made = asset.and_then(|asset| {
                assets.insert(glb_path.clone(), Arc::clone(&asset));
                let pass = match &setup {
                    Some(setup) => AircraftModelPass::from_setup(gpu, setup.clone(), asset)?,
                    None => AircraftModelPass::try_from_asset(gpu, view_layout, asset)?,
                };
                setup.get_or_insert_with(|| pass.setup());
                Ok(pass)
            });
            match made {
                Ok(mut pass) => {
                    pass.set_casts_terrain_shadows(true);
                    pass.set_outdoors(true);
                    let controller = pass.controller();
                    // Fail closed: remain hidden until valid non-Stale terrain placement succeeds.
                    controller.set_visibility(Visibility { drawn: false, ..Visibility::default() });
                    controller.set_emission(Emission::dark());
                    passes.push(pass);
                    structures.push(KitStructure {
                        id: spec.id.clone(),
                        emission_profile: spec.emission_profile,
                        controller,
                        true_heading_rad: None,
                        quality: None,
                    });
                }
                Err(error) => {
                    log::warn!("{icao} airport kit: {} did not load: {error}", glb_path.display());
                    missing.push(spec.id.clone());
                }
            }
        }

        passes.into_iter().for_each(|pass| add_pass(Box::new(pass)));

        if structures.is_empty() {
            log::warn!(
                "{icao} airport kit: no kit models loaded from {} (missing/failed: {})",
                assets_root.display(),
                missing.join(", ")
            );
            return Ok(None);
        }
        if !missing.is_empty() {
            log::warn!(
                "{icao} airport kit: loaded {}/{} models from {} (missing: {})",
                structures.len(),
                expected_count,
                assets_root.display(),
                missing.join(", ")
            );
        } else {
            log::info!(
                "{icao} airport kit: loaded {}/{} models from {}",
                structures.len(),
                expected_count,
                assets_root.display()
            );
        }

        Ok(Some(Self {
            assets_root,
            layout,
            expected_count,
            structures,
            placed: false,
            settled: false,
            last_surface: None,
            last_attempt: None,
            kept_content: None,
            last_dusk: None,
            logged_waiting: false,
        }))
    }

    /// ICAO identifier of the layout currently loaded in this kit.
    #[cfg(test)]
    pub fn icao(&self) -> &str {
        &self.layout.icao
    }

    /// Resets placement state after an airport switch; hides structures immediately if leaving this
    /// kit's airport.
    pub fn set_airport(&mut self, airport: &Airport) {
        self.settled = false;
        self.last_surface = None;
        self.last_attempt = None;
        self.kept_content = None;
        self.last_dusk = None;
        self.logged_waiting = false;
        if !airport.icao.eq_ignore_ascii_case(&self.layout.icao) {
            self.hide_all();
        }
    }

    /// Geodetic exclusion polygons for every loaded kit structure at `airport`, expanded by
    /// [`EXCLUSION_MARGIN_M`] so overlapping OSM building extrusions in `vfs-scenery` are
    /// suppressed. Returns an empty list for airports without loaded kit structures.
    pub fn exclusion_polygons(&self, airport: &Airport) -> Vec<ExclusionPolygon> {
        if !airport.icao.eq_ignore_ascii_case(&self.layout.icao) || self.structures.is_empty() {
            return Vec::new();
        }
        let loaded: BTreeSet<&str> = self.structures.iter().map(|s| s.id.as_str()).collect();
        let Ok(footprints) = self.layout.structure_footprints(airport, EXCLUSION_MARGIN_M) else {
            return Vec::new();
        };
        footprints
            .into_iter()
            // A mapped windsock stands clear of the buildings by itself, and only its mast is there.
            .filter(|fp| loaded.contains(fp.id.as_str()) && !fp.id.starts_with(MAPPED_WINDSOCK))
            .filter_map(|fp| match ExclusionPolygon::new(fp.corners.to_vec()) {
                Ok(poly) => Some(poly),
                Err(error) => {
                    log::warn!(
                        "{} airport kit: skipping invalid exclusion footprint for '{}': {error}",
                        self.layout.icao,
                        fp.id
                    );
                    None
                }
            })
            .collect()
    }

    /// Re-places structures whenever `surface` changes (a new `Arc` published by `WorldTerrain`),
    /// updates dusk emissives, and steps rotating airport beacons and wind-aligned windsocks.
    ///
    /// Identical `Arc<dyn TerrainSampler>` snapshots are skipped in O(1) via [`Arc::ptr_eq`].
    /// Once initially placed, subsequent snapshot refinements are throttled to [`REPLACE_INTERVAL`]
    /// unless `force_place` is `true` (e.g., on terrain settle or capture-flight hold). A due
    /// snapshot whose ground under the buildings is what the last placement read
    /// (`TerrainSampler::content_over`) isn't placed: the seats would be the same, bit for bit
    /// (docs/design/m8-kit-placement.md).
    pub fn update(
        &mut self,
        airport: &Airport,
        surface: Arc<dyn TerrainSampler>,
        sun_ecef: [f64; 3],
        wind_from_deg: f64,
        sim_time_s: f64,
        force_place: bool,
    ) {
        if !airport.icao.eq_ignore_ascii_case(&self.layout.icao) {
            if self.placed {
                self.hide_all();
            }
            return;
        }

        let surface_changed = self.last_surface.as_ref().is_none_or(|prev| !Arc::ptr_eq(prev, &surface));
        let due = surface_changed
            && (force_place
                || !self.placed
                || self.last_attempt.is_none_or(|at| at.elapsed() >= REPLACE_INTERVAL));
        if due {
            self.last_surface = Some(Arc::clone(&surface));
            let content = self
                .layout
                .bounds(airport, CONTENT_MARGIN_M)
                .ok()
                .and_then(|bounds| surface.content_over(bounds));
            if content.is_none() || content != self.kept_content {
                self.kept_content = content;
                self.last_attempt = Some(Instant::now());
                self.place(airport, surface.as_ref());
            }
        }

        if !self.placed {
            return;
        }

        let dusk = dusk_factor(sun_elevation_sin(airport, sun_ecef));
        if self.last_dusk.is_none_or(|prev| (prev - dusk).abs() > 1e-3) {
            for structure in &self.structures {
                structure.controller.set_emission(emission_for_profile(
                    structure.emission_profile,
                    &structure.id,
                    dusk,
                ));
            }
            self.last_dusk = Some(dusk);
        }

        for structure in &self.structures {
            let mut joints = JointValues::new();
            let mut animated = false;
            if structure.has_beacon() {
                joints.set_part(
                    "beacon_head",
                    PartPose { slide: false, axis: Vec3::Y, amount: beacon_angle_rad(sim_time_s) },
                );
                animated = true;
            }
            if structure.has_windsock()
                && let Some(heading_rad) = structure.true_heading_rad
            {
                joints.set_part(
                    "windsock_swivel",
                    PartPose {
                        slide: false,
                        axis: Vec3::Y,
                        amount: windsock_yaw_rad(heading_rad, wind_from_deg),
                    },
                );
                animated = true;
            }
            if animated {
                structure.controller.set_joints(joints);
            }
        }
    }

    fn place(&mut self, airport: &Airport, surface: &dyn TerrainSampler) {
        match place_kit(&self.layout, airport, surface, &self.assets_root) {
            Ok((_frame, placements)) => self.apply_placements(&placements),
            Err(KitError::TerrainNotReady { id }) => {
                if !self.logged_waiting {
                    log::info!("{} airport kit: waiting for terrain under '{id}'", self.layout.icao);
                    self.logged_waiting = true;
                }
                if !self.placed {
                    self.hide_all();
                }
            }
            Err(error) => {
                if !self.logged_waiting {
                    log::warn!("{} airport kit: placement unavailable: {error}", self.layout.icao);
                    self.logged_waiting = true;
                }
                if !self.placed {
                    self.hide_all();
                }
            }
        }
    }

    fn apply_placements(&mut self, placements: &[PlacedStructure]) {
        let by_id: BTreeMap<&str, &PlacedStructure> =
            placements.iter().map(|placed| (placed.id.as_str(), placed)).collect();
        let prev_worst = self.worst_quality();
        let was_placed = self.placed;

        let mut placed_any = false;
        let mut all_settled = true;
        for structure in &mut self.structures {
            if let Some(placed) = by_id.get(structure.id.as_str()) {
                structure.controller.set_pose(structure_body_transform(placed));
                structure.controller.set_visibility(Visibility::default());
                structure.true_heading_rad = Some(placed.heading_rad);
                structure.quality = Some(placed.quality);
                placed_any = true;
                if !matches!(placed.quality, TerrainQuality::Dem | TerrainQuality::Patched) {
                    all_settled = false;
                }
            } else {
                structure.controller.set_visibility(Visibility { drawn: false, ..Visibility::default() });
                structure.true_heading_rad = None;
                structure.quality = None;
                all_settled = false;
            }
        }

        self.placed = placed_any;
        self.settled = placed_any && all_settled;
        self.logged_waiting = false;

        let new_worst = self.worst_quality();
        if placed_any && (!was_placed || new_worst != prev_worst) {
            log::info!("{}", self.summary());
        }
    }

    fn hide_all(&mut self) {
        self.kept_content = None;
        for structure in &mut self.structures {
            structure.controller.set_visibility(Visibility { drawn: false, ..Visibility::default() });
            structure.true_heading_rad = None;
            structure.quality = None;
        }
        self.placed = false;
        self.settled = false;
        self.last_dusk = None;
    }

    pub fn loaded_count(&self) -> usize {
        self.structures.len()
    }

    pub fn placed_count(&self) -> usize {
        self.structures.iter().filter(|s| s.quality.is_some()).count()
    }

    /// The layout's structures, loaded or not: the kit is whole when all of them are placed.
    pub fn expected_count(&self) -> usize {
        self.expected_count
    }

    pub fn worst_quality(&self) -> Option<TerrainQuality> {
        self.structures.iter().filter_map(|s| s.quality).min_by_key(|q| match q {
            TerrainQuality::Stale => 0_u8,
            TerrainQuality::Parent => 1_u8,
            TerrainQuality::Dem => 2_u8,
            TerrainQuality::Patched => 3_u8,
        })
    }

    pub fn summary(&self) -> String {
        match self.worst_quality() {
            Some(quality) => format!(
                "{} airport kit: {}/{} structures placed (loaded {}, worst terrain {:?}, {})",
                self.layout.icao,
                self.placed_count(),
                self.expected_count,
                self.loaded_count(),
                quality,
                if self.settled { "settled" } else { "refining" }
            ),
            None => format!(
                "{} airport kit: 0/{} structures placed (loaded {}, waiting for terrain)",
                self.layout.icao,
                self.expected_count,
                self.loaded_count()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_airport::place_kjac_kit;
    use vfs_core::types::{TerrainSample, TerrainSurface};
    use vfs_model::{MODEL_TO_BODY_DMAT3, pipeline_sets_made};
    use vfs_render::{Capture, Exposure, FrameInputs};
    use vfs_world::airports::find_airport;

    #[derive(Debug)]
    struct ConstantSampler {
        height_ellipsoid: f64,
        quality: TerrainQuality,
    }

    impl TerrainSampler for ConstantSampler {
        fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
            TerrainSample {
                height_ellipsoid: self.height_ellipsoid,
                height_msl: self.height_ellipsoid,
                normal: [0.0, 0.0, 1.0],
                friction: 0.42,
                surface: TerrainSurface::Grass,
                quality: self.quality,
                tile_key: "test".to_owned(),
                patch_hash: String::new(),
            }
        }

        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }

        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            self.quality != TerrainQuality::Stale
        }
    }

    fn minimal_glb() -> Vec<u8> {
        let mut bin = Vec::new();
        for v in
            [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]
        {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        for i in [0_u32, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],
            "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":36}},
            {{"buffer":0,"byteOffset":72,"byteLength":12}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
            {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
            {{"bufferView":2,"componentType":5125,"count":3,"type":"SCALAR"}}],
            "meshes":[{{"name":"tri","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"indices":2}}]}}],
            "nodes":[{{"name":"tri","mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
            bin.len()
        );
        let mut json_bytes = json.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        for w in [0x4654_6C67u32, 2, total as u32, json_bytes.len() as u32, 0x4E4F_534Au32] {
            out.extend_from_slice(&w.to_le_bytes());
        }
        out.extend_from_slice(&json_bytes);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        out.extend_from_slice(&bin);
        out
    }

    #[test]
    fn structure_body_transform_recovers_exact_model_to_ecef() {
        let kjac = find_airport("KJAC").expect("KJAC in airport catalogue");
        let sampler = ConstantSampler { height_ellipsoid: 1950.0, quality: TerrainQuality::Dem };
        let (_frame, placements) =
            place_kjac_kit(&kjac, &sampler, Path::new("/tmp")).expect("place KJAC kit");
        assert_eq!(placements.len(), 7);
        for placed in &placements {
            let body = structure_body_transform(placed);
            assert_eq!(body.position_ecef, placed.origin_ecef);
            let recovered = body.body_to_ecef * MODEL_TO_BODY_DMAT3;
            let err = (recovered - placed.model_to_ecef)
                .to_cols_array()
                .into_iter()
                .map(f64::abs)
                .fold(0.0_f64, f64::max);
            assert!(err < 1e-12, "structure '{}' model_to_ecef mismatch: {err}", placed.id);
        }
    }

    #[test]
    fn windsock_swivel_points_model_plus_x_downwind() {
        let kjac = find_airport("KJAC").expect("KJAC in airport catalogue");
        let sampler = ConstantSampler { height_ellipsoid: 1950.0, quality: TerrainQuality::Dem };
        let (_frame, placements) =
            place_kjac_kit(&kjac, &sampler, Path::new("/tmp")).expect("place KJAC kit");
        let sock = placements.iter().find(|p| p.id == "kjac_windsock").expect("windsock placement");
        let [north, east, _down] = ned_basis(sock.lat_rad, sock.lon_rad).map(DVec3::from_array);

        for wind_from_deg in [0.0, 90.0, 180.0, 270.0, 215.0] {
            let yaw = windsock_yaw_rad(sock.heading_rad, wind_from_deg);
            let rotated_model_x = vfs_render::glam::Quat::from_axis_angle(Vec3::Y, yaw) * Vec3::X;
            let world_sock_dir = (sock.model_to_ecef * rotated_model_x.as_dvec3()).normalize();

            let downwind_rad = (wind_from_deg + 180.0) * DEG;
            let expected_downwind = (north * downwind_rad.cos() + east * downwind_rad.sin()).normalize();
            let err = (world_sock_dir - expected_downwind).length();
            assert!(
                err < 1e-5,
                "wind from {wind_from_deg}°: world sock dir {world_sock_dir:?} vs expected {expected_downwind:?} (err={err})"
            );
        }
    }

    #[test]
    fn dusk_factor_and_emissions_stay_dark_in_daylight_and_light_at_night() {
        assert_eq!(dusk_factor(0.5), 0.0);
        assert_eq!(dusk_factor(0.06), 0.0);
        let twilight = dusk_factor(0.0);
        assert!(twilight > 0.1 && twilight < 0.9, "twilight dusk={twilight}");
        assert_eq!(dusk_factor(-0.1), 1.0);
        assert_eq!(dusk_factor(f32::NAN), 0.0);

        for id in [
            "kjac_terminal",
            "kjac_fbo_hangar",
            "kjac_t_hangars",
            "kjac_tower_arff",
            "kjac_fuel_farm",
            "kjac_windsock",
            "kjac_taxiway_signs",
        ] {
            let day = structure_emission(id, 0.0);
            assert_eq!(day, Emission::dark(), "{id} should be dark in daylight");
        }
        assert!(structure_emission("kjac_taxiway_signs", 1.0).lamps["kjac_taxiway_signs_face_"] > 50.0);
        assert!(structure_emission("kjac_terminal", 1.0).lamps["kjac_terminal_interior_concourse"] > 20.0);
        assert!(structure_emission("kjac_tower_arff", 1.0).lamps["kjac_tower_arff_beacon_lens_"] > 100.0);
        assert!(structure_emission("kjac_windsock", 1.0).lamps["kjac_windsock_obstruction_light"] > 50.0);
        assert_eq!(structure_emission("kjac_t_hangars", 1.0), Emission::dark());
    }

    #[test]
    fn stale_terrain_keeps_kit_hidden_then_parent_refines_to_dem_and_finer_dem_and_non_kjac_hides() {
        let Some(mut capture) = Capture::for_test(64, 64) else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("vfs-app-kit-test-{}", std::process::id()));
        let airport_dir = dir.join("airports").join("KJAC");
        let kit_subdir = airport_dir.join("kit");
        std::fs::create_dir_all(&kit_subdir).unwrap();
        let glb = minimal_glb();
        let layout = Layout::kjac().unwrap();
        for spec in &layout.structures {
            std::fs::write(airport_dir.join(&spec.kit_glb), &glb).unwrap();
        }

        let view_layout = capture.renderer_mut().view_layout().clone();
        let mut passes = Vec::new();
        let mut kit = AirportKit::from_assets_root(capture.gpu(), &view_layout, dir.clone(), |pass| {
            passes.push(pass);
        })
        .unwrap()
        .expect("all 7 synthetic kit GLBs load");
        for pass in passes {
            capture.renderer_mut().add_pass(pass);
        }

        assert_eq!(kit.loaded_count(), 7);
        assert!(!kit.placed);
        assert!(kit.structures.iter().all(|s| !s.controller.visibility().drawn));

        let kjac = find_airport("KJAC").unwrap();
        let kbos = find_airport("KBOS").unwrap();
        let [_, _, down] = ned_basis(kjac.lat, kjac.lon);
        let sun_day = [-down[0], -down[1], -down[2]];

        // 1. Stale terrain keeps every structure hidden (fail-closed, no fallback height).
        let stale: Arc<dyn TerrainSampler> =
            Arc::new(ConstantSampler { height_ellipsoid: 1950.0, quality: TerrainQuality::Stale });
        kit.update(&kjac, stale, sun_day, 270.0, 0.0, true);
        assert!(!kit.placed);
        assert!(!kit.settled);
        assert_eq!(kit.worst_quality(), None);
        assert!(kit.structures.iter().all(|s| !s.controller.visibility().drawn));

        // 2. Parent terrain places and shows structures, remaining unsettled for refinement.
        let parent: Arc<dyn TerrainSampler> =
            Arc::new(ConstantSampler { height_ellipsoid: 1950.0, quality: TerrainQuality::Parent });
        kit.update(&kjac, parent, sun_day, 270.0, 1.0, false);
        assert!(kit.placed);
        assert!(!kit.settled);
        assert_eq!(kit.placed_count(), 7);
        assert_eq!(kit.worst_quality(), Some(TerrainQuality::Parent));
        assert!(kit.structures.iter().all(|s| s.controller.visibility().drawn));
        let parent_origin = kit.structures[0].controller.pose().position_ecef;

        // 3. Finer DEM tile arrives (+2.5 m): re-places on new snapshot and marks settled.
        let dem: Arc<dyn TerrainSampler> =
            Arc::new(ConstantSampler { height_ellipsoid: 1952.5, quality: TerrainQuality::Dem });
        kit.update(&kjac, dem, sun_day, 270.0, 2.0, true);
        assert!(kit.placed && kit.settled);
        assert_eq!(kit.worst_quality(), Some(TerrainQuality::Dem));
        let dem_origin = kit.structures[0].controller.pose().position_ecef;
        let lift = (dem_origin - parent_origin).length();
        assert!((lift - 2.5).abs() < 1e-3, "expected ~2.5 m refinement lift, got {lift}");

        // 4. Even finer DEM snapshot (e.g. z12 -> z14, +1.0 m): still updates because Arc changed.
        let fine_dem: Arc<dyn TerrainSampler> =
            Arc::new(ConstantSampler { height_ellipsoid: 1953.5, quality: TerrainQuality::Dem });
        kit.update(&kjac, Arc::clone(&fine_dem), sun_day, 270.0, 2.5, true);
        let fine_origin = kit.structures[0].controller.pose().position_ecef;
        let fine_lift = (fine_origin - dem_origin).length();
        assert!((fine_lift - 1.0).abs() < 1e-3, "expected ~1.0 m fine-DEM lift, got {fine_lift}");

        // 5. Switching away from KJAC hides all structures immediately.
        kit.set_airport(&kbos);
        kit.update(&kbos, Arc::clone(&fine_dem), sun_day, 270.0, 3.0, true);
        assert!(!kit.placed && !kit.settled);
        assert!(kit.structures.iter().all(|s| !s.controller.visibility().drawn));

        // 6. Returning to KJAC re-places and renders cleanly.
        kit.set_airport(&kjac);
        kit.update(&kjac, fine_dem, sun_day, 270.0, 4.0, true);
        assert!(kit.placed && kit.settled);
        assert!(kit.structures.iter().all(|s| s.controller.visibility().drawn));

        let [north, _, down] = ned_basis(kjac.lat, kjac.lon).map(DVec3::from_array);
        let up = -down;
        let inputs = FrameInputs {
            eye_ecef: fine_origin - north * 20.0 + up * 10.0,
            forward: (fine_origin - (fine_origin - north * 20.0 + up * 10.0)).normalize().as_vec3(),
            up: up.as_vec3(),
            fov_y: 45.0_f32.to_radians(),
            sun: up.as_vec3(),
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let pixels = capture.frame(&inputs).expect("render frame with placed KJAC kit");
        assert_eq!(pixels.len(), 64 * 64 * 4);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reviewed_kjac_kit_glbs_load_place_and_render_when_present() {
        let Some(root) =
            assets_root_for("KJAC").filter(|r| r.join("airports").join("KJAC").join("kit").is_dir())
        else {
            eprintln!("Skipping real KJAC kit render test: $VFS_ASSETS_OUT/airports/KJAC/kit not set");
            return;
        };
        let Some(mut capture) = Capture::for_test(160, 90) else {
            return;
        };
        let view_layout = capture.renderer_mut().view_layout().clone();
        let mut passes = Vec::new();
        let mut kit = AirportKit::from_assets_root(capture.gpu(), &view_layout, root, |pass| {
            passes.push(pass);
        })
        .unwrap()
        .expect("real KJAC kit models load");
        for pass in passes {
            capture.renderer_mut().add_pass(pass);
        }
        assert_eq!(kit.loaded_count(), 7, "all 7 KJAC kit GLBs should load");

        let kjac = find_airport("KJAC").unwrap();
        let dem: Arc<dyn TerrainSampler> =
            Arc::new(ConstantSampler { height_ellipsoid: 1950.0, quality: TerrainQuality::Dem });
        let [north, east, down] = ned_basis(kjac.lat, kjac.lon).map(DVec3::from_array);
        let up = -down;
        let sun_day = (up * 0.65 + east * 0.55 - north * 0.52).normalize();
        kit.update(&kjac, Arc::clone(&dem), sun_day.to_array(), 210.0, 2.5, true);
        assert!(kit.placed && kit.settled);
        assert_eq!(kit.placed_count(), 7);

        let terminal = kit.structures.iter().find(|s| s.id == "kjac_terminal").unwrap();
        let target = terminal.controller.pose().position_ecef + up * 4.0;
        let eye = target - east * 75.0 + north * 35.0 + up * 16.0;
        let inputs = FrameInputs {
            eye_ecef: eye,
            forward: (target - eye).normalize().as_vec3(),
            up: up.as_vec3(),
            fov_y: 45.0_f32.to_radians(),
            sun: sun_day.as_vec3(),
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let _ = capture.frame(&inputs).expect("day warm-up");
        let day_pixels = capture.frame(&inputs).expect("day KJAC terminal frame");
        assert!(day_pixels.iter().any(|&b| b > 20), "day frame should draw lit pixels");

        // Night frame verifies backlit emissive textures and night lighting path execute cleanly.
        kit.update(&kjac, dem, (-up).to_array(), 210.0, 5.0, false);
        let night_inputs =
            FrameInputs { sun: (-up).as_vec3(), exposure: Exposure::Manual(0.18 * 8192.0), ..inputs };
        let _ = capture.frame(&night_inputs).expect("night warm-up");
        let night_pixels = capture.frame(&night_inputs).expect("night KJAC terminal frame");
        assert!(
            night_pixels.as_chunks::<4>().0.iter().any(|p| p[0] > 80 && p[1] > 40),
            "night frame should draw warm lit emissive terminal pixels"
        );
    }

    #[test]
    fn kjac_kit_exclusion_polygons_suppress_terminal_osm_building_and_clear_away_from_kjac() {
        use vfs_scenery::build_buildings_with_exclusions;
        use vfs_world::{
            SurfaceSnapshot,
            geoid::Geoid,
            tiles::{TILE_SIZE, TerrainTile, TileKey, mercator_u, mercator_v},
            vector::{Building, Geometry, Point, Polygon, VECTOR_ZOOM, VectorFeature, decode_tile},
        };

        let Some(mut capture) = Capture::for_test(64, 64) else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("vfs-app-kit-excl-test-{}", std::process::id()));
        let airport_dir = dir.join("airports").join("KJAC");
        let kit_subdir = airport_dir.join("kit");
        std::fs::create_dir_all(&kit_subdir).unwrap();
        let glb = minimal_glb();
        let layout = Layout::kjac().unwrap();
        // Load only 2 of the 7 kit structures (`kjac_terminal` + `kjac_fbo_hangar`) to verify
        // exclusions only cover actually-loaded structures.
        for spec in layout.structures.iter().filter(|s| s.id == "kjac_terminal" || s.id == "kjac_fbo_hangar")
        {
            std::fs::write(airport_dir.join(&spec.kit_glb), &glb).unwrap();
        }

        let view_layout = capture.renderer_mut().view_layout().clone();
        let kit = AirportKit::from_assets_root(capture.gpu(), &view_layout, dir.clone(), |_| {})
            .unwrap()
            .expect("2 synthetic KJAC kit GLBs load");
        assert_eq!(kit.loaded_count(), 2);

        let kjac = find_airport("KJAC").unwrap();
        let kbos = find_airport("KBOS").unwrap();
        assert!(kit.exclusion_polygons(&kbos).is_empty(), "non-KJAC airport must have empty exclusions");
        let exclusions = kit.exclusion_polygons(&kjac);
        assert_eq!(exclusions.len(), 2, "only loaded kit structures should produce exclusion polygons");

        // Build a z14 tile containing:
        // 1. An OSM building at KJAC terminal's centre -> must be excluded.
        // 2. An OSM building at KJAC t_hangars (NOT loaded above!) -> must be kept.
        let exact = layout.structure_footprints(&kjac, 0.0).unwrap();
        let centre = |id: &str| {
            let corners = &exact.iter().find(|fp| fp.id == id).unwrap().corners;
            let lat = corners.iter().map(|c| c.0).sum::<f64>() / 4.0;
            let lon = corners.iter().map(|c| c.1).sum::<f64>() / 4.0;
            (lat, lon)
        };
        let (term_lat, term_lon) = centre("kjac_terminal");
        let (th_lat, th_lon) = centre("kjac_t_hangars");
        let tile_key = TileKey::at(term_lat, term_lon, VECTOR_ZOOM).unwrap();
        let to_mvt = |lat: f64, lon: f64| {
            let n = f64::from(1_u32 << tile_key.z);
            Point {
                x: ((mercator_u(lon) * n - f64::from(tile_key.x)) * 4096.0).round() as i32,
                y: ((mercator_v(lat) * n - f64::from(tile_key.y)) * 4096.0).round() as i32,
            }
        };
        let box_around = |lat: f64, lon: f64| {
            let c = to_mvt(lat, lon);
            vec![
                Point { x: c.x - 12, y: c.y - 12 },
                Point { x: c.x + 12, y: c.y - 12 },
                Point { x: c.x + 12, y: c.y + 12 },
                Point { x: c.x - 12, y: c.y + 12 },
            ]
        };

        let mut tile = decode_tile(tile_key, "test", &[]).unwrap();
        for (id, (lat, lon)) in [(1_u64, (term_lat, term_lon)), (2_u64, (th_lat, th_lon))] {
            tile.buildings.push(VectorFeature {
                id: Some(id),
                ordinal: id as u32,
                extent: 4096,
                geometry: Geometry::Polygons(vec![Polygon {
                    exterior: box_around(lat, lon),
                    holes: Vec::new(),
                }]),
                attributes: Building { render_height: Some(10.0), ..Building::default() },
            });
        }

        let geoid = Arc::new(
            Geoid::parse_pgm(
                &std::fs::read(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../public/assets/geoid-egm96-15.pgm"
                ))
                .unwrap(),
            )
            .unwrap(),
        );
        let mut surface = SurfaceSnapshot::new(geoid);
        surface
            .insert_tile(Arc::new(
                TerrainTile::from_heights(
                    TileKey::new(0, 0, 0).unwrap(),
                    vec![1960.0; TILE_SIZE * TILE_SIZE],
                )
                .unwrap(),
            ))
            .unwrap();

        let masked = build_buildings_with_exclusions(&tile, &surface, &exclusions).unwrap();
        assert_eq!(
            masked.stats.excluded, 1,
            "loaded terminal kit footprint should exclude terminal OSM building"
        );
        assert_eq!(masked.stats.buildings, 1, "unloaded T-hangars OSM building should remain");
        assert_eq!(masked.parts[0].feature_id, Some(2));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn emission_for_profile_is_data_driven_and_dark_in_daylight() {
        for profile in [
            EmissionProfile::None,
            EmissionProfile::Tower,
            EmissionProfile::Hangar,
            EmissionProfile::Terminal,
            EmissionProfile::Beacon,
            EmissionProfile::Windsock,
            EmissionProfile::FuelFarm,
            EmissionProfile::TaxiwaySigns,
        ] {
            assert_eq!(
                emission_for_profile(Some(profile), "test_item", 0.0),
                Emission::dark(),
                "{profile:?} must be dark in daylight"
            );
        }
        assert_eq!(emission_for_profile(Some(EmissionProfile::None), "test_item", 1.0), Emission::dark());
        assert!(
            emission_for_profile(Some(EmissionProfile::Tower), "kbos_tower", 1.0).lamps["common_atc_tower_beacon_lens_"]
                > 100.0
        );
        assert!(
            emission_for_profile(Some(EmissionProfile::Beacon), "procedural_beacon_tower", 1.0).lamps["common_beacon_tower_beacon_lens_"]
                > 100.0
        );
        assert!(
            emission_for_profile(Some(EmissionProfile::Windsock), "procedural_windsock", 1.0).lamps["common_windsock_obstruction_light"]
                > 50.0
        );
        assert!(
            emission_for_profile(Some(EmissionProfile::Hangar), "kbos_hangar", 1.0).lamps["common_ga_hangar_flood_hood_"]
                > 50.0
        );
        assert!(
            emission_for_profile(Some(EmissionProfile::Terminal), "kbos_bay", 1.0).lamps["common_terminal_bay_interior_concourse"]
                > 20.0
        );
        assert!(
            emission_for_profile(Some(EmissionProfile::FuelFarm), "kbos_fuel", 1.0).lamps["common_fuel_farm_placard_"]
                > 50.0
        );
        assert!(
            emission_for_profile(Some(EmissionProfile::TaxiwaySigns), "kbos_signs", 1.0).lamps["kbos_signs_face_"]
                > 50.0
        );
        // A lighted windsock's cloth, as bright as 21.5 lux makes a white one; an unlit airport's has none.
        let band = |profile, dusk| {
            emission_for_profile(Some(profile), "procedural_windsock", dusk)
                .lamps
                .get("common_windsock_band_")
                .copied()
        };
        assert!((band(EmissionProfile::Windsock, 1.0).unwrap() - 6.844).abs() < 0.001);
        assert!((band(EmissionProfile::Windsock, 0.5).unwrap() - 3.422).abs() < 0.001);
        assert_eq!(band(EmissionProfile::Windsock, 0.0), None);
        assert_eq!(band(EmissionProfile::None, 1.0), None);
        // Legacy KJAC IDs remain bit-identical when emission_profile is None.
        assert_eq!(
            emission_for_profile(None, "kjac_terminal", 1.0),
            structure_emission("kjac_terminal", 1.0)
        );
    }

    #[test]
    fn for_airport_skips_featured_and_unsettled_then_loads_common_kit_with_soft_fail() {
        let Some(mut capture) = Capture::for_test(64, 64) else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("vfs-app-kit-step6a-test-{}", std::process::id()));
        let common_kit_dir = dir.join("airports").join("common").join("kit");
        std::fs::create_dir_all(&common_kit_dir).unwrap();
        let glb = minimal_glb();
        // Write only common_windsock.glb (omit common_beacon_tower.glb to test soft-fail!).
        std::fs::write(common_kit_dir.join("common_windsock.glb"), &glb).unwrap();

        let view_layout = capture.renderer_mut().view_layout().clone();
        let kjfk = find_airport("KJFK").unwrap();
        // Featured table airport KJFK stays off Tier 2 -> Ok(None).
        let kjfk_kit = AirportKit::for_airport_in(
            capture.gpu(),
            &view_layout,
            dir.clone(),
            &kjfk,
            None,
            Near::default(),
            true,
            |_| {},
        )
        .unwrap();
        assert!(kjfk_kit.is_none(), "featured KJFK must stay off Tier 2");

        // Non-featured airport with real runway geometry: unsettled returns Ok(None).
        let mut non_featured = find_airport("KJAC").unwrap();
        non_featured.icao = "TJAC".to_owned();
        let unsettled_kit = AirportKit::for_airport_in(
            capture.gpu(),
            &view_layout,
            dir.clone(),
            &non_featured,
            None,
            Near::default(),
            false,
            |_| {},
        )
        .unwrap();
        assert!(unsettled_kit.is_none(), "unsettled airport must return Ok(None)");

        // Once settled: loads common_windsock.glb and soft-fails cleanly on missing common_beacon_tower.glb.
        let mut passes = Vec::new();
        let mut kit = AirportKit::for_airport_in(
            capture.gpu(),
            &view_layout,
            dir.clone(),
            &non_featured,
            None,
            Near::default(),
            true,
            |pass| passes.push(pass),
        )
        .unwrap()
        .expect("common_windsock.glb loads while missing beacon soft-fails");
        for pass in passes {
            capture.renderer_mut().add_pass(pass);
        }
        assert_eq!(kit.loaded_count(), 1);
        assert_eq!(kit.expected_count, 2);
        assert_eq!(kit.exclusion_polygons(&non_featured).len(), 1);
        assert!(kit.exclusion_polygons(&kjfk).is_empty());

        let dem: Arc<dyn TerrainSampler> =
            Arc::new(ConstantSampler { height_ellipsoid: 1950.0, quality: TerrainQuality::Dem });
        let [_, _, down] = ned_basis(non_featured.lat, non_featured.lon);
        let sun_night = down;
        kit.update(&non_featured, dem, sun_night, 210.0, 2.0, true);
        assert!(kit.placed && kit.settled);
        assert_eq!(kit.placed_count(), 1);
        assert!(kit.summary().starts_with("TJAC airport kit: 1/2"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn for_airport_accepts_hyphenated_ident_and_soft_fails_zero_width_runway() {
        let Some(mut capture) = Capture::for_test(64, 64) else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("vfs-app-kit-tier2-edge-{}", std::process::id()));
        let common_dir = dir.join("airports").join("common").join("kit");
        std::fs::create_dir_all(&common_dir).unwrap();
        let glb = minimal_glb();
        std::fs::write(common_dir.join("common_windsock.glb"), &glb).unwrap();
        std::fs::write(common_dir.join("common_beacon_tower.glb"), &glb).unwrap();

        let view_layout = capture.renderer_mut().view_layout().clone();

        // 1. A hyphenated ident, as OurAirports has them, loads cleanly (nobody has this one).
        let mut hyphen = find_airport("KJAC").unwrap();
        hyphen.icao = "ZZ-0001".to_owned();
        let mut passes = Vec::new();
        let kit = AirportKit::for_airport_in(
            capture.gpu(),
            &view_layout,
            dir.clone(),
            &hyphen,
            None,
            Near::default(),
            true,
            |pass| passes.push(pass),
        )
        .expect("ZZ-0001 must not error")
        .expect("ZZ-0001 loads common kit fixtures");
        assert_eq!(kit.loaded_count(), 2);

        // 2. Blank/zero runway width soft-fails to Ok(None) instead of blocking flight start.
        let mut zero_width = find_airport("KJAC").unwrap();
        zero_width.icao = "TZRW".to_owned();
        for rwy in &mut zero_width.runways {
            rwy.width = 0.0;
        }
        let mut zw_passes = Vec::new();
        let zw_kit = AirportKit::for_airport_in(
            capture.gpu(),
            &view_layout,
            dir.clone(),
            &zero_width,
            None,
            Near::default(),
            true,
            |pass| zw_passes.push(pass),
        )
        .expect("zero-width procedural airport must soft-fail, not Err");
        assert!(zw_kit.is_none(), "zero-width procedural airport must return Ok(None)");
        assert!(zw_passes.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A flat surface that counts its reads and reports the content the test gives it.
    #[derive(Debug)]
    struct Counted {
        height_ellipsoid: f64,
        content: Option<u64>,
        reads: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl TerrainSampler for Counted {
        fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
            self.reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            TerrainSample {
                height_ellipsoid: self.height_ellipsoid,
                height_msl: self.height_ellipsoid,
                normal: [0.0, 0.0, 1.0],
                friction: 0.42,
                surface: TerrainSurface::Grass,
                quality: TerrainQuality::Dem,
                tile_key: "test".to_owned(),
                patch_hash: String::new(),
            }
        }

        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }

        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            true
        }

        fn content_over(&self, _bounds: [f64; 4]) -> Option<u64> {
            self.content
        }
    }

    /// Gate 4 (docs/design/m8-kit-placement.md): a due surface is placed unless the ground under
    /// the buildings is what the last placement read.
    #[test]
    fn a_due_surface_is_placed_only_when_the_ground_under_the_kit_changed() {
        let Some(mut capture) = Capture::for_test(64, 64) else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("vfs-app-kit-skip-test-{}", std::process::id()));
        let airport_dir = dir.join("airports").join("KJAC");
        std::fs::create_dir_all(airport_dir.join("kit")).unwrap();
        let glb = minimal_glb();
        for spec in &Layout::kjac().unwrap().structures {
            std::fs::write(airport_dir.join(&spec.kit_glb), &glb).unwrap();
        }
        let view_layout = capture.renderer_mut().view_layout().clone();
        let mut passes = Vec::new();
        let mut kit =
            AirportKit::from_assets_root(capture.gpu(), &view_layout, dir.clone(), |pass| passes.push(pass))
                .unwrap()
                .expect("all 7 synthetic kit GLBs load");
        for pass in passes {
            capture.renderer_mut().add_pass(pass);
        }
        let kjac = find_airport("KJAC").unwrap();
        let [_, _, down] = ned_basis(kjac.lat, kjac.lon);
        let sun = [-down[0], -down[1], -down[2]];
        let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let surface = |height: f64, content: Option<u64>| -> Arc<dyn TerrainSampler> {
            Arc::new(Counted { height_ellipsoid: 1950.0 + height, content, reads: Arc::clone(&reads) })
        };
        // Whether this update placed the kit: a placement reads every footprint.
        let placed = |kit: &mut AirportKit, surface: Arc<dyn TerrainSampler>, force: bool| {
            reads.store(0, std::sync::atomic::Ordering::Relaxed);
            kit.update(&kjac, surface, sun, 270.0, 0.0, force);
            reads.load(std::sync::atomic::Ordering::Relaxed) > 0
        };
        let throttle_passes = |kit: &mut AirportKit| {
            kit.last_attempt = Instant::now().checked_sub(REPLACE_INTERVAL);
        };

        assert!(placed(&mut kit, surface(0.0, Some(1)), false), "the first surface is placed");
        assert!(kit.placed);
        let origin = kit.structures[0].controller.pose().position_ecef;

        // a. The same ground, past the throttle: not placed, and the surface is taken.
        throttle_passes(&mut kit);
        let same = surface(5.0, Some(1));
        assert!(!placed(&mut kit, Arc::clone(&same), false), "an unchanged box isn't placed");
        assert!(kit.last_surface.as_ref().is_some_and(|last| Arc::ptr_eq(last, &same)));
        assert_eq!(kit.structures[0].controller.pose().position_ecef, origin);
        assert!(!placed(&mut kit, same, false), "nor asked again");

        // b. Changed ground, past the throttle: placed.
        throttle_passes(&mut kit);
        assert!(placed(&mut kit, surface(1.0, Some(2)), false), "a changed box is placed");

        // c. Changed within the throttle: not placed. Past it, a newer surface with that same
        // content is placed: what's kept is the last placement's content.
        assert!(!placed(&mut kit, surface(2.0, Some(3)), false), "the throttle holds it");
        throttle_passes(&mut kit);
        assert!(placed(&mut kit, surface(2.0, Some(3)), false), "then it's placed");

        // d. No content: every new surface past the throttle is placed, as before.
        throttle_passes(&mut kit);
        assert!(placed(&mut kit, surface(3.0, None), false));
        throttle_passes(&mut kit);
        assert!(placed(&mut kit, surface(3.0, None), false));

        // e. After set_airport, the same content is placed again.
        throttle_passes(&mut kit);
        assert!(placed(&mut kit, surface(4.0, Some(5)), false));
        kit.set_airport(&kjac);
        assert!(placed(&mut kit, surface(4.0, Some(5)), false), "set_airport forgets the content");

        // f. Forced: an unchanged box isn't placed; a changed one is, within the throttle.
        assert!(!placed(&mut kit, surface(4.0, Some(5)), true), "forced, unchanged");
        assert!(placed(&mut kit, surface(6.0, Some(7)), true), "forced, changed, within the throttle");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn common_kit_glbs_meet_gate_6_4_budgets_and_joints() {
        const MAX_TOTAL_BYTES: u64 = 1_500_000;
        let Some(common_dir) = crate::locations::get()
            .assets
            .as_ref()
            .map(|r| r.join("airports").join("common").join("kit"))
            .filter(|d| d.is_dir())
        else {
            eprintln!("Skipping Gate 6.4 common kit test: $VFS_ASSETS_OUT/airports/common/kit not set");
            return;
        };

        let specs: [(&str, usize, Option<&str>, EmissionProfile); 6] = [
            ("common_windsock", 600, Some("windsock_swivel"), EmissionProfile::Windsock),
            ("common_beacon_tower", 1200, Some("beacon_head"), EmissionProfile::Beacon),
            ("common_atc_tower", 4500, Some("beacon_head"), EmissionProfile::Tower),
            ("common_ga_hangar", 2500, None, EmissionProfile::Hangar),
            ("common_fuel_farm", 1500, None, EmissionProfile::FuelFarm),
            ("common_terminal_bay", 3000, None, EmissionProfile::Terminal),
        ];

        let mut total_bytes = 0_u64;
        let gpu_available = Capture::for_test(160, 90).is_some();
        let [north, east, down] =
            ned_basis(42.36 * std::f64::consts::PI / 180.0, -71.0 * std::f64::consts::PI / 180.0)
                .map(DVec3::from_array);
        let up = -down;
        let origin = DVec3::from_array(vfs_core::geodesy::to_ecef(
            42.36 * std::f64::consts::PI / 180.0,
            -71.0 * std::f64::consts::PI / 180.0,
            10.0,
        ));
        let pose = BodyTransform::new(origin, vfs_render::glam::DMat3::from_cols(north, east, down));

        for (id, tri_budget, joint_name, profile) in specs {
            let path = common_dir.join(format!("{id}.glb"));
            assert!(path.is_file(), "missing common kit GLB: {}", path.display());
            let bytes = std::fs::metadata(&path).expect("metadata").len();
            total_bytes += bytes;

            let asset = vfs_model::GlbAsset::load_from_path(&path).expect("GlbAsset loads");
            let tris = asset.total_triangles();
            assert!(tris > 0 && tris <= tri_budget, "{id}: {tris} tris (budget {tri_budget})");
            assert!(!asset.materials.is_empty(), "{id}: expected non-empty materials");
            for mesh in &asset.meshes {
                for prim in &mesh.primitives {
                    assert!(
                        prim.material_index < asset.materials.len(),
                        "{id}: mesh {} material_index {} out of range",
                        mesh.name,
                        prim.material_index
                    );
                }
            }

            if let Some(jname) = joint_name {
                let node = asset
                    .nodes
                    .iter()
                    .find(|n| n.name == jname)
                    .unwrap_or_else(|| panic!("{id}: missing required joint node {jname}"));
                let q = node.base_rotation.to_array();
                let identity = [0.0_f32, 0.0, 0.0, 1.0];
                let diff = q.iter().zip(identity).map(|(a, b)| (a - b).abs()).fold(0.0_f32, f32::max);
                assert!(diff < 1e-5, "{id}: joint {jname} rest rotation {q:?} is not identity");
            }

            let emission = emission_for_profile(Some(profile), id, 1.0);
            let mut matched_lamps = Vec::new();
            for prefix in emission.lamps.keys().filter(|k| k.starts_with("common_")) {
                assert!(
                    asset.nodes.iter().any(|n| n.name.starts_with(prefix)),
                    "{id}: emission prefix {prefix:?} matched no node in {id}.glb"
                );
                matched_lamps.push(prefix.clone());
            }
            let asset_mats = asset.materials.len();
            if gpu_available {
                let mut cap = Capture::for_test(160, 90).expect("capture");
                let layout = cap.renderer_mut().view_layout().clone();
                let mut pass = vfs_model::AircraftModelPass::from_asset(cap.gpu(), &layout, Arc::new(asset));
                pass.set_pose(pose);
                pass.set_emission(emission);
                cap.renderer_mut().add_pass(Box::new(pass));
                let target = origin + up * 6.0;
                let eye = target + east * 32.0 - north * 32.0 + up * 16.0;
                let inputs = FrameInputs {
                    eye_ecef: eye,
                    forward: (target - eye).normalize().as_vec3(),
                    up: up.as_vec3(),
                    fov_y: 45.0_f32.to_radians(),
                    sun: (up * 0.65 + east * 0.55 - north * 0.52).normalize().as_vec3(),
                    exposure: Exposure::Manual(10.0),
                    dt: 1.0 / 60.0,
                };
                let pixels = cap.frame(&inputs).unwrap_or_else(|e| panic!("{id}: render failed: {e}"));
                assert_eq!(pixels.len(), 160 * 90 * 4, "{id}: unexpected framebuffer size");
            }
            eprintln!(
                "gate 6.4 {id}.glb: {bytes} bytes, {tris}/{tri_budget} tris, mats={asset_mats}, joint={joint_name:?}, lamps={matched_lamps:?}"
            );
        }

        assert!(
            total_bytes <= MAX_TOTAL_BYTES,
            "common kit total size {total_bytes} bytes exceeds {MAX_TOTAL_BYTES} byte budget"
        );
        eprintln!("gate 6.4 total: {total_bytes}/{MAX_TOTAL_BYTES} bytes");
    }

    /// A folder of stand-in models for KJAC's kit and the common one, gone when it's dropped.
    struct Assets(PathBuf);

    impl Assets {
        fn new(name: &str) -> Self {
            // Its own, since each takes its folder away with it while others with the name may still read.
            static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("vfs-app-{name}-{}-{n}", std::process::id()));
            let glb = minimal_glb();
            let common = dir.join("airports/common/kit");
            std::fs::create_dir_all(&common).unwrap();
            std::fs::create_dir_all(dir.join("airports/KJAC/kit")).unwrap();
            for spec in &Layout::kjac().unwrap().structures {
                std::fs::write(dir.join("airports/KJAC").join(&spec.kit_glb), &glb).unwrap();
            }
            std::fs::write(common.join("common_windsock.glb"), &glb).unwrap();
            // The same but for its part's name. With its quotes, since "attributes" has a "tri" too.
            let mut beacon = glb;
            for i in 0..beacon.len() - 4 {
                if &beacon[i..i + 5] == b"\"tri\"" {
                    beacon[i..i + 5].copy_from_slice(b"\"bcn\"");
                }
            }
            std::fs::write(common.join("common_beacon_tower.glb"), &beacon).unwrap();
            Self(dir)
        }
        fn root(&self) -> Option<PathBuf> {
            Some(self.0.clone())
        }
    }

    impl Drop for Assets {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// KJAC's runways under a name with no curated kit and no baked pavement.
    fn plain_airport(icao: &str) -> Airport {
        Airport { icao: icao.to_owned(), ..find_airport("KJAC").unwrap() }
    }

    /// `airport`'s pavement with KJAC's tiles offered to it, but for the one at `without`, which
    /// got no answer.
    fn pavement(airport: &Airport, without: Option<usize>) -> PavementLoad {
        let mut load = PavementLoad::new(airport, true).unwrap();
        for (i, tile) in crate::pavement::tests::tiles().iter().enumerate() {
            if without == Some(i) {
                load.failed(tile.key, &vfs_world::vector::VectorError::Unreached("offline".into()));
            } else {
                load.offer(tile);
            }
        }
        load
    }

    fn loaded(kit: &WindowKit) -> Option<(&str, usize)> {
        kit.kit.as_ref().map(|kit| (kit.icao(), kit.loaded_count()))
    }

    #[test]
    fn the_windows_kit_follows_the_flight_from_airport_to_airport() {
        let Some(mut capture) = Capture::for_test(64, 64) else { return };
        let assets = Assets::new("kit-switch");
        let (kjac, other) = (find_airport("KJAC").unwrap(), plain_airport("TSWT"));
        let (gpu, renderer) = capture.parts();
        let mut kit = WindowKit::new(renderer);
        let place =
            |kit: &mut WindowKit, renderer: &mut Renderer, at: &Airport, load: Option<&PavementLoad>| {
                kit.place(gpu, renderer, assets.root(), at, load)
            };

        // A curated kit is there at once, and nothing's placed at the start.
        kit.move_to(gpu, renderer, assets.root(), &kjac);
        kit.begin(&kjac);
        assert_eq!(loaded(&kit), Some(("KJAC", 7)));
        assert_eq!(kit.exclusions(&kjac).len(), 7);
        assert!(!place(&mut kit, renderer, &kjac, None));
        assert_eq!(loaded(&kit), Some(("KJAC", 7)));
        // Another flight from the same airport stands it on the ground afresh.
        kit.kit.as_mut().unwrap().settled = true;
        kit.begin(&kjac);
        assert!(!kit.kit.as_ref().unwrap().settled);

        // An airport without one has none until its flight starts, and then its fixtures.
        kit.move_to(gpu, renderer, assets.root(), &other);
        kit.begin(&other);
        assert_eq!(loaded(&kit), None);
        assert!(kit.exclusions(&other).is_empty() && kit.exclusions(&kjac).is_empty());
        assert!(place(&mut kit, renderer, &other, None));
        assert_eq!(loaded(&kit), Some(("TSWT", 2)));
        assert_eq!(kit.exclusions(&other).len(), 2);
        // Once a flight.
        kit.kit = None;
        assert!(!place(&mut kit, renderer, &other, None));
        assert_eq!(loaded(&kit), None);

        // Back again, to Boston and its own eight windsocks, and to one of the six that has none mapped.
        kit.move_to(gpu, renderer, assets.root(), &kjac);
        kit.begin(&kjac);
        assert_eq!(loaded(&kit), Some(("KJAC", 7)));
        for (icao, has) in [("KBOS", Some(("KBOS", 8))), ("KJFK", None)] {
            let airport = find_airport(icao).unwrap();
            kit.move_to(gpu, renderer, assets.root(), &airport);
            kit.begin(&airport);
            assert_eq!(place(&mut kit, renderer, &airport, None), has.is_some());
            assert_eq!(loaded(&kit), has);
            // They stand clear of the buildings, and take none away.
            assert!(kit.exclusions(&airport).is_empty());
            assert!(kit.kit.iter().flat_map(|kit| &kit.structures).all(KitStructure::has_windsock));
        }
    }

    /// Gates BP2 and BP5 of m8-start-frame.md: with something lent, no kit makes pipelines, whatever
    /// the airplane's model; with nothing lent, each makes one set, and has all its models too.
    #[test]
    fn a_kit_makes_pipelines_only_when_its_lent_none() {
        let Some(mut capture) = Capture::for_test(64, 64) else { return };
        let assets = Assets::new("kit-lent");
        let (kjac, other) = (find_airport("KJAC").unwrap(), plain_airport("TLNT"));
        let (gpu, renderer) = capture.parts();
        // The window's stand-in where there's no exterior model.
        let (aircraft, missing) = crate::model::pass(gpu, renderer.view_layout(), None);
        assert!(missing.is_some());
        for (lent, sets) in [(true, 0), (false, 1)] {
            let mut kit =
                if lent { WindowKit::beside(renderer, &aircraft) } else { WindowKit::new(renderer) };
            let mut made = pipeline_sets_made();
            let mut since = || pipeline_sets_made() - std::mem::replace(&mut made, pipeline_sets_made());
            for _ in 0..2 {
                kit.move_to(gpu, renderer, assets.root(), &kjac);
                assert_eq!((loaded(&kit), since()), (Some(("KJAC", 7)), sets), "lent: {lent}");
                kit.move_to(gpu, renderer, assets.root(), &other);
                kit.begin(&other);
                assert!(kit.place(gpu, renderer, assets.root(), &other, None));
                assert_eq!((loaded(&kit), since()), (Some(("TLNT", 2)), sets), "lent: {lent}");
            }
        }
    }

    /// Whose pipelines a kit is lent.
    #[derive(Clone, Copy, PartialEq)]
    enum Lent {
        Nothing,
        /// The airplane's, whose pass is drawn beside the kit, or gone at once.
        Drawn,
        Gone,
        /// Another renderer's on the same graphics instance, or on one of its own.
        SameInstance,
        AnotherInstance,
    }

    /// How many sets of pipelines `airport`'s kit from `assets` makes in a renderer of its own, and its
    /// frames: of each structure from as many `sides`, `far` metres off, the airplane before it, by day
    /// and then at night with its lights. As it is, and again with all of it seen as in each of `seen`.
    fn frames_of_a_kit(
        assets: &Path,
        airport: &Airport,
        lent: Lent,
        (sides, far): (usize, f64),
        size: (u32, u32),
        seen: &[Visibility],
    ) -> Option<(usize, Vec<Vec<Vec<u8>>>)> {
        let mut capture = Capture::for_test(size.0, size.1)?;
        let mut other = (lent == Lent::AnotherInstance).then(|| Capture::for_test(size.0, size.1));
        let (gpu, renderer) = capture.parts();
        let exterior = (lent == Lent::Drawn || lent == Lent::Nothing)
            .then(|| assets.join("trainer180/trainer180_exterior.glb"))
            .filter(|path| path.exists());
        let second = (lent == Lent::SameInstance)
            .then(|| Renderer::new(gpu, vfs_render::CAPTURE_FORMAT, size.0, size.1));
        let from = match (&second, &mut other) {
            (Some(second), _) => (gpu, second.view_layout()),
            (None, Some(other)) => {
                let (gpu, renderer) = other.as_mut()?.parts();
                (gpu, renderer.view_layout())
            }
            (None, None) => (gpu, renderer.view_layout()),
        };
        let (aircraft, _) = crate::model::pass(from.0, from.1, exterior);
        let mut kit = match lent {
            Lent::Nothing => WindowKit::new(renderer),
            _ => WindowKit::beside(renderer, &aircraft),
        };
        let beside = aircraft.controller();
        match lent {
            Lent::Nothing | Lent::Drawn => renderer.add_pass(Box::new(aircraft)),
            _ => drop(aircraft),
        }
        let made = pipeline_sets_made();
        kit.move_to(gpu, renderer, Some(assets.to_owned()), airport);
        kit.begin(airport);
        kit.place(gpu, renderer, Some(assets.to_owned()), airport, None);
        let made = pipeline_sets_made() - made;
        let kit = kit.kit_mut().expect("a kit");
        let [north, east, down] = ned_basis(airport.lat, airport.lon).map(DVec3::from_array);
        let up = -down;
        let day = (up * 0.65 + east * 0.55 - north * 0.52).normalize();
        let mut frames = |seen: Option<&Visibility>| {
            let mut frames = Vec::new();
            for (sun, exposure) in [(day, 10.0), (-up, 0.18 * 8192.0)] {
                // A new one each time, so a kit hidden before is placed again.
                let ground = Arc::new(ConstantSampler {
                    height_ellipsoid: airport.elevation,
                    quality: TerrainQuality::Dem,
                });
                kit.update(airport, ground, sun.to_array(), 210.0, 2.5, true);
                assert_eq!(kit.placed_count(), kit.loaded_count());
                for structure in &kit.structures {
                    if let Some(seen) = seen {
                        structure.controller.set_visibility(seen.clone());
                    }
                }
                let poses: Vec<_> = kit.structures.iter().map(|s| s.controller.pose()).collect();
                for (pose, side) in poses.iter().flat_map(|pose| (0..sides).map(move |side| (pose, side))) {
                    // From before its front first, where a stand-in's one triangle is seen.
                    let turn = std::f64::consts::TAU * side as f64 / sides as f64;
                    let around =
                        pose.body_to_ecef * (MODEL_TO_BODY_DMAT3 * DVec3::new(turn.sin(), 0.0, turn.cos()));
                    let target = pose.position_ecef + up * (0.05 * far);
                    let eye = target + (around + up * 0.1) * far;
                    beside.set_pose(BodyTransform {
                        position_ecef: pose.position_ecef + around * (0.75 * far) + up * 1.5,
                        ..*pose
                    });
                    let inputs = FrameInputs {
                        eye_ecef: eye,
                        forward: (target - eye).normalize().as_vec3(),
                        up: up.as_vec3(),
                        fov_y: 45.0_f32.to_radians(),
                        sun: sun.as_vec3(),
                        exposure: Exposure::Manual(exposure),
                        dt: 1.0 / 60.0,
                    };
                    capture.renderer_mut().restart();
                    frames.push((0..3).map(|_| capture.frame(&inputs).expect("a frame")).last().unwrap());
                }
            }
            frames
        };
        let shown = std::iter::once(None).chain(seen.iter().map(Some)).map(&mut frames).collect();
        Some((made, shown))
    }

    /// Gates BP1, BP3 and BP4 of m8-start-frame.md: a kit looks the same, to the byte, with the
    /// airplane's pipelines, though the pass that lent them is gone, as with its own. Another
    /// renderer's it leaves alone.
    #[test]
    fn a_kit_looks_the_same_with_pipelines_lent_and_leaves_another_renderers() {
        let assets = Assets::new("kit-lent-frames");
        let kjac = find_airport("KJAC").unwrap();
        let frames = |lent, seen: &[_]| frames_of_a_kit(&assets.0, &kjac, lent, (1, 3.0), (64, 48), seen);
        let away = Visibility { drawn: false, ..Visibility::default() };
        let Some((made, own)) = frames(Lent::Nothing, &[away]) else { return };
        assert_eq!((made, own[0].len()), (1, 14));
        // By day alone: the stand-ins have no lamps.
        assert!(own[0].iter().zip(&own[1]).take(7).all(|(own, away)| own != away), "one isn't in view");
        for (lent, sets) in [(Lent::Gone, 0), (Lent::SameInstance, 1), (Lent::AnotherInstance, 1)] {
            let (made, with) = frames(lent, &[]).unwrap();
            assert_eq!(made, sets);
            assert!(with[0] == own[0], "a kit that made {made} sets looks another way");
        }
    }

    /// Gate BP1 with the real models: Jackson Hole's kit, whose terminal, hangar and tower have
    /// glass, and Amsterdam's fixtures, from four sides by day and at night with their lights, the
    /// airplane beside each. Prints a sum of each frame, to compare with another build's.
    #[test]
    #[ignore = "draws real models, from VFS_ASSETS_OUT"]
    fn real_kits_look_the_same_with_the_airplanes_pipelines() {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let assets = PathBuf::from(std::env::var("VFS_ASSETS_OUT").unwrap());
        let seen = [
            Visibility { drawn: false, ..Visibility::default() },
            Visibility { glass: false, ..Visibility::default() },
        ];
        for (icao, far) in [("KJAC", 60.0), ("EHAM", 25.0)] {
            let airport = find_airport(icao).unwrap();
            let frames = |lent, seen: &[_]| {
                frames_of_a_kit(&assets, &airport, lent, (4, far), (640, 360), seen).unwrap()
            };
            let (own_made, own) = frames(Lent::Nothing, &seen);
            let (made, with) = frames(Lent::Drawn, &[]);
            assert_eq!((own_made, made), (1, 0));
            let mut glass = [0; 2];
            for (n, (own_frame, with)) in own[0].iter().zip(&with[0]).enumerate() {
                let mut sum = DefaultHasher::new();
                own_frame.hash(&mut sum);
                let apart = |other: &[u8]| {
                    own_frame.chunks(4).zip(other.chunks(4)).filter(|(own, other)| own != other).count()
                };
                let [away, panes] = [apart(&own[1][n]), apart(&own[2][n])];
                let night = n >= own[0].len() / 2;
                println!(
                    "FRAME {icao} {n}: {:016x}, the kit is {away} pixels, its glass {panes}",
                    sum.finish()
                );
                if let Ok(dir) = std::env::var("VFS_KIT_FRAMES") {
                    std::fs::write(format!("{dir}/{icao}-{n}.rgba"), with).unwrap();
                }
                assert!(own_frame == with, "{icao} {n} looks another way with the airplane's pipelines");
                glass[usize::from(night)] += panes;
            }
            println!("GLASS {icao}: {} pixels by day, {} at night", glass[0], glass[1]);
        }
    }

    #[test]
    fn an_unlit_airports_windsock_is_dark_and_still_swings() {
        let Some(mut capture) = Capture::for_test(64, 64) else { return };
        let assets = Assets::new("kit-unlit");
        let (gpu, renderer) = capture.parts();
        let mut kit = WindowKit::new(renderer);
        // A gravel strip in Alaska, a lit field the FAA lists no beacon at, Denver, and Locarno, whose
        // windsock is where the map has it.
        let cases = [("00AN", false, 0), ("00N", true, 0), ("KDEN", true, 1), ("LSZL", false, 0)];
        for (code, windsock_lit, beacons) in cases {
            let airport = find_airport(code).unwrap();
            assert_eq!(airport.unlit(), !windsock_lit, "{code}");
            kit.move_to(gpu, renderer, assets.root(), &airport);
            kit.begin(&airport);
            assert!(kit.place(gpu, renderer, assets.root(), &airport, None));
            let structures = &kit.kit.as_ref().unwrap().structures;
            assert_eq!(structures.len(), 1 + beacons, "{code}");
            assert_eq!(structures.iter().filter(|s| s.has_beacon()).count(), beacons, "{code}");
            let windsock = &structures[0];
            assert!(windsock.has_windsock() && windsock.true_heading_rad.is_none(), "{code}");
            assert_eq!(windsock.id.starts_with(MAPPED_WINDSOCK), code == "LSZL", "{code}");
            // Each has the model it names, though they share what draws them.
            for structure in structures {
                let has = |part| structure.controller.centre_of(part).is_some();
                assert_eq!([has("tri"), has("bcn")], [!structure.has_beacon(), structure.has_beacon()]);
            }
            let night = emission_for_profile(windsock.emission_profile, &windsock.id, 1.0);
            assert_eq!(night != Emission::dark(), windsock_lit, "{code}");
        }
    }

    /// The review of b42c299b, item 1.
    #[test]
    fn a_kit_that_doesnt_load_leaves_the_flight_without_one_and_the_next_with_its_own() {
        let Some(mut capture) = Capture::for_test(64, 64) else { return };
        let assets = Assets::new("kit-broken");
        let kjac = find_airport("KJAC").unwrap();
        let mut broken = Layout::kjac().unwrap();
        broken.schema_version = 99;
        let (gpu, renderer) = capture.parts();
        let mut kit = WindowKit::new(renderer);
        for layout in [Ok(Some(broken)), Err(anyhow::anyhow!("no"))] {
            kit.move_to(gpu, renderer, assets.root(), &kjac);
            assert_eq!((loaded(&kit), renderer.slot_len(kit.slot)), (Some(("KJAC", 7)), 7));
            kit.icao = Some("TBAD".to_owned());
            kit.swap(gpu, renderer, assets.root(), layout);
            assert_eq!((loaded(&kit), renderer.slot_len(kit.slot)), (None, 0), "none, and none drawn");
        }
        kit.move_to(gpu, renderer, None, &kjac);
        assert_eq!(loaded(&kit), None, "no assets, no kit");
    }

    /// The review of 503fe530, item 2: a building in a tile that came moves the windsock, though
    /// another tile didn't come and there's no layout.
    #[test]
    fn a_fixture_keeps_clear_of_a_building_in_the_tiles_that_came() {
        keeps_clear_of(false);
    }

    /// And so does water (m8-fixtures-and-water.md).
    #[test]
    fn a_fixture_keeps_clear_of_water_in_the_tiles_that_came() {
        keeps_clear_of(true);
    }

    fn keeps_clear_of(water: bool) {
        use vfs_world::vector::{Building, Geometry, Point, Polygon, VectorFeature, Water};

        let Some(mut capture) = Capture::for_test(64, 64) else { return };
        let assets = Assets::new("kit-building");
        let airport = plain_airport("TBLD");
        let open = procedural_kit(&airport, None, Near::default(), true);
        let spot = [open.structures[0].lat_deg.unwrap(), open.structures[0].lon_deg.unwrap()];
        let mut load = PavementLoad::new(&airport, true).unwrap();
        let mut built = false;
        let tiles = crate::pavement::tests::tiles();
        let n = f64::from(1_u32 << tiles[0].key.z);
        let u = (spot[1] / 360.0 + 0.5) * n;
        let v = vfs_world::tiles::mercator_v(spot[0].to_radians()) * n;
        let (x, y) = (u.floor(), v.floor());
        let lost = tiles.iter().position(|t| (f64::from(t.key.x), f64::from(t.key.y)) != (x, y)).unwrap();
        for (i, tile) in tiles.into_iter().enumerate() {
            let mut tile = Arc::into_inner(tile).unwrap();
            tile.buildings.clear();
            tile.water.clear();
            if (f64::from(tile.key.x), f64::from(tile.key.y)) == (x, y) {
                let at = |f: f64| ((f - f.floor()) * 4_096.0) as i32;
                let corner = |dx: i32, dy: i32| Point { x: at(u) + dx, y: at(v) + dy };
                let exterior = vec![corner(-8, -8), corner(8, -8), corner(8, 8), corner(-8, 8)];
                let geometry = Geometry::Polygons(vec![Polygon { exterior, holes: Vec::new() }]);
                let (id, ordinal, extent) = (Some(1), 0, 4_096);
                if water {
                    let attributes = Water::default();
                    tile.water.push(VectorFeature { id, ordinal, extent, geometry, attributes });
                } else {
                    let attributes = Building::default();
                    tile.buildings.push(VectorFeature { id, ordinal, extent, geometry, attributes });
                }
                built = true;
            }
            if i == lost {
                load.failed(tile.key, &vfs_world::vector::VectorError::Http("connection reset".into()));
            } else {
                load.offer(&Arc::new(tile));
            }
        }
        assert!(built && load.installed().is_none());
        assert_eq!([load.buildings().len(), load.water().len()], [usize::from(!water), usize::from(water)]);
        let (gpu, renderer) = capture.parts();
        let mut kit = WindowKit::new(renderer);
        kit.move_to(gpu, renderer, assets.root(), &airport);
        kit.begin(&airport);
        assert!(kit.place(gpu, renderer, assets.root(), &airport, Some(&load)));
        let layout = &kit.kit.as_ref().unwrap().layout;
        assert_eq!(layout.structures[0].id, open.structures[0].id);
        let moved = [layout.structures[0].lat_deg.unwrap(), layout.structures[0].lon_deg.unwrap()];
        assert_ne!(moved, spot, "the windsock stands in it");
    }

    /// Gate W6 of m8-real-windsocks.md: what O'Hare's seventeen windsocks add to the frame that
    /// starts a flight. The first `place` reads the file too. Beside it, the same with one windsock.
    #[test]
    #[ignore = "times real models and tiles, from VFS_ASSETS_OUT and VFS_WINDSOCK_TILES"]
    fn time_the_placing_of_seventeen_windsocks() {
        let mut capture = Capture::for_test(64, 64).expect("a renderer");
        let assets = PathBuf::from(std::env::var("VFS_ASSETS_OUT").unwrap());
        let dir = std::env::var("VFS_WINDSOCK_TILES").unwrap();
        let airport = find_airport("KORD").unwrap();
        let mut load = PavementLoad::new(&airport, true).unwrap();
        for k in vfs_world::pavement::area(&airport).unwrap() {
            let bytes = std::fs::read(format!("{dir}/KORD-{}-{}.pbf", k.x, k.y)).expect("a tile");
            load.offer(&Arc::new(vfs_world::vector::decode_tile(k, "test", &bytes).unwrap()));
        }
        assert!(load.install(true, |_, _| Ok(())));
        let (gpu, renderer) = capture.parts();
        // The model's shaders are compiled once whatever stands here, so that's done first.
        let mut kit = WindowKit::new(renderer);
        kit.move_to(gpu, renderer, Some(assets.clone()), &find_airport("KJAC").unwrap());
        for round in 0..5 {
            kit.move_to(gpu, renderer, Some(assets.clone()), &find_airport("KJFK").unwrap());
            kit.move_to(gpu, renderer, Some(assets.clone()), &airport);
            kit.begin(&airport);
            let start = Instant::now();
            assert!(kit.place(gpu, renderer, Some(assets.clone()), &airport, Some(&load)));
            let all = start.elapsed();
            let mut layout = kit.kit.as_ref().unwrap().layout.clone();
            let count = layout.structures.len();
            let start = Instant::now();
            let near = vfs_world::windsocks::windsocks_at(&airport).len();
            let finding = start.elapsed();
            layout.structures.drain(1..near);
            let start = Instant::now();
            chosen_layout(&airport, load.drawn(), Near::tiles(&load.near()), true).unwrap();
            kit.swap(gpu, renderer, Some(assets.clone()), Ok(Some(layout)));
            let one = start.elapsed() - finding;
            println!(
                "round {round}: {count} structures {all:?}, with one windsock {one:?}, finding {finding:?}"
            );
        }
    }

    /// The review of 503fe530, item 1: fixtures are placed with the pavement the flight has, and
    /// so are the next flight's.
    #[test]
    fn each_flights_fixtures_go_by_the_pavement_and_buildings_it_starts_with() {
        let Some(mut capture) = Capture::for_test(64, 64) else { return };
        let assets = Assets::new("kit-placing");
        let airport = plain_airport("TPAV");
        let (gpu, renderer) = capture.parts();
        let mut kit = WindowKit::new(renderer);
        kit.move_to(gpu, renderer, assets.root(), &airport);

        // One tile got no answer: no layout, and the other tiles' buildings.
        let mut load = pavement(&airport, Some(5));
        assert!(load.settled() && load.installed().is_none() && !load.buildings().is_empty());
        let bare = procedural_kit(&airport, None, Near::buildings(&load.buildings()), true);
        kit.begin(&airport);
        assert!(kit.place(gpu, renderer, assets.root(), &airport, Some(&load)));
        assert!(kit.kit.as_ref().unwrap().layout.same_as(&bare));

        // It comes while that flight's in the air. Nothing moves.
        load.offer(&crate::pavement::tests::tiles()[5]);
        assert!(!kit.place(gpu, renderer, assets.root(), &airport, Some(&load)));

        // The next flight has the layout, and its fixtures keep clear of it.
        assert!(load.install(true, |_, _| Ok(())));
        let layout = load.drawn().unwrap();
        let clear = procedural_kit(&airport, Some(layout), Near::buildings(&load.buildings()), true);
        assert!(!clear.same_as(&bare), "the taxiways don't matter here, so this shows nothing");
        kit.begin(&airport);
        assert!(kit.place(gpu, renderer, assets.root(), &airport, Some(&load)));
        assert!(kit.kit.as_ref().unwrap().layout.same_as(&clear));

        // One from the same place, with the same around it, keeps the kit it has.
        kit.begin(&airport);
        assert!(!kit.place(gpu, renderer, assets.root(), &airport, Some(&load)));
        assert_eq!(loaded(&kit), Some(("TPAV", 2)));

        // Started by the time limit, before the tiles have settled: what's there stays.
        let waiting = PavementLoad::new(&airport, true).unwrap();
        kit.begin(&airport);
        assert!(!waiting.settled() && !kit.place(gpu, renderer, assets.root(), &airport, Some(&waiting)));
        assert!(kit.kit.as_ref().unwrap().layout.same_as(&clear));
    }
}
