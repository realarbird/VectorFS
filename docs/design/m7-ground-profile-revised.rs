// Authored Trainer 180 estimates for the M7 candidate. See m7-profile-revision.md.
// These are original engineering estimates, not measured manufacturer parameters.
use vfs_core::{flight_model::*, math::DEG};

pub fn ground_profile() -> GroundHandlingDefinition {
    let roughness = |height_rms_m| Some(SurfaceRoughnessDefinition {
        height_rms_m,
        minimum_wavelength_m: 0.35,
        maximum_wavelength_m: 2.0,
        maximum_height_sigmas: 3.0,
        maximum_gradient: 0.04,
    });
    GroundHandlingDefinition {
        surfaces: vec![
            GroundSurfaceDefinition {
                material: GroundMaterial::Asphalt,
                static_friction_override: None,
                kinetic_friction_ratio: 0.85,
                rolling_resistance_coefficient: 0.018,
                roughness: roughness(0.0015),
            },
            GroundSurfaceDefinition {
                material: GroundMaterial::Concrete,
                static_friction_override: Some(0.8),
                kinetic_friction_ratio: 0.85,
                rolling_resistance_coefficient: 0.018,
                roughness: roughness(0.002),
            },
            GroundSurfaceDefinition {
                material: GroundMaterial::Grass,
                static_friction_override: None,
                kinetic_friction_ratio: 0.85,
                rolling_resistance_coefficient: 0.04,
                roughness: roughness(0.003),
            },
            GroundSurfaceDefinition {
                material: GroundMaterial::Dirt,
                static_friction_override: Some(0.5),
                kinetic_friction_ratio: 0.85,
                rolling_resistance_coefficient: 0.035,
                roughness: roughness(0.0035),
            },
            GroundSurfaceDefinition {
                material: GroundMaterial::Water,
                static_friction_override: None,
                kinetic_friction_ratio: 0.85,
                rolling_resistance_coefficient: 0.018,
                roughness: None,
            },
        ],
        brake_static_multiplier: 1.4,
        tire_recapture_speed_mps: 0.02,
        brake_recapture_speed_rad_s: 0.1,
        slip_ratio_reference_speed_mps: 0.5,
        rolling_reference_speed_mps: 0.2,
        steering: Some(NoseSteeringDefinition {
            gear_id: "nose".to_owned(),
            linkage_limit_rad: 10.0 * DEG,
            linkage_rate_rad_s: 60.0 * DEG,
            caster_limit_rad: 30.0 * DEG,
            trail_m: 0.08,
            // Assembled steering inertia: fork 0.06, wheel transverse 0.21, offset 0.0512.
            inertia_kg_m2: 0.3212,
            linkage_stiffness_nm_per_rad: 578.61328125,
            linkage_torque_limit_nm: 20.0,
            damping_nm_s_per_rad: 12.0,
        }),
    }
}
