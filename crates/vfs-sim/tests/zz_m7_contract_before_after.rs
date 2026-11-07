use std::{path::PathBuf, sync::Arc};
use vfs_core::{math::DEG, systems::SystemsInitialCondition, types::*};
use vfs_sim::{
    aircraft::{trainer, trainer_with_systems},
    engine::SimulationEngine,
    recording::definition_hash,
    terrain::AnalyticTerrain,
    trim::InitialCondition,
};
#[test]
fn compare_omitted_flight_model_payloads() {
    let dir = PathBuf::from(std::env::var_os("VFS_M7_CONTRACT_DIR").expect("comparison directory"));
    let before = std::env::var("VFS_M7_CONTRACT_MODE").as_deref() == Ok("before");
    if before {
        std::fs::create_dir_all(&dir).unwrap();
    }
    for (id, a, cold) in [
        ("legacy", trainer(), false),
        ("systems-running", trainer_with_systems(), false),
        ("systems-cold", trainer_with_systems(), true),
    ] {
        let env = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
            weather: standard_weather(),
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let ic = InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl: if cold { 1.35 } else { 1000.0 },
            airspeed: if cold { 0.0 } else { 50.0 },
            ..Default::default()
        };
        let condition =
            if cold { SystemsInitialCondition::ColdAndDark } else { SystemsInitialCondition::Running };
        let aircraft = serde_json::to_vec(&a).unwrap();
        let identity = definition_hash(&a).unwrap().into_bytes();
        let mut e = SimulationEngine::new_with_systems(env, &ic, a, condition).unwrap();
        e.paused = false;
        for _ in 0..24 {
            e.step().unwrap();
            assert!(!e.state.crashed);
        }
        let snapshot = e.snapshot().unwrap();
        let recording = e.recording().unwrap().to_bytes().unwrap();
        for (name, bytes) in [
            ("aircraft.json", aircraft),
            ("definition.sha256", identity),
            ("state.json", serde_json::to_vec(&e.state).unwrap()),
            ("controls.json", serde_json::to_vec(&e.controls).unwrap()),
            ("snapshot.json", serde_json::to_vec(&snapshot).unwrap()),
            ("recording.vfs", recording),
        ] {
            let path = dir.join(format!("{id}-{name}"));
            if before {
                assert!(!path.exists());
                std::fs::write(path, &bytes).unwrap();
            } else {
                assert_eq!(std::fs::read(path).unwrap(), bytes, "{id} {name}");
            }
        }
    }
}
