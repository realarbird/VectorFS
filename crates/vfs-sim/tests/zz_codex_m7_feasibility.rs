
use std::sync::Arc;
use vfs_core::{geodesy::*,math::*,systems::*,types::*};
use vfs_sim::{aerodynamics::evaluate_forces,aircraft::trainer_with_systems,engine::SimulationEngine,terrain::AnalyticTerrain,trim::{InitialCondition,create_state_with_systems}};

fn solve(s:&SimulationState,c:&Controls,env:&EnvironmentSnapshot,a:&AircraftDefinition) -> (Vec3,Vec3,Vec3,[Vec3;3],f64) {
    let f=evaluate_forces(s,c,env,a).unwrap();
    let geo=from_ecef(s.position);
    let up=env.terrain.sample(geo.lat,geo.lon).normal;
    let body_x=rotate(s.attitude,[1.0,0.0,0.0]);
    let t=unit(sub(body_x,scale(up,dot(body_x,up))));
    let side=unit(cross(up,t));
    let project=|v:Vec3| [dot(v,t),dot(v,side),dot(v,up)];
    let r:[Vec3;3]=std::array::from_fn(|i|project(rotate(s.attitude,sub(a.gear[i].position,f.cg))));
    let mut force=project(add(rotate(s.attitude,f.force),scale(ned_basis(geo.lat,geo.lon)[2],f.mass*normal_gravity(geo.lat,geo.altitude))));
    let mut moment=project(rotate(s.attitude,sub(f.moment,cross(s.omega,mat_vec(f.inertia,s.omega)))));
    // At rest the current tyre forces are zero; remove the current normal reactions.
    for i in 0..3 {
        force=sub(force,[0.0,0.0,f.gear_loads[i]]);
        moment=sub(moment,cross(r[i],[0.0,0.0,f.gear_loads[i]]));
    }
    let fx=[0.0,-force[0]*0.5,-force[0]*0.5];
    let xm=(r[1][0]+r[2][0])*0.5;
    let yaw_fx=-r[1][1]*fx[1]-r[2][1]*fx[2];
    let total_fy=-force[1];
    let nose_fy=(-moment[2]-yaw_fx-xm*total_fy)/(r[0][0]-xm);
    let fy=[nose_fy,(total_fy-nose_fy)*0.5,(total_fy-nose_fy)*0.5];
    let tire_m=std::array::from_fn::<_,3,_>(|i|cross(r[i],[fx[i],fy[i],0.0])).into_iter().fold([0.0;3],add);
    let matrix=[1.0,1.0,1.0,r[0][1],r[1][1],r[2][1],-r[0][0],-r[1][0],-r[2][0]];
    let loads=mat_vec(inverse(matrix).unwrap(),[-force[2],-moment[0]-tire_m[0],-moment[1]-tire_m[1]]);
    let residual_f=std::array::from_fn::<_,3,_>(|i|[fx[i],fy[i],loads[i]]).into_iter().fold(force,add);
    let residual_m=std::array::from_fn::<_,3,_>(|i|cross(r[i],[fx[i],fy[i],loads[i]])).into_iter().fold(moment,add);
    println!("BALANCE force_n={residual_f:?} moment_nm={residual_m:?}");
    assert!(norm(residual_f)<1e-7 && norm(residual_m)<1e-7);
    (loads,fx,fy,r,f.thrust)
}

