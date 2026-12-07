use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use vfs_core::{
    flight_model::{ContactMaterialSample, GroundMaterial},
    math::DEG,
    types::*,
};
use vfs_sim::{
    aircraft::trainer,
    dynamics::pack,
    engine::{PauseReason, ReplayProgress, SimulationEngine},
    error::SimError,
    recording::Recording,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state},
};
#[derive(Debug)]
struct SwitchableTerrain {
    surface: AnalyticTerrain,
    resident: AtomicBool,
}
impl SwitchableTerrain {
    fn set(&self, ready: bool) {
        self.resident.store(ready, Ordering::SeqCst);
    }
}
impl TerrainSampler for SwitchableTerrain {
    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
        self.surface.replay_identity(lat, lon)
    }
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let mut sample = self.surface.sample(lat, lon);
        if !self.ready(lat, lon) {
            // A known coarse surface remains available while contact-resolution data is absent.
            sample.quality = TerrainQuality::Parent;
        }
        sample
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        self.resident.load(Ordering::SeqCst)
    }
    fn geoid(&self, lat: f64, lon: f64) -> f64 {
        self.surface.geoid(lat, lon)
    }
}
fn engine(height: f64) -> (SimulationEngine, Arc<SwitchableTerrain>) {
    let terrain = Arc::new(SwitchableTerrain {
        surface: AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0),
        resident: AtomicBool::new(true),
    });
    let env = EnvironmentSnapshot {
        terrain: terrain.clone(),
        weather: standard_weather(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    };
    let a = trainer();
    let initial = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: height,
        airspeed: 51.44444444444444,
        ..InitialCondition::default()
    };
    let mut state = create_state(&a, &env, &initial, 0.04).expect("initial state");
    state.friction[2] = -0.0;
    let mut engine =
        SimulationEngine::from_state(env, state, Controls { throttle: 0.7, ..neutral_controls() }, a)
            .expect("engine");
    engine.paused = false;
    (engine, terrain)
}
fn bits(state: &SimulationState) -> Vec<u64> {
    pack(state).iter().chain([state.time].iter()).map(|v| v.to_bits()).collect()
}
#[test]
fn native_recording_roundtrips_bits_and_replays_exactly() {
    let (mut source, _) = engine(1000.0);
    for tick in 0..600 {
        if tick == 180 {
            source.controls.elevator += 0.03;
        }
        if tick == 300 {
            source.environment.weather.wind_speed = 2.0;
        }
        source.step().expect("step");
    }
    let expected = source.state.clone();
    let record = source.recording().expect("recording");
    assert_eq!(record.header.version, 2);
    assert_eq!(record.header.ticks, 600);
    assert_eq!(record.body.events.len(), 3);
    assert_eq!(record.body.terrain.len(), 1, "identities deduplicated rather than per-query samples");
    let bytes = record.to_bytes().expect("encode");
    let decoded = Recording::from_bytes(&bytes, &trainer()).expect("decode");
    assert_eq!(decoded, record);
    assert_eq!(bits(&decoded.body.initial), bits(&record.body.initial));
    assert_eq!(decoded.to_bytes().expect("reencode"), bytes, "canonical bytes");
    assert_eq!(decoded.body.initial.friction[2].to_bits(), (-0.0_f64).to_bits());
    let (mut target, _) = engine(2000.0);
    let mut replay = target.begin_replay(decoded).expect("begin replay");
    assert!(matches!(replay.advance(&mut target, 600).expect("replay"), ReplayProgress::Complete(_)));
    assert_eq!(bits(&target.state), bits(&expected));
    assert_eq!(target.state.contact_mode, expected.contact_mode);
    assert!(target.paused);
}
#[test]
fn replay_waits_without_consuming_inputs_or_ticks_and_resumes() {
    let (mut source, _) = engine(1000.0);
    for _ in 0..20 {
        source.step().expect("step");
    }
    let record = source.recording().expect("record");
    let expected = source.state.clone();
    let (mut target, terrain) = engine(2000.0);
    let mut replay = target.begin_replay(record).expect("begin");
    terrain.set(false);
    let before = bits(&target.state);
    match replay.advance(&mut target, 20).expect("wait") {
        ReplayProgress::WaitingForTerrain { tick, missing } => {
            assert_eq!(tick, 0);
            assert_eq!(missing.len(), 1);
        }
        other => panic!("expected wait, got {other:?}"),
    }
    assert_eq!(replay.tick(), 0);
    assert_eq!(target.ticks(), 0);
    assert_eq!(before, bits(&target.state));
    terrain.set(true);
    assert!(matches!(replay.advance(&mut target, 20).expect("resume"), ReplayProgress::Complete(_)));
    assert_eq!(bits(&target.state), bits(&expected));
}
#[test]
fn known_parent_pauses_near_contact_but_cruise_continues_and_marks_recording() {
    let (mut low, terrain) = engine(20.0);
    terrain.set(false);
    let before = bits(&low.state);
    low.step().expect("pause");
    assert_eq!(bits(&low.state), before);
    assert!(low.paused);
    assert!(matches!(low.pause_reason, Some(PauseReason::TerrainUnavailable { .. })));
    let (mut high, terrain) = engine(1000.0);
    terrain.set(false);
    high.step().expect("continue cruise");
    assert!(!high.paused);
    assert_eq!(high.ticks(), 1);
    match high.recording().expect_err("cannot finalize placeholder terrain") {
        SimError::RecordingTerrainUnavailable { tick, tile_key } => {
            assert_eq!(tick, 0);
            assert_eq!(tile_key, "analytic-range-v1");
        }
        other => panic!("wrong typed reason: {other}"),
    }
}
#[test]
fn malformed_or_incompatible_recordings_do_not_replace_running_state() {
    let (mut source, _) = engine(1000.0);
    source.step().expect("step");
    let recording = source.recording().expect("record");
    let (mut target, _) = engine(2000.0);
    let before = bits(&target.state);
    let mut bad = recording.clone();
    bad.header.version = 1;
    assert!(target.begin_replay(bad).is_err());
    assert_eq!(before, bits(&target.state));
    let mut bad = recording.clone();
    bad.header.aircraft_digest = "0".repeat(64);
    assert!(target.begin_replay(bad).is_err());
    assert_eq!(before, bits(&target.state));
    let mut bad = recording.clone();
    bad.body.events[0].weather.qnh = f64::NAN;
    assert!(target.begin_replay(bad).is_err());
    assert_eq!(before, bits(&target.state));
    let mut bad = recording.clone();
    bad.body.events[0].tick = 1;
    assert!(target.begin_replay(bad).is_err());
    assert_eq!(before, bits(&target.state));
    let mut bytes = recording.to_bytes().expect("encode");
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    assert!(Recording::from_bytes(&bytes, &trainer()).is_err(), "checksum or type must reject corruption");
    let bytes = recording.to_bytes().expect("encode");
    for end in [0, 1, 20, bytes.len() / 2, bytes.len() - 1] {
        assert!(Recording::from_bytes(&bytes[..end], &trainer()).is_err(), "truncation {end}");
    }
    let mut bytes = bytes;
    bytes.push(0);
    assert!(Recording::from_bytes(&bytes, &trainer()).is_err(), "trailing bytes");
}
#[test]
fn outer_timestep_rejection_preserves_state() {
    let (mut engine, _) = engine(1000.0);
    let before = bits(&engine.state);
    assert!(engine.step_with_dt(1.0 / 60.0).is_err());
    assert_eq!(bits(&engine.state), before);
    assert_eq!(engine.ticks(), 0);
}

