
use std::sync::Arc;
use vfs_core::{math::*, geodesy::*, systems::*, types::*};
use vfs_sim::{aircraft::trainer_with_systems, engine::SimulationEngine, terrain::AnalyticTerrain, trim::{InitialCondition,create_state_with_systems}, aerodynamics::evaluate_forces};
#[test]
fn measure_parked_thrust_and_brake_capacity() {
    for (name, throttle, brake_scale) in [("idle",0.0,1.0),("runup",0.6,1.0),("full",1.0,1.0),("full_double_brake",1.0,2.0)] {
        let mut a=trainer_with_systems();
        for g in &mut a.gear { g.brake_torque*=brake_scale; }
        let env=EnvironmentSnapshot {terrain:Arc::new(AnalyticTerrain::new(40.0*DEG,-75.0*DEG,0.0)),weather:Weather::default(),utc:1793545200000.0,turbulence_seed:172};
        let ic=InitialCondition {lat:40.0*DEG,lon:-75.0*DEG,altitude_msl:1.38,airspeed:0.0,..Default::default()};
        let (s,mut c)=create_state_with_systems(&a,&env,&ic,0.0,SystemsInitialCondition::Running).unwrap();
        c.throttle=0.0;
        c.systems.as_mut().unwrap().parking_brake=true;
        let mut e=SimulationEngine::from_state(env,s,c,a).unwrap();
        e.paused=false;
        for _ in 0..1200 { e.step().unwrap(); assert!(!e.state.crashed); }
        let start=e.state.position;
        e.controls.throttle=throttle;
        let mut max_speed: f64=0.0;
        for tick in 0..3600 {
            let snap=e.step().unwrap(); assert!(!e.state.crashed);
            max_speed=max_speed.max(snap.sensors.ground_speed);
            if tick==3599 {
                let f=evaluate_forces(&e.state,&e.controls,&e.environment,&e.aircraft).unwrap();
                let brake_capacity: f64=e.aircraft.gear.iter().filter(|g| !g.steering).map(|g|g.brake_torque*1.4/g.radius).sum();
                let dynamic_brake_capacity: f64=e.aircraft.gear.iter().filter(|g| !g.steering).map(|g|g.brake_torque/g.radius).sum();
                let main_tyre_limit=0.8*(f.gear_loads[1]+f.gear_loads[2]);
                let north=ned_basis(ic.lat,ic.lon)[0];
                println!("{{\"case\":\"{name}\",\"duration_s\":30,\"north_displacement_m\":{},\"displacement_m\":{},\"speed_mps\":{},\"max_speed_mps\":{},\"thrust_n\":{},\"static_brake_capacity_n\":{},\"dynamic_brake_capacity_n\":{},\"main_tyre_limit_n\":{},\"rpm\":{},\"wheel_rad_s\":{:?},\"body_force_n\":{:?}}}",dot(sub(e.state.position,start),north),norm(sub(e.state.position,start)),snap.sensors.ground_speed,max_speed,f.thrust,brake_capacity,dynamic_brake_capacity,main_tyre_limit,e.state.rpm,e.state.wheels,f.force);
            }
        }
    }
}