#[test]
fn static_full_power_contact_wrench_is_feasible_without_more_brake_torque() {
    let a=trainer_with_systems();
    let env=EnvironmentSnapshot{terrain:Arc::new(AnalyticTerrain::new(40.0*DEG,-75.0*DEG,0.0)),weather:Weather::default(),utc:1793545200000.0,turbulence_seed:172};
    let ic=InitialCondition{lat:40.0*DEG,lon:-75.0*DEG,altitude_msl:1.38,airspeed:0.0,..Default::default()};
    let (s,mut c)=create_state_with_systems(&a,&env,&ic,0.0,SystemsInitialCondition::Running).unwrap();
    c.systems.as_mut().unwrap().parking_brake=true;
    let mut e=SimulationEngine::from_state(env,s,c,a).unwrap();
    e.paused=false;
    for _ in 0..1200{e.step().unwrap();assert!(!e.state.crashed);}
    e.controls.throttle=1.0;
    let mut s=e.state.clone();
    s.velocity=[0.0;3];s.wheels=[0.0;3];s.friction=[0.0;3];s.rpm=2347.2;
    s.omega=unrotate(s.attitude,EARTH_RATE);
    // Iterate only the diagnostic support pose, not the production contact code.
    // Normal geometry at the three wheel centres determines heave/roll/pitch correction.
    for iteration in 0..8 {
        let (mut lo,mut hi)=(1800.0,2700.0);
        for _ in 0..64 {
            s.rpm=(lo+hi)*0.5;
            let f=evaluate_forces(&s,&e.controls,&e.environment,&e.aircraft).unwrap();
            if f.rpm_derivative>0.0 {lo=s.rpm;} else {hi=s.rpm;}
        }
        assert!(evaluate_forces(&s,&e.controls,&e.environment,&e.aircraft).unwrap().rpm_derivative.abs()<1e-8);
        println!("STATIC_RPM {}",s.rpm);
        let (loads,fx,fy,r,thrust)=solve(&s,&e.controls,&e.environment,&e.aircraft);
        let f=evaluate_forces(&s,&e.controls,&e.environment,&e.aircraft).unwrap();
        let depth_delta=std::array::from_fn(|i|(loads[i]-f.gear_loads[i])/e.aircraft.gear[i].stiffness);
        let matrix=[-1.0,-r[0][1],r[0][0],-1.0,-r[1][1],r[1][0],-1.0,-r[2][1],r[2][0]];
        let delta=mat_vec(inverse(matrix).unwrap(),depth_delta);
        println!("ITERATION {iteration} loads_n={loads:?} actual_n={:?} correction_m_rad={delta:?}",f.gear_loads);
        if iteration==7 {
            assert!(hypot(&depth_delta)<1e-5,"normal support pose converges");
            for i in 0..3 {
                let g=&e.aircraft.gear[i];
                let demand=hypot(&[fx[i],fy[i]]);
                assert!(loads[i]>0.0 && loads[i]/g.stiffness<g.max_travel);
                assert!(demand<0.8*loads[i]);
                if !g.steering {assert!(fx[i].abs()*g.radius<1.4*g.brake_torque);}
                println!("{{\"wheel\":\"{}\",\"normal_n\":{},\"fx_n\":{},\"fy_n\":{},\"tire_demand_n\":{},\"tire_limit_n\":{},\"brake_demand_nm\":{},\"static_brake_limit_nm\":{},\"dynamic_brake_limit_nm\":{},\"compression_m\":{},\"thrust_n\":{}}}",g.id,loads[i],fx[i],fy[i],demand,0.8*loads[i],fx[i].abs()*g.radius,1.4*g.brake_torque,g.brake_torque,loads[i]/g.stiffness,thrust);
            }
        }
        let geo=from_ecef(s.position);
        let up=e.environment.terrain.sample(geo.lat,geo.lon).normal;
        let bx=rotate(s.attitude,[1.0,0.0,0.0]);
        let t=unit(sub(bx,scale(up,dot(bx,up))));
        let side=unit(cross(up,t));
        // (forward,left,up) is right-handed; rotate about its ECEF axes explicitly.
        let rotation=add(scale(t,delta[1]),scale(side,delta[2]));
        let angle=norm(rotation);
        let q=if angle<1e-15 {[1.0,0.0,0.0,0.0]} else {
            let axis=scale(rotation,1.0/angle);
            let (sn,cs)=(vfs_core::fdlibm::oracle::sin(angle*0.5),vfs_core::fdlibm::oracle::cos(angle*0.5));
            [cs,axis[0]*sn,axis[1]*sn,axis[2]*sn]
        };
        s.position=add(s.position,scale(up,delta[0]));
        s.attitude=qnormalize(qmul(q,s.attitude)).unwrap();
        s.omega=unrotate(s.attitude,EARTH_RATE);
    }
}
