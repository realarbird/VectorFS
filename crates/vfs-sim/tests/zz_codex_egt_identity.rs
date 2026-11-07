
use std::{sync::Arc,path::PathBuf};
use vfs_core::{math::DEG,systems::*,types::*};
use vfs_sim::{aircraft::trainer_with_systems,engine::SimulationEngine,recording::Recording,terrain::AnalyticTerrain,trim::{InitialCondition,create_state_with_systems}};
#[test]
fn replay_thermal_model_identity() {
    let dir=PathBuf::from("/Volumes/VectorFS/review-m3-egt-identity");
    let generate=std::env::var("VFS_EGT_REVIEW_MODE").as_deref()==Ok("before");
    let a=if generate {trainer_with_systems()} else {serde_json::from_slice::<AircraftDefinition>(&std::fs::read(dir.join("aircraft.json")).unwrap()).unwrap()};
    let env=EnvironmentSnapshot {terrain:Arc::new(AnalyticTerrain::new(40.0*DEG,-75.0*DEG,0.0)),weather:Weather::default(),utc:1793545200000.0,turbulence_seed:172};
    let ic=InitialCondition {lat:40.0*DEG,lon:-75.0*DEG,altitude_msl:1000.0,airspeed:50.0,..Default::default()};
    let (s,mut c)=create_state_with_systems(&a,&env,&ic,0.04,SystemsInitialCondition::Running).unwrap();
    c.throttle=0.6;
    let mut e=SimulationEngine::from_state(env,s,c,a.clone()).unwrap();
    if generate {
        e.paused=false;
        for _ in 0..120 {e.step().unwrap();}
        let r=e.recording().unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("aircraft.json"),serde_json::to_vec(&a).unwrap()).unwrap();
        std::fs::write(dir.join("recording.vfs"),r.to_bytes().unwrap()).unwrap();
        std::fs::write(dir.join("expected-state.json"),serde_json::to_vec(&e.state).unwrap()).unwrap();
        println!("BEFORE model={} egt_k={:.17}",r.header.physics_model,e.state.systems.as_ref().unwrap().engine.egt_k);
    } else {
        let old:SimulationState=serde_json::from_slice(&std::fs::read(dir.join("expected-state.json")).unwrap()).unwrap();
        let r=Recording::from_bytes(&std::fs::read(dir.join("recording.vfs")).unwrap(),&a).unwrap();
        println!("AFTER accepted recording model={}",r.header.physics_model);
        let mut replay=e.begin_replay(r).unwrap();
        replay.advance(&mut e,120).unwrap();
        let before=old.systems.as_ref().unwrap().engine.egt_k;
        let after=e.state.systems.as_ref().unwrap().engine.egt_k;
        println!("AFTER egt_k={after:.17} old_egt_k={before:.17} delta_k={:.17}",after-before);
        assert_eq!(e.state,old,"an accepted recording must reproduce the state its physics model produced");
    }
}
