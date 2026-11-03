//! Real surface publications exercise the native engine's missing-data contact gate.
use std::{path::Path, sync::Arc};
use vfs_core::{math::DEG, types::*};
use vfs_sim::{
    aircraft::trainer,
    dynamics::pack,
    engine::{PauseReason, SimulationEngine},
    trim::{InitialCondition, create_state},
};
use vfs_world::{
    geoid::Geoid,
    surface::{HeldSurface, SurfaceSnapshot},
    tiles::{CONTACT_ZOOM, TILE_SIZE, TerrainTile, TileKey},
};
const LAT: f64 = 43.6533 * DEG;
const LON: f64 = -110.7300 * DEG;
fn empty_surface() -> SurfaceSnapshot {
    let bytes =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../public/assets/geoid-egm96-15.pgm"))
            .unwrap();
    SurfaceSnapshot::new(Arc::new(Geoid::parse_pgm(&bytes).unwrap()))
}
fn engine(surface: Arc<SurfaceSnapshot>, altitude_msl: f64) -> SimulationEngine {
    let aircraft = trainer();
    let environment = EnvironmentSnapshot {
        terrain: surface,
        weather: standard_weather(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    };
    let initial =
        InitialCondition { lat: LAT, lon: LON, altitude_msl, airspeed: 50.0, ..InitialCondition::default() };
    let state = create_state(&aircraft, &environment, &initial, 0.04).unwrap();
    let mut engine = SimulationEngine::from_state(
        environment,
        state,
        Controls { throttle: 0.7, ..neutral_controls() },
        aircraft,
    )
    .unwrap();
    engine.paused = false;
    engine
}
fn bits(engine: &SimulationEngine) -> Vec<u64> {
    pack(&engine.state).iter().chain([engine.state.time].iter()).map(|x| x.to_bits()).collect()
}
fn insert_tile(surface: &mut SurfaceSnapshot, zoom: u8) {
    let key = TileKey::at(LAT, LON, zoom).unwrap();
    surface
        .insert_tile(Arc::new(TerrainTile::from_heights(key, vec![2000.0; TILE_SIZE * TILE_SIZE]).unwrap()))
        .unwrap();
}
#[test]
fn empty_high_elevation_surface_pauses_without_advancing_and_loaded_tile_allows_resume() {
    // Neither default sea level nor an explicit held display height establishes coverage.
    for held in [None, Some(HeldSurface { height_msl: 1900.0, tile_key: "held-display".into() })] {
        let mut surface = empty_surface();
        surface.set_fallback(held).unwrap();
        assert_eq!(surface.sample(LAT, LON).quality, TerrainQuality::Stale);
        assert!(!surface.ready(LAT, LON));
        let mut engine = engine(Arc::new(surface.clone()), 4000.0);
        let before = bits(&engine);
        let controls = engine.controls;
        let random = engine.state.rng;
        for _ in 0..3 {
            engine.paused = false; // Retrying cannot advance through missing terrain.
            let paused = engine.step().unwrap();
            assert!(paused.paused);
            assert!(matches!(engine.pause_reason, Some(PauseReason::TerrainUnavailable { .. })));
            assert_eq!(bits(&engine), before);
            assert_eq!(engine.controls, controls);
            assert_eq!(engine.state.rng, random);
            assert_eq!(engine.ticks(), 0);
            assert_eq!(engine.sequence, 0);
        }
        insert_tile(&mut surface, CONTACT_ZOOM);
        assert!(surface.ready(LAT, LON));
        engine.publish_terrain_snapshot(Arc::new(surface));
        engine.paused = false; // The native flight controller resumes after publication.
        assert!(!engine.step().unwrap().paused);
        assert!(engine.pause_reason.is_none());
        assert_eq!(engine.ticks(), 1);
        assert_eq!(engine.sequence, 1);
        assert_ne!(bits(&engine), before);
    }
}
#[test]
fn resident_ancestor_permits_cruise_but_still_pauses_near_contact() {
    let mut surface = empty_surface();
    insert_tile(&mut surface, 10);
    assert_eq!(surface.sample(LAT, LON).quality, TerrainQuality::Parent);
    assert!(!surface.ready(LAT, LON));
    let surface = Arc::new(surface);
    let mut high = engine(surface.clone(), 4000.0);
    assert!(!high.step().unwrap().paused);
    assert_eq!(high.ticks(), 1);
    let mut low = engine(surface, 2020.0);
    let before = bits(&low);
    assert!(low.step().unwrap().paused);
    assert!(matches!(low.pause_reason, Some(PauseReason::TerrainUnavailable { .. })));
    assert_eq!(low.ticks(), 0);
    assert_eq!(bits(&low), before);
}
