#[allow(dead_code)]
#[path="../src/sun.rs"]
mod sun;
#[allow(dead_code)]
#[path="../src/cockpit.rs"]
mod cockpit;
use std::sync::Arc;
use vfs_core::{math::DEG,types::{EnvironmentSnapshot,Weather}};
use vfs_input::Input;
use vfs_model::InteractionMap;
use vfs_sim::{aircraft::trainer_with_systems,engine::{SimulationEngine,ReplayProgress},terrain::AnalyticTerrain,trim::InitialCondition};
fn main()->anyhow::Result<()> {
    let env=EnvironmentSnapshot {terrain:Arc::new(AnalyticTerrain::new(40.0*DEG,-75.0*DEG,0.0)),weather:Weather::default(),utc:1793545200000.0,turbulence_seed:172};
    let ic=InitialCondition {lat:40.0*DEG,lon:-75.0*DEG,altitude_msl:1000.0,airspeed:50.0,..Default::default()};
    let aircraft=trainer_with_systems();
    let mut e=SimulationEngine::new(env.clone(),&ic,aircraft.clone())?;
    let mut c=e.controls;c.systems=None;e.set_controls(c)?;e.paused=false;e.step()?;
    let recording=e.recording()?;
    assert_eq!(recording.header.version,3);
    let mut target=SimulationEngine::new(env,&ic,aircraft.clone())?;
    let mut replay=target.begin_replay(recording)?;
    assert!(matches!(replay.advance(&mut target,1)?,ReplayProgress::Complete(_)));
    let snap=target.snapshot()?;
    assert!(snap.controls.systems.is_none());
    let canonical=snap.systems.as_ref().unwrap().controls;
    let mut input=Input::default();input.set_base(target.controls);
    let map=InteractionMap::trainer180();let key=&map.nodes["switch_ignition_key"];
    let grip=cockpit::Grip::take(key,&mut input,(0.0,0.0),aircraft.systems.as_ref());
    let description=cockpit::describe(key,&snap.controls,&aircraft);
    eprintln!("Valid v3 replay: raw controls.systems None, resolved magnetos {:?}, key grip available {}, tooltip {:?}",canonical.engine.magnetos,grip.is_some(),description);
    assert!(grip.is_some(),"an installed, running system must remain controllable after a valid replay handoff");
    Ok(())
}
