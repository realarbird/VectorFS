// Frozen Trainer 180 wind disturbance profile for M7 Slice 3 (Step 1).
// See docs/design/m7-wind-profile.md and docs/design/m7-atmospheric-disturbances.md.
//
// Published MIL-F-8785C (1980) continuous Dryden constants and Figure 7 high-altitude
// exceedance rows (digitized from MIL-F-8785C Fig. 7 via JSBSim FGWinds.cpp, converted via
// exact 0.3048 m/ft and 1852/3600 m/s per kt), paired with authored engineering estimates for
// convection floor, ridge lift, and thermals.
use std::collections::BTreeMap;
use vfs_core::{
    flight_model::*,
    math::DEG,
    types::{Provenance, ProvenanceStatus},
};

const FT_TO_M: f64 = 0.3048;
const KT_TO_MPS: f64 = 1852.0 / 3600.0;

/// MIL-F-8785C Figure 7 (p. 49) high-altitude turbulence intensity table:
/// `(altitude_ft, light_fps [P=10^-2, curve 3], moderate_fps [P=10^-3, curve 4], severe_fps [P=10^-5, curve 6])`.
const HIGH_ALT_EXCEEDANCE_FT_FPS: [(f64, f64, f64, f64); 12] = [
    (500.0, 6.6, 8.6, 15.6),
    (1750.0, 6.9, 9.6, 17.6),
    (3750.0, 7.4, 10.6, 23.0),
    (7500.0, 6.7, 10.1, 23.6),
    (15000.0, 4.6, 8.0, 22.1),
    (25000.0, 2.7, 6.6, 20.0),
    (35000.0, 0.4, 5.0, 16.0),
    (45000.0, 0.0, 4.2, 15.1),
    (55000.0, 0.0, 2.7, 12.1),
    (65000.0, 0.0, 0.0, 7.9),
    (75000.0, 0.0, 0.0, 6.2),
    (80000.0, 0.0, 0.0, 5.1),
];

pub fn wind_profile() -> WindDisturbanceDefinition {
    WindDisturbanceDefinition {
        dryden: DrydenTurbulenceDefinition {
            // Trainer 180 published class wingspan (crates/vfs-sim/src/aircraft.rs).
            wing_span_m: 11.0,
            // Convection speed lower bound so parked/slow-taxi gusts have physical time scales.
            min_convection_speed_mps: 5.0,
            // MIL-F-8785C low-altitude severe W20 = 45 kt (15 kt light, 30 kt moderate, 45 kt severe).
            severe_w20_mps: 45.0 * KT_TO_MPS,
            // Maps METAR gust spread (gust - wind_speed) to W20 such that sigma_u(20 ft) ~= spread / 3.
            gust_spread_to_w20_ratio: 1.73,
            // MIL-F-8785C regime boundaries and isotropic high-altitude scale length.
            low_altitude_floor_m: 10.0 * FT_TO_M,
            low_altitude_ceiling_m: 1000.0 * FT_TO_M,
            high_altitude_floor_m: 2000.0 * FT_TO_M,
            high_altitude_scale_length_m: 1750.0 * FT_TO_M,
            high_altitude_exceedance: HIGH_ALT_EXCEEDANCE_FT_FPS
                .into_iter()
                .map(|(alt_ft, light_fps, mod_fps, sev_fps)| HighAltitudeExceedanceRow {
                    altitude_m: alt_ft * FT_TO_M,
                    light_sigma_mps: light_fps * FT_TO_M,
                    moderate_sigma_mps: mod_fps * FT_TO_M,
                    severe_sigma_mps: sev_fps * FT_TO_M,
                })
                .collect(),
        },
        // Trainer 180 left-wing pitot station (matches left-wing AeroSurface position in aircraft.rs).
        pitot_position_body_m: [0.12, -2.65, -0.75],
        ridge: Some(RidgeLiftDefinition {
            min_wind_fade_start_mps: 0.25,
            min_wind_fade_end_mps: 0.5,
            stencil_baselines_m: [125.0, 250.0, 500.0],
            max_effective_slope: 0.5,
            height_scale_m: 300.0,
            max_vertical_speed_mps: 6.0,
        }),
        thermals: Some(ThermalFieldDefinition {
            cell_size_m: 2500.0,
            lifetime_s: 1200.0,
            fade_duration_s: 180.0,
            min_sun_elevation_rad: 10.0 * DEG,
            full_sun_elevation_rad: 50.0 * DEG,
            overcast_factor: 0.3,
            max_core_speed_mps: 4.0,
            clear_sky_base_depth_m: 1500.0,
            min_mixing_depth_m: 500.0,
            max_mixing_depth_m: 3000.0,
        }),
    }
}

pub fn wind_provenance() -> BTreeMap<String, Provenance> {
    BTreeMap::from([
        (
            "wind.dryden".to_owned(),
            Provenance {
                source: "MIL-F-8785C (1980) Section 3.7.2 & Figure 7 (p. 49); NASA Madden (2018) AIAA 2018-1159 / NTRS 20190000875; JSBSim src/models/atmosphere/FGWinds.cpp,v 1.15 (2015-02-27, bcoconni), lines 98-108 POE_Table (verified 3,750 ft severe = 23.0 ft/s)".to_owned(),
                method: "Published MIL-F-8785C continuous Dryden forms, scale lengths, W20 levels (15/30/45 kt) and Fig. 7 exceedance table (reading uncertainty +-0.2 ft/s = +-0.06 m/s); Trainer 180 wing span 11.0 m; authored V_min = 5.0 m/s and METAR gust ratio 1.73.".to_owned(),
                status: ProvenanceStatus::Published,
            },
        ),
        (
            "wind.ridge".to_owned(),
            Provenance {
                source: "Original VectorFS terrain-slope ridge lift model (docs/design/m7-atmospheric-disturbances.md)".to_owned(),
                method: "Engineering estimate: 3-baseline downwind centered difference (125/250/500 m), tanh slope saturation s_max = 0.5, exponential decay H = 300 m with 3H..4H cutoff, 6 m/s symmetric cap.".to_owned(),
                status: ProvenanceStatus::Estimated,
            },
        ),
        (
            "wind.thermals".to_owned(),
            Provenance {
                source: "Allen (NASA TM-2006-213677) convective profile shape; original VectorFS session-anchored thermal lattice (docs/design/m7-atmospheric-disturbances.md)".to_owned(),
                method: "Authored engineering estimate: 2.5 km zero-mean cells, 20 min lifetime with 3 min fades, solar-elevation convective index (10..50 deg, 0.3 overcast), 4 m/s core cap, 500..3000 m mixing depth.".to_owned(),
                status: ProvenanceStatus::Estimated,
            },
        ),
    ])
}
