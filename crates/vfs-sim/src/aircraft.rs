//! Original Trainer 180 definition, generated from the frozen TypeScript source.
use crate::types::*;
use std::{collections::BTreeMap, sync::LazyLock};
pub static TRAINER: LazyLock<AircraftDefinition> = LazyLock::new(|| {
    AircraftDefinition{flight_model:None,systems:None,id:"vfs-trainer-180".to_owned(),name:"Trainer 180".to_owned(),version:1,empty_mass:762.0,payload_mass:251.0,fuel_capacity:144.0,fuel_position:[-0.12,0.0,0.15],empty_inertia:[1250.0,0.0,-85.0,0.0,1850.0,0.0,-85.0,0.0,2650.0],wing_area:16.17,wing_span:11.0,chord:1.49,power:134226.0,engine_loss:EngineLoss{induction_exponent:0.94,pumping_fraction:0.1,rpm_efficiency_loss:70.0},prop_diameter:1.93,prop_inertia:1.8,surfaces:vec![AeroSurface{id:"left-wing".to_owned(),position:[0.12,-2.65,-0.75],area:8.085,span:11.0,chord:1.49,incidence:0.03490658503988659,lift_slope:4.65,zero_lift:0.12,cl_max:1.55,cd0:0.016,efficiency:0.82,kind:SurfaceKind::Wing,side:-1.0},AeroSurface{id:"right-wing".to_owned(),position:[0.12,2.65,-0.75],area:8.085,span:11.0,chord:1.49,incidence:0.03490658503988659,lift_slope:4.65,zero_lift:0.12,cl_max:1.55,cd0:0.016,efficiency:0.82,kind:SurfaceKind::Wing,side:1.0},AeroSurface{id:"horizontal-tail".to_owned(),position:[-4.25,0.0,0.05],area:3.6,span:3.4,chord:1.05,incidence:-0.026179938779914945,lift_slope:4.0,zero_lift:0.0,cl_max:1.2,cd0:0.012,efficiency:0.8,kind:SurfaceKind::Tail,side:0.0},AeroSurface{id:"vertical-tail".to_owned(),position:[-4.0,0.0,-0.8],area:1.8,span:1.8,chord:1.0,incidence:0.0,lift_slope:2.9,zero_lift:0.0,cl_max:1.1,cd0:0.012,efficiency:0.75,kind:SurfaceKind::Fin,side:0.0}],gear:vec![GearDefinition{id:"nose".to_owned(),position:[1.4,0.0,1.02],radius:0.23,stiffness:75000.0,damping:6000.0,max_travel:0.22,steering:true,wheel_inertia:0.4,brake_torque:0.0},GearDefinition{id:"left-main".to_owned(),position:[-0.25,-1.22,1.08],radius:0.3,stiffness:100000.0,damping:7000.0,max_travel:0.25,steering:false,wheel_inertia:0.8,brake_torque:230.0},GearDefinition{id:"right-main".to_owned(),position:[-0.25,1.22,1.08],radius:0.3,stiffness:100000.0,damping:7000.0,max_travel:0.25,steering:false,wheel_inertia:0.8,brake_torque:230.0}],v_speeds:VSpeeds{stall_clean:27.265555555555558,stall_landing:24.693333333333335,rotate:28.294444444444448,best_climb:38.06888888888889,approach:33.43888888888889,never_exceed:83.85444444444445,flaps_max:43.72777777777778},limits:ControlLimits{elevator:0.4363323129985824,aileron:0.3490658503988659,rudder:0.4363323129985824,trim:0.13962634015954636,flaps:0.5235987755982988},provenance:BTreeMap::from([("dimensions".to_owned(),Provenance{source:"https://cessna.txtav.com/en/piston/cessna-skyhawk".to_owned(),method:"Published class dimensions and mass/power targets, rounded; original trainer geometry.".to_owned(),status:ProvenanceStatus::Published}),("aerodynamics".to_owned(),Provenance{source:"https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/".to_owned(),method:"Original finite-wing component build-up, induced drag and authored post-stall polar; coefficients are engineering estimates.".to_owned(),status:ProvenanceStatus::Estimated}),("inertia".to_owned(),Provenance{source:"Original VectorFS mass distribution".to_owned(),method:"Positive-definite engineering estimate including xz product; point-mass fuel and payload build-up.".to_owned(),status:ProvenanceStatus::Estimated}),("gear".to_owned(),Provenance{source:"Original VectorFS suspension model".to_owned(),method:"Sprung load and damping estimates; dry asphalt friction and bristle tire model.".to_owned(),status:ProvenanceStatus::Estimated}),("propulsion".to_owned(),Provenance{source:"Original VectorFS propeller fit".to_owned(),method:"Dimensionless fixed-pitch Ct/Cq versus advance ratio; torque/RPM engine fit. Not manufacturer engine or propeller data.".to_owned(),status:ProvenanceStatus::Estimated})])}
});
pub fn trainer() -> AircraftDefinition {
    TRAINER.clone()
}
/// Opt-in Stage A installation; the legacy factory and its digest remain unchanged.
pub fn trainer_with_systems() -> AircraftDefinition {
    let mut aircraft = trainer();
    aircraft.systems = Some(crate::systems::trainer_definition());
    aircraft
}
/// M7's one installation (adapter step 4, docs/design/m7-adapter-step4.md, item 2): the systems
/// trainer with the frozen ground profile as its ground definition, model
/// `vectorfs-native-m7-ground-v1` at revision 1. The engine admits it by identity; neither
/// factory above changes.
pub fn trainer_m7_ground() -> AircraftDefinition {
    use vfs_core::flight_model::{FLIGHT_MODEL_SCHEMA_VERSION, FlightModelDefinition};
    AircraftDefinition {
        flight_model: Some(FlightModelDefinition {
            schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
            model_id: crate::ground::live::MODEL_ID.to_owned(),
            revision: 1,
            ground: Some(crate::ground::profile::ground_profile()),
            wind: None,
            strips: None,
            provenance: Default::default(),
        }),
        ..trainer_with_systems()
    }
}
/// M7's ground+wind installation (slice 3 step 7a, docs/design/m7-wind-admission.md, section 2.2):
/// `trainer_m7_ground()` with the frozen atmospheric disturbance profile as `flight_model.wind`,
/// model `vectorfs-native-m7-ground-wind-v1` at revision 1. Neither factory above changes.
pub fn trainer_m7_ground_wind() -> AircraftDefinition {
    use vfs_core::flight_model::{FLIGHT_MODEL_SCHEMA_VERSION, FlightModelDefinition};
    AircraftDefinition {
        flight_model: Some(FlightModelDefinition {
            schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
            model_id: crate::wind::field::GROUND_WIND_MODEL_ID.to_owned(),
            revision: 1,
            ground: Some(crate::ground::profile::ground_profile()),
            wind: Some(crate::wind::profile::wind_profile()),
            strips: None,
            provenance: crate::wind::profile::wind_provenance(),
        }),
        ..trainer_with_systems()
    }
}
