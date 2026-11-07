
use std::sync::Arc;
use vfs_core::{fdlibm::oracle as fd,geodesy::*,math::*,systems::*,types::*};
use vfs_sim::{aerodynamics::evaluate_forces,aircraft::trainer_with_systems,engine::SimulationEngine,terrain::AnalyticTerrain,trim::{InitialCondition,create_state_with_systems}};
fn wheel(s:&SimulationState,c:&Controls,env:&EnvironmentSnapshot,a:&AircraftDefinition,i:usize)->(f64,f64,f64,f64,f64) {
 let f=evaluate_forces(s,c,env,a).unwrap();let g=&a.gear[i];let r=sub(g.position,f.cg);
 let point=add(s.position,rotate(s.attitude,r));let geo=from_ecef(point);let sample=env.terrain.sample(geo.lat,geo.lon);let normal=unit(sample.normal);
 let omega=sub(s.omega,unrotate(s.attitude,EARTH_RATE));let pv=add(s.velocity,rotate(s.attitude,cross(omega,r)));
 let steer=if g.steering{s.surfaces[2]*0.75}else{0.0};let forward=rotate(s.attitude,[fd::cos(steer),fd::sin(steer),0.0]);let tangent=unit(sub(forward,scale(normal,dot(forward,normal))));let right=unit(cross(tangent,normal));
 let (vl,vs)=(dot(pv,tangent),dot(pv,right));let slip=vl-s.wheels[i]*g.radius;let load=f.gear_loads[i];let limit=max(1.0,sample.friction*load);
 let zdot=slip-fd::fabs(slip)*180000.0*s.friction[i]/limit;
 let fx_raw=-180000.0*s.friction[i]-100.0*zdot-20.0*slip-load*0.018*fd::tanh(vl/0.2);
 let fy_raw=-load*sample.friction*fd::tanh(vs/0.25);let fac=min(1.0,limit/max(1.0,hypot(&[fx_raw,fy_raw])));let fx=fx_raw*fac;
 let drive=-fx*g.radius-0.02*s.wheels[i];let speed=s.wheels[i]/0.5;let capacity=g.brake_torque*(1.0+0.4*fd::exp(-(speed*speed)));
 let reaction=clamp(drive+g.wheel_inertia*s.wheels[i]/(1.0/480.0),-capacity,capacity);
 let acceleration=(drive-reaction)/g.wheel_inertia;
 assert!((acceleration-f.wheel_derivatives[i]).abs()<1e-8,"audit uses current wheel law");
 (drive,capacity,fx,slip,load)
}
#[test]
fn trace_step_and_slow_ramp_through_the_static_brake_transition(){
 for name in ["step","ramp5"] {
  let a=trainer_with_systems();let env=EnvironmentSnapshot{terrain:Arc::new(AnalyticTerrain::new(40.0*DEG,-75.0*DEG,0.0)),weather:Weather::default(),utc:1793545200000.0,turbulence_seed:172};
  let ic=InitialCondition{lat:40.0*DEG,lon:-75.0*DEG,altitude_msl:1.38,airspeed:0.0,..Default::default()};let(s,mut c)=create_state_with_systems(&a,&env,&ic,0.0,SystemsInitialCondition::Running).unwrap();c.systems.as_mut().unwrap().parking_brake=true;
  let mut e=SimulationEngine::from_state(env,s,c,a).unwrap();e.paused=false;for _ in 0..1200{e.step().unwrap();assert!(!e.state.crashed);}
  let start=e.state.position;let start_time=e.state.time;let mut first=[false;3];let mut max_drive=[0.0f64;3];let mut max_spin=[0.0f64;3];
  for tick in 0..3600 {
   e.controls.throttle=if name=="step"{1.0}else{(tick as f64/600.0).min(1.0)};
   for i in 1..3 {
    let (drive,capacity,fx,slip,load)=wheel(&e.state,&e.controls,&e.environment,&e.aircraft,i);
    max_drive[i]=max_drive[i].max(drive);max_spin[i]=max_spin[i].max(e.state.wheels[i].abs());
    if !first[i]&&drive>capacity+1e-4 {
     first[i]=true;
     println!("{{\"case\":\"{name}\",\"event\":\"first_saturated_drive\",\"wheel\":{},\"time_s\":{},\"drive_nm\":{drive},\"capacity_nm\":{capacity},\"static_nm\":{},\"omega_rad_s\":{},\"fx_n\":{fx},\"elastic_fx_n\":{},\"slip_mps\":{slip},\"normal_n\":{load},\"rpm\":{}}}",i,e.state.time-start_time,1.4*e.aircraft.gear[i].brake_torque,e.state.wheels[i],-180000.0*e.state.friction[i],e.state.rpm);
    }
   }
   e.step().unwrap();assert!(!e.state.crashed);
  }
  println!("{{\"case\":\"{name}\",\"event\":\"summary\",\"distance_m\":{},\"speed_mps\":{},\"max_drive_nm\":{:?},\"max_omega_rad_s\":{:?},\"final_omega_rad_s\":{:?}}}",norm(sub(e.state.position,start)),e.snapshot().unwrap().sensors.ground_speed,max_drive,max_spin,e.state.wheels);
 }
}
