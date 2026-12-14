//! The legacy model's divergence in a tumble (docs/design/legacy-tumble-divergence.md): its
//! section 1's inputs, stepped through the engine as the app steps it, until `step()` returns
//! the non-finite forces. A record of the divergence for the user's decision on the fin's
//! force law and on what the app does with a non-finite step. It fixes nothing, so it's
//! ignored, and it passes while the divergence is there.
use std::sync::Arc;

use vfs_core::math::DEG;
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{EnvironmentSnapshot, TerrainSampler, standard_weather};
use vfs_sim::SimError;
use vfs_sim::aircraft::trainer;
use vfs_sim::engine::SimulationEngine;
use vfs_sim::terrain::AnalyticTerrain;
use vfs_sim::trim::InitialCondition;

const KNOT: f64 = 1852.0 / 3600.0;
/// 60 s at the engine's 120 Hz.
const TICKS: u32 = 60 * 120;

#[test]
#[ignore = "a record of the legacy model's divergence in a tumble, for the user's decision; by hand, in release"]
fn the_legacy_model_diverges_in_a_tumble_within_60_s() {
    // 40° N, 75° W, standard weather, no wind, turbulence seed 1, and flat terrain at −5,000 m,
    // out of reach.
    let terrain: Arc<dyn TerrainSampler> = Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, -5000.0));
    let env = EnvironmentSnapshot { terrain, weather: standard_weather(), utc: 0.0, turbulence_seed: 1 };
    // Trimmed at 60 kt and 3,000 m MSL, heading 0, on a level flight path, the engine running.
    let start = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 3000.0,
        heading: 0.0,
        airspeed: 60.0 * KNOT,
        fuel: None,
        flight_path: Some(0.0),
    };
    let mut e = SimulationEngine::new_with_systems(env, &start, trainer(), SystemsInitialCondition::Running)
        .expect("the trainer trims");
    e.paused = false;
    // Held from t = 0: elevator, rudder and aileron +1, throttle 0, flaps 0.
    let mut c = e.controls;
    c.elevator = 1.0;
    c.rudder = 1.0;
    c.aileron = 1.0;
    c.throttle = 0.0;
    c.flaps = 0.0;
    e.set_controls(c).expect("the controls are valid");
    let t0 = e.state.time;
    for tick in 1..=TICKS {
        match e.step() {
            Ok(_) => assert!(
                !e.state.crashed && !e.paused,
                "tick {tick}: crashed {} or paused {:?} before diverging",
                e.state.crashed,
                e.pause_reason
            ),
            Err(err) => {
                println!("step() returned \"{err}\" at {:.3} s, tick {tick}", e.state.time - t0);
                assert!(matches!(err, SimError::NonFinite("forces")), "tick {tick}: {err:?}");
                return;
            }
        }
    }
    panic!("no divergence in 60 s");
}
