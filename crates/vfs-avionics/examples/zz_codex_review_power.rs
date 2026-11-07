use std::sync::Arc;
use vello::{Scene,kurbo::Rect};
use vfs_avionics::{AvionicsFonts,AvionicsState,InstrumentReadings,NavRunway,radio_stack::draw_annunciator};
use vfs_core::{math::DEG,types::{EnvironmentSnapshot,Weather}};
use vfs_sim::{aircraft::trainer_with_systems,engine::SimulationEngine,terrain::AnalyticTerrain,trim::InitialCondition};
fn main()->anyhow::Result<()> {
    let env=EnvironmentSnapshot { terrain:Arc::new(AnalyticTerrain::new(40.0*DEG,-75.0*DEG,0.0)),weather:Weather::default(),utc:1793545200000.0,turbulence_seed:172 };
    let ic=InitialCondition {lat:40.0*DEG,lon:-75.0*DEG,altitude_msl:1000.0,airspeed:50.0,..Default::default()};
    let mut engine=SimulationEngine::new(env,&ic,trainer_with_systems())?;
    let mut state=engine.state.clone();
    let mut controls=engine.controls;
    controls.systems.as_mut().unwrap().electrical.master_battery=false;
    state.systems.as_mut().unwrap().engine.oil_pressure_pa=0.0;
    engine.reset(state,controls)?;
    engine.paused=false;
    let snap=engine.step()?;
    let physical=snap.systems.as_ref().unwrap();
    assert!(physical.electrical.alternator_online && physical.electrical.main_bus_v>27.0);
    assert!(physical.electrical.circuits.unwrap().annunciators_powered && physical.annunciators.low_oil_pressure);
    let (mut av,mut readings)=(AvionicsState::default(),InstrumentReadings::default());
    readings.update(&snap,&mut av,&NavRunway::default(),0.0);
    assert!(!av.master_bat && av.master_alt && readings.low_oil_press);
    let mut fonts=AvionicsFonts::new();
    let mut draw=|av:&AvionicsState,r:&InstrumentReadings| {
        let mut s=Scene::new();draw_annunciator(&mut s,&mut fonts,Rect::new(0.0,0.0,1200.0,160.0),r,av);s.encoding().draw_data.clone()
    };
    let actual=draw(&av,&readings);
    let mut dead=readings.clone();dead.bus_volts=0.0;
    let dead_scene=draw(&av,&dead);
    let mut battery_on=av.clone();battery_on.master_bat=true;
    let on_scene=draw(&battery_on,&readings);
    assert_ne!(on_scene,dead_scene,"probe distinguishes illuminated versus unpowered oil warning");
    eprintln!("ALT-only: {:.3} V, ALT online {}, battery command {}, physical annunciator power {}, oil warning {}; rendered scene equals dead bus: {}",physical.electrical.main_bus_v,physical.electrical.alternator_online,av.master_bat,physical.electrical.circuits.unwrap().annunciators_powered,readings.low_oil_press,actual==dead_scene);
    assert!(actual!=dead_scene,"a physically powered oil warning must differ from the dead-bus strip");
    Ok(())
}