#[test]
fn changed_capture_inputs_cannot_claim_exact_replay() {
    let (mut source, _) = engine(1000.0);
    source.step().expect("step");
    source.environment.utc += 1000.0;
    assert!(source.recording().is_err());
    source.environment.utc -= 1000.0;
    source.environment.turbulence_seed += 1;
    assert!(source.recording().is_err());
    source.environment.turbulence_seed -= 1;
    source.aircraft.power += 1.0;
    assert!(source.recording().is_err());
    let before = bits(&source.state);
    source.environment.terrain = Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 1.0));
    assert!(source.step().is_err());
    assert_eq!(bits(&source.state), before, "terrain-service replacement rejects before advancing");
}

#[derive(Debug)]
struct DataTerrain {
    base: AnalyticTerrain,
    revision: u8,
    identified: bool,
}
impl TerrainSampler for DataTerrain {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let mut s = self.base.sample(lat, lon);
        s.height_msl += f64::from(self.revision);
        s.height_ellipsoid += f64::from(self.revision);
        s
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        true
    }
    fn geoid(&self, lat: f64, lon: f64) -> f64 {
        self.base.geoid(lat, lon)
    }
    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
        use sha2::{Digest, Sha256};
        if !self.identified {
            return None;
        }
        let mut hash = Sha256::new();
        hash.update(self.base.replay_identity(lat, lon)?);
        hash.update([self.revision]);
        Some(format!("{:x}", hash.finalize()))
    }
}
fn data_terrain(revision: u8, identified: bool) -> Arc<DataTerrain> {
    Arc::new(DataTerrain { base: AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0), revision, identified })
}
#[test]
fn replay_rejects_changed_raster_content_under_the_same_source_tuple() {
    let (mut source, _) = engine(1000.0);
    source.publish_terrain_snapshot(data_terrain(0, true));
    for _ in 0..10 {
        source.step().expect("step");
    }
    let record = source.recording().expect("record");
    let expected = source.state.clone();
    let (mut target, _) = engine(2000.0);
    let mut replay = target.begin_replay(record).expect("begin");
    target.publish_terrain_snapshot(data_terrain(1, true));
    let before = bits(&target.state);
    assert!(matches!(
        replay.advance(&mut target, 10).expect("wait"),
        ReplayProgress::WaitingForTerrain { tick: 0, .. }
    ));
    assert_eq!(before, bits(&target.state));
    assert_eq!(replay.tick(), 0);
    target.publish_terrain_snapshot(data_terrain(0, true));
    assert!(matches!(replay.advance(&mut target, 10).expect("resume"), ReplayProgress::Complete(_)));
    assert_eq!(bits(&target.state), bits(&expected));
}
#[test]
fn recording_requires_a_stable_complete_content_identity() {
    let (mut source, _) = engine(1000.0);
    source.publish_terrain_snapshot(data_terrain(0, false));
    source.step().expect("step");
    assert!(matches!(source.recording(), Err(SimError::RecordingTerrainUnidentified { tick: 0, .. })));
    let (mut source, _) = engine(1000.0);
    source.publish_terrain_snapshot(data_terrain(0, true));
    source.step().expect("step");
    source.publish_terrain_snapshot(data_terrain(1, true));
    source.step().expect("step");
    assert!(matches!(source.recording(), Err(SimError::RecordingTerrainChanged { tick: 1, .. })));
}
#[test]
fn physics_model_identifier_is_checked_before_replacing_state() {
    let (mut source, _) = engine(1000.0);
    source.step().expect("step");
    let mut record = source.recording().expect("record");
    record.header.physics_model.push_str("-different");
    let (mut target, _) = engine(2000.0);
    let before = bits(&target.state);
    assert!(target.begin_replay(record).is_err());
    assert_eq!(before, bits(&target.state));
}

/// A surface that also answers explicit contact materials: asphalt east of 75 W, concrete west.
#[derive(Debug)]
struct MaterialTerrain {
    base: Arc<DataTerrain>,
}
impl TerrainSampler for MaterialTerrain {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        self.base.sample(lat, lon)
    }
    fn ready(&self, lat: f64, lon: f64) -> bool {
        self.base.ready(lat, lon)
    }
    fn geoid(&self, lat: f64, lon: f64) -> f64 {
        self.base.geoid(lat, lon)
    }
    fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
        self.base.replay_identity(lat, lon)
    }
    fn contact_material(&self, _lat: f64, lon: f64) -> Option<ContactMaterialSample> {
        Some(ContactMaterialSample {
            material: if lon < -75.0 * DEG { GroundMaterial::Concrete } else { GroundMaterial::Asphalt },
            inferred: false,
            content_identity: "ab".repeat(32),
        })
    }
}
/// The live adapter's step 1 (docs/design/m7-live-adapter.md): the engine's capture forwards
/// contact materials and logs them, and a recording refuses them until v4. A flight that asks
/// for none records as before.
#[test]
fn the_capture_forwards_contact_materials_and_refuses_them_before_v4() {
    let (mut source, _) = engine(1000.0);
    source.publish_terrain_snapshot(Arc::new(MaterialTerrain { base: data_terrain(0, true) }));
    source.step().expect("step");
    let plain = source.recording().expect("no material was asked for");
    assert!(plain.body.materials.is_empty());
    let body = serde_json::to_value(&plain.body).expect("body");
    assert!(body.get("materials").is_none(), "v2 and v3 bodies omit the list");
    let terrain = source.environment.terrain.clone();
    for lon in [-74.9, -74.95, -75.1] {
        let answer = terrain.contact_material(40.0 * DEG, lon * DEG).expect("forwarded");
        let expected = if lon < -75.0 { GroundMaterial::Concrete } else { GroundMaterial::Asphalt };
        assert_eq!(answer.material, expected);
    }
    match source.recording() {
        Err(SimError::InvalidRecording(reason)) => {
            assert_eq!(reason, "contact materials require recording v4")
        }
        other => panic!("{other:?}"),
    }
}
/// An explicit material without a complete identity can't promise exact replay.
#[test]
fn an_unidentified_contact_material_fails_the_recording() {
    #[derive(Debug)]
    struct Unidentified(MaterialTerrain);
    impl TerrainSampler for Unidentified {
        fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
            self.0.sample(lat, lon)
        }
        fn ready(&self, lat: f64, lon: f64) -> bool {
            self.0.ready(lat, lon)
        }
        fn geoid(&self, lat: f64, lon: f64) -> f64 {
            self.0.geoid(lat, lon)
        }
        fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
            self.0.replay_identity(lat, lon)
        }
        fn contact_material(&self, lat: f64, lon: f64) -> Option<ContactMaterialSample> {
            self.0
                .contact_material(lat, lon)
                .map(|m| ContactMaterialSample { content_identity: String::new(), ..m })
        }
    }
    let (mut source, _) = engine(1000.0);
    source.publish_terrain_snapshot(Arc::new(Unidentified(MaterialTerrain { base: data_terrain(0, true) })));
    source.step().expect("step");
    source.environment.terrain.contact_material(40.0 * DEG, -75.0 * DEG).expect("forwarded");
    assert!(matches!(source.recording(), Err(SimError::RecordingTerrainUnidentified { tick: 1, .. })));
}
