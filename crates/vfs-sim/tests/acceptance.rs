//! Independent Rust port of the C172S / Trainer 180 acceptance test suite (`tests/acceptance/**`).
//!
//! All published reference figures (`POH`), calibration envelope rows (`HELD_OUT`), and acceptance
//! tolerances (`TOLERANCE`) are ported 1:1 from `tests/acceptance/support/reference-c172s.ts` and
//! `tests/acceptance/README.md` without modification.

use std::sync::Arc;

use vfs_core::geodesy::{from_ecef, ned_basis, normal_gravity};
use vfs_core::math::{DEG, Vec3, add, clamp, norm, rotate, scale, sub, unrotate};
use vfs_core::types::{
    AircraftDefinition, Controls, EnvironmentSnapshot, SensorFrame, SimulationState, TerrainSampler, Weather,
    neutral_controls, standard_weather,
};
use vfs_sim::aerodynamics::{evaluate_forces, mass_properties};
use vfs_sim::aircraft::trainer;
use vfs_sim::atmosphere::{isa, true_airspeed};
use vfs_sim::dynamics::advance;
use vfs_sim::sensors::read_sensors;
use vfs_sim::terrain::AnalyticTerrain;
use vfs_sim::trim::{InitialCondition, create_state, trim_aircraft};

// ============================================================================
// 1. Reference C172S Handbook Figures & Frozen Tolerances (`reference-c172s.ts`)
// ============================================================================

pub mod reference_c172s {
    pub const POUND: f64 = 0.45359237;
    pub const FOOT: f64 = 0.3048;
    pub const KNOT: f64 = 1852.0 / 3600.0;
    pub const NM: f64 = 1852.0;
    pub const FPM: f64 = FOOT / 60.0;
    /// Fuel density the handbook's weight tables use.
    pub const FUEL_KG_PER_US_GAL: f64 = 6.0 * POUND;
    pub const GPH: f64 = FUEL_KG_PER_US_GAL / 3600.0;

    pub mod poh {
        pub const GROSS_WEIGHT_LB: f64 = 2550.0;

        // Figure 5-3, page 5-12: power off, most rearward CG, KCAS.
        pub const STALL_KCAS_FLAPS_UP_BANK0: f64 = 53.0;
        pub const STALL_KCAS_FLAPS_10_BANK0: f64 = 50.0;
        pub const STALL_KCAS_FLAPS_30_BANK0: f64 = 48.0;

        // Page 4-30: the horn sounds 5 to 10 knots above the stall in all configurations.
        pub const STALL_WARNING_MARGIN_MIN_KT: f64 = 5.0;
        pub const STALL_WARNING_MARGIN_MAX_KT: f64 = 10.0;

        // Figure 5-6, page 5-17: full throttle, flaps up.
        pub const CLIMB_SEA_LEVEL_FPM: f64 = 730.0;
        pub const CLIMB_SEA_LEVEL_KIAS: f64 = 74.0;
        pub const CLIMB_AT_8000FT_FPM: f64 = 405.0;
        pub const CLIMB_AT_8000FT_KIAS: f64 = 72.0;
        pub const SERVICE_CEILING_FT: f64 = 14000.0;

        // Section 2 (Limitations), powerplant note: static RPM range at full throttle.
        pub const STATIC_RPM_MIN: f64 = 2300.0;
        pub const STATIC_RPM_MAX: f64 = 2400.0;

        // Figure 5-8, page 5-20: 8000 ft pressure altitude, standard temperature: (rpm, percent_bhp, ktas, gph)
        pub const CRUISE_8000FT: [(f64, f64, f64, f64); 2] =
            [(2700.0, 77.0, 124.0, 10.4), (2500.0, 61.0, 112.0, 8.6)];

        // Page iii, short-field technique. Lift-off 51 KIAS, 56 KIAS at 50 ft, flaps 10 (page 5-14).
        pub const TAKEOFF_GROUND_ROLL_FT: f64 = 960.0;
        pub const TAKEOFF_OVER_50FT_FT: f64 = 1630.0;
        pub const TAKEOFF_LIFTOFF_KIAS: f64 = 51.0;
        pub const TAKEOFF_AT_50FT_KIAS: f64 = 56.0;
        pub const TAKEOFF_FLAPS_DEG: f64 = 10.0;

        // Page iii, short-field technique: flaps 30, power off, maximum braking, 61 KIAS at 50 ft.
        pub const LANDING_GROUND_ROLL_FT: f64 = 575.0;

        // Figure 3-1, page 3-14: 68 KIAS, propeller windmilling, flaps up.
        pub const GLIDE_KIAS: f64 = 68.0;
        pub const GLIDE_GROUND_NM_FROM_12000FT: f64 = 18.0;

        pub mod geometry {
            pub const WING_AREA_SQ_FT: f64 = 174.0;
            pub const PROP_DIAMETER_IN: f64 = 76.0;
            pub const WHEEL_BASE_IN: f64 = 65.0;
            pub const PROP_CLEARANCE_IN: f64 = 11.25;
            pub const USABLE_FUEL_GAL: f64 = 53.0;
            pub const POWER_BHP: f64 = 180.0;
            pub const REDLINE_RPM: f64 = 2700.0;
        }
    }

    pub mod held_out {
        // Figure 5-6, page 5-17: (altitude_ft, kias, oat_c, fpm)
        pub const CLIMB: [(f64, f64, f64, f64); 7] = [
            (0.0, 74.0, -20.0, 855.0),
            (0.0, 74.0, 40.0, 645.0),
            (2000.0, 73.0, 20.0, 625.0),
            (4000.0, 73.0, 0.0, 620.0),
            (6000.0, 73.0, 20.0, 450.0),
            (10000.0, 72.0, 0.0, 300.0),
            (12000.0, 72.0, -20.0, 255.0),
        ];

        // Figure 5-8, pages 5-19 and 5-20: (altitude_ft, rpm, delta_c, ktas, gph)
        pub const CRUISE: [(f64, f64, f64, f64, f64); 11] = [
            (2000.0, 2550.0, 0.0, 118.0, 10.5),
            (4000.0, 2500.0, 0.0, 115.0, 9.5),
            (4000.0, 2300.0, 0.0, 102.0, 7.7),
            (6000.0, 2500.0, 0.0, 114.0, 9.0),
            (6000.0, 2300.0, 0.0, 101.0, 7.4),
            (8000.0, 2700.0, -20.0, 125.0, 11.1),
            (8000.0, 2700.0, 20.0, 123.0, 9.7),
            (10000.0, 2700.0, 0.0, 123.0, 9.8),
            (10000.0, 2500.0, 0.0, 111.0, 8.2),
            (12000.0, 2650.0, 0.0, 119.0, 8.9),
            (12000.0, 2500.0, 0.0, 109.0, 7.8),
        ];

        // Figure 5-4, page 5-14: (altitude_ft, oat_c, ground_roll_ft, over_50ft_ft)
        pub const TAKEOFF: [(f64, f64, f64, f64); 4] = [
            (0.0, 0.0, 860.0, 1465.0),
            (0.0, 30.0, 1070.0, 1810.0),
            (4000.0, 0.0, 1235.0, 2120.0),
            (4000.0, 20.0, 1440.0, 2480.0),
        ];

        // Short Field Landing Distance table, Section 5: (altitude_ft, oat_c, ground_roll_ft)
        pub const LANDING: [(f64, f64, f64); 5] = [
            (0.0, 0.0, 545.0),
            (0.0, 40.0, 625.0),
            (4000.0, 10.0, 655.0),
            (8000.0, 0.0, 735.0),
            (8000.0, 40.0, 840.0),
        ];
    }

    pub mod tolerance {
        pub const STALL_KCAS: f64 = 3.0;
        pub const CLIMB_FRACTION: f64 = 0.1;
        pub const CRUISE_RPM: f64 = 75.0;
        pub const CRUISE_FUEL_FRACTION: f64 = 0.1;
        pub const FULL_THROTTLE_KTAS: f64 = 1.0;
        pub const TAKEOFF_ROLL_FRACTION: f64 = 0.1;
        pub const TAKEOFF_OVER_50FT_FRACTION: f64 = 0.15;
        pub const LANDING_ROLL_FRACTION: f64 = 0.15;
        pub const GLIDE_RATIO_FRACTION: f64 = 0.15;
    }
}

// ============================================================================
// 2. Acceptance Test Harness (`harness.ts`)
// ============================================================================

use reference_c172s::{FOOT, FPM, FUEL_KG_PER_US_GAL, GPH, KNOT, NM, POUND, held_out, poh, tolerance};

pub const LAT: f64 = 40.0 * DEG;
pub const LON: f64 = -75.0 * DEG;
pub const STALL_HORN_THRESHOLD: f64 = 0.02;
const FAR_BELOW_M: f64 = -5000.0;

#[derive(Clone)]
pub struct FreeFlightRequest {
    pub kcas: f64,
    pub altitude_m: f64,
    pub heading_deg: f64,
    pub flight_path_deg: f64,
    pub lat: f64,
    pub step_hz: u32,
    pub terrain: Option<Arc<dyn TerrainSampler>>,
    pub weather: Weather,
    pub aircraft: Option<AircraftDefinition>,
}

impl FreeFlightRequest {
    pub fn new(kcas: f64, altitude_m: f64) -> Self {
        Self {
            kcas,
            altitude_m,
            heading_deg: 0.0,
            flight_path_deg: 0.0,
            lat: LAT,
            step_hz: 120,
            terrain: None,
            weather: standard_weather(),
            aircraft: None,
        }
    }
}

#[derive(Clone)]
pub struct GroundRequest {
    pub elevation_m: f64,
    pub heading_deg: f64,
    pub drop_m: f64,
    pub extra_pitch_deg: f64,
    pub step_hz: u32,
    pub terrain: Option<Arc<dyn TerrainSampler>>,
    pub weather: Weather,
    pub aircraft: Option<AircraftDefinition>,
}

impl Default for GroundRequest {
    fn default() -> Self {
        Self {
            elevation_m: 0.0,
            heading_deg: 0.0,
            drop_m: 0.0,
            extra_pitch_deg: 0.0,
            step_hz: 120,
            terrain: None,
            weather: standard_weather(),
            aircraft: None,
        }
    }
}

/// The handbook's reference configuration: 2550 lb with full usable fuel.
pub fn poh_aircraft() -> AircraftDefinition {
    let mut a = trainer();
    let gross = poh::GROSS_WEIGHT_LB * POUND;
    a.payload_mass = gross - a.empty_mass - a.fuel_capacity;
    a
}

fn make_environment(terrain: Arc<dyn TerrainSampler>, weather: Weather) -> EnvironmentSnapshot {
    EnvironmentSnapshot { terrain, weather, utc: 0.0, turbulence_seed: 1 }
}

pub struct Flight {
    pub time: f64,
    pub start: Vec3,
    pub state: SimulationState,
    pub controls: Controls,
    pub env: EnvironmentSnapshot,
    pub aircraft: AircraftDefinition,
    pub step_hz: u32,
}

impl Flight {
    pub fn new(
        state: SimulationState,
        controls: Controls,
        env: EnvironmentSnapshot,
        aircraft: AircraftDefinition,
        step_hz: u32,
    ) -> Self {
        let start = state.position;
        Self { time: 0.0, start, state, controls, env, aircraft, step_hz }
    }

    /// Steady flight from the model's own trim solver. Returns `Err` if no trim exists.
    pub fn trimmed_checked(request: FreeFlightRequest) -> Result<Self, vfs_sim::SimError> {
        let aircraft = request.aircraft.unwrap_or_else(poh_aircraft);
        let lat = request.lat;
        let terrain: Arc<dyn TerrainSampler> =
            request.terrain.unwrap_or_else(|| Arc::new(AnalyticTerrain::new(lat, LON, FAR_BELOW_M)));
        let env = make_environment(terrain, request.weather);
        let flight_path = request.flight_path_deg * DEG;
        let result = trim_aircraft(
            &aircraft,
            &env,
            &InitialCondition {
                lat,
                lon: LON,
                altitude_msl: request.altitude_m,
                heading: request.heading_deg * DEG,
                airspeed: request.kcas * KNOT,
                fuel: None,
                flight_path: Some(flight_path),
            },
        )?;
        Ok(Self::new(result.state, result.controls, env, aircraft, request.step_hz))
    }

    pub fn trimmed(request: FreeFlightRequest) -> Self {
        Self::trimmed_checked(request).expect("trim_aircraft should succeed")
    }

    /// Parked, brakes off, throttle closed. The pitch was meant to put all wheels on the ground, but
    /// its sign is wrong: the nose wheel starts 0.22 m up and the mains 0.04 m in. The height is
    /// right for the other sign. It stays, since this suite's numbers were set on it
    /// (docs/design/m7-stance-plan.md, "The sign of `on_ground`'s pitch").
    pub fn on_ground(request: GroundRequest) -> Self {
        let aircraft = request.aircraft.unwrap_or_else(poh_aircraft);
        let elevation = request.elevation_m;
        let terrain: Arc<dyn TerrainSampler> =
            request.terrain.unwrap_or_else(|| Arc::new(AnalyticTerrain::new(LAT, LON, elevation)));
        let env = make_environment(terrain, request.weather);
        let cg = mass_properties(&aircraft, aircraft.fuel_capacity).cg;
        let nose = &aircraft.gear[0];
        let left = &aircraft.gear[1];
        let nose_bottom = nose.position[2] - cg[2] + nose.radius;
        let main_bottom = left.position[2] - cg[2] + left.radius;
        let pitch = (main_bottom - nose_bottom).atan2(nose.position[0] - left.position[0]);
        let height = main_bottom * pitch.cos() + (left.position[0] - cg[0]) * pitch.sin();
        let mut state = create_state(
            &aircraft,
            &env,
            &InitialCondition {
                lat: LAT,
                lon: LON,
                altitude_msl: elevation + height + request.drop_m,
                heading: request.heading_deg * DEG,
                airspeed: 0.0,
                fuel: None,
                flight_path: None,
            },
            pitch + request.extra_pitch_deg * DEG,
        )
        .expect("on_ground create_state");
        state.rpm = 700.0;
        Self::new(state, neutral_controls(), env, aircraft, request.step_hz)
    }

    /// Advances one control tick (1/120 s), calling the pilot first.
    pub fn tick(&mut self, pilot: Option<&mut dyn FnMut(&mut Self)>) {
        if let Some(p) = pilot {
            p(self);
        }
        let substeps = if self.step_hz == 240 { 2 } else { 1 };
        let dt = 1.0 / f64::from(self.step_hz);
        for _ in 0..substeps {
            self.state =
                advance(&self.state, &self.controls, &self.env, &self.aircraft, dt).expect("advance");
        }
        self.time += 1.0 / 120.0;
    }

    pub fn fly(&mut self, seconds: f64) {
        let ticks = (seconds * 120.0).round() as usize;
        for _ in 0..ticks {
            self.tick(None);
        }
    }

    pub fn fly_with<F: FnMut(&mut Self)>(&mut self, seconds: f64, mut pilot: F) {
        let ticks = (seconds * 120.0).round() as usize;
        for _ in 0..ticks {
            self.tick(Some(&mut pilot));
        }
    }

    pub fn fly_until<C, P>(&mut self, mut condition: C, limit_seconds: f64, mut pilot: Option<P>)
    where
        C: FnMut(&Self) -> bool,
        P: FnMut(&mut Self),
    {
        let ticks = (limit_seconds * 120.0).round() as usize;
        for _ in 0..ticks {
            if condition(self) {
                return;
            }
            match pilot.as_mut() {
                Some(p) => self.tick(Some(p)),
                None => self.tick(None),
            }
        }
        panic!("Condition not reached within {limit_seconds} s");
    }

    pub fn sensors(&self) -> SensorFrame {
        read_sensors(&self.state, &self.controls, &self.env, &self.aircraft).expect("read_sensors")
    }

    pub fn mass(&self) -> f64 {
        mass_properties(&self.aircraft, self.state.fuel).mass
    }

    pub fn distance_m(&self) -> f64 {
        norm(sub(self.state.position, self.start))
    }

    pub fn speed_mps(&self) -> f64 {
        norm(self.state.velocity)
    }

    fn earth_relative_rates(&self) -> Vec3 {
        sub(self.state.omega, unrotate(self.state.attitude, [0.0, 0.0, 7.292115e-5]))
    }

    pub fn roll_rate(&self) -> f64 {
        self.earth_relative_rates()[0]
    }

    pub fn pitch_rate(&self) -> f64 {
        self.earth_relative_rates()[1]
    }

    pub fn yaw_rate(&self) -> f64 {
        self.earth_relative_rates()[2]
    }

    pub fn energy_j(&self) -> f64 {
        let loc = from_ecef(self.state.position);
        let spd = self.speed_mps();
        self.mass() * (0.5 * spd * spd + normal_gravity(loc.lat, loc.altitude) * loc.altitude)
    }

    pub fn gear_depths_m(&self) -> Vec<f64> {
        let cg = mass_properties(&self.aircraft, self.state.fuel).cg;
        self.aircraft
            .gear
            .iter()
            .map(|gear| {
                let point = add(self.state.position, rotate(self.state.attitude, sub(gear.position, cg)));
                let loc = from_ecef(point);
                gear.radius - (loc.altitude - self.env.terrain.sample(loc.lat, loc.lon).height_ellipsoid)
            })
            .collect()
    }

    pub fn air_density(&self) -> f64 {
        evaluate_forces(&self.state, &self.controls, &self.env, &self.aircraft)
            .expect("evaluate_forces")
            .atmosphere
            .density
    }

    pub fn body_force(&self) -> Vec3 {
        evaluate_forces(&self.state, &self.controls, &self.env, &self.aircraft)
            .expect("evaluate_forces")
            .force
    }

    pub fn with_ground_below(&self, height_m: f64) -> Self {
        let loc = from_ecef(self.state.position);
        let terrain: Arc<dyn TerrainSampler> =
            Arc::new(AnalyticTerrain::new(loc.lat, loc.lon, loc.altitude - height_m));
        let mut env = self.env.clone();
        env.terrain = terrain;
        Self::new(self.state.clone(), self.controls, env, self.aircraft.clone(), self.step_hz)
    }

    pub fn add_sink(&mut self, meters_per_second: f64) {
        let loc = from_ecef(self.state.position);
        let down = ned_basis(loc.lat, loc.lon)[2];
        self.state.velocity = add(self.state.velocity, scale(down, meters_per_second));
    }
}

/// The 1 g stall speed from maximum trimmed lift (`trimmedStallKcas` in `harness.ts`).
pub fn trimmed_stall_kcas(flap_fraction: f64) -> f64 {
    let aircraft = poh_aircraft();
    let env = make_environment(Arc::new(AnalyticTerrain::new(LAT, LON, FAR_BELOW_M)), standard_weather());
    let evaluate = |alpha: f64, elevator: f64| {
        let mut state = create_state(
            &aircraft,
            &env,
            &InitialCondition {
                lat: LAT,
                lon: LON,
                altitude_msl: 1500.0,
                heading: 0.0,
                airspeed: 60.0 * KNOT,
                fuel: None,
                flight_path: None,
            },
            alpha,
        )
        .expect("stall create_state");
        state.rpm = 1000.0;
        state.surfaces =
            [elevator * aircraft.limits.elevator, 0.0, 0.0, flap_fraction * aircraft.limits.flaps];
        evaluate_forces(&state, &neutral_controls(), &env, &aircraft).expect("stall evaluate_forces")
    };

    let mut max_lift_coefficient: f64 = 0.0;
    let mut mass: f64 = 0.0;
    let mut step = 0;
    while step <= 96 {
        let alpha_deg = f64::from(step) * 0.25;
        step += 1;
        let alpha = alpha_deg * DEG;
        let mut low = -1.0;
        let mut high = 1.0;
        if evaluate(alpha, low).moment[1] > 0.0 || evaluate(alpha, high).moment[1] < 0.0 {
            continue;
        }
        for _ in 0..40 {
            let middle = (low + high) / 2.0;
            if evaluate(alpha, middle).moment[1] > 0.0 {
                high = middle;
            } else {
                low = middle;
            }
        }
        let forces = evaluate(alpha, (low + high) / 2.0);
        let lift = -forces.force[2] * alpha.cos() + forces.force[0] * alpha.sin();
        max_lift_coefficient =
            max_lift_coefficient.max(lift / (forces.dynamic_pressure * aircraft.wing_area));
        mass = forces.mass;
    }
    ((2.0 * mass * 9.80665) / (1.225 * aircraft.wing_area * max_lift_coefficient)).sqrt() / KNOT
}

pub fn sloped(slope: f64) -> Arc<dyn TerrainSampler> {
    Arc::new(AnalyticTerrain::sloped(LAT, LON, 0.0, slope, 0.0))
}

pub fn kcas_to_ktas(kcas: f64, altitude_m: f64, temperature_delta: f64) -> f64 {
    true_airspeed(kcas * KNOT, &isa(altitude_m, temperature_delta)) / KNOT
}

pub fn msl_for_pressure_altitude(pressure_altitude_m: f64, temperature_delta: f64) -> f64 {
    let target = isa(pressure_altitude_m, 0.0).pressure;
    let mut low = -1000.0;
    let mut high = 20000.0;
    for _ in 0..50 {
        let middle = (low + high) / 2.0;
        if isa(middle, temperature_delta).pressure > target {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) / 2.0
}

// ============================================================================
// 3. Closed-Loop Test Pilots (`pilot.ts`)
// ============================================================================

pub struct PitchPilot {
    base_elevator: f64,
    integral: f64,
}

impl PitchPilot {
    pub fn new(base_elevator: f64) -> Self {
        Self { base_elevator, integral: 0.0 }
    }

    pub fn elevator(&mut self, flight: &Flight, target_pitch: f64) -> f64 {
        let error = target_pitch - flight.sensors().pitch;
        self.integral = clamp(self.integral + error / 120.0, -0.5, 0.5);
        clamp(self.base_elevator + 3.0 * error + 1.2 * self.integral - 1.2 * flight.pitch_rate(), -1.0, 1.0)
    }
}

pub struct SpeedPilot {
    pitch: PitchPilot,
    target_mps: f64,
    reference_pitch: f64,
    integral: f64,
}

impl SpeedPilot {
    pub fn new(target_mps: f64, reference_pitch: f64, base_elevator: f64) -> Self {
        Self { pitch: PitchPilot::new(base_elevator), target_mps, reference_pitch, integral: 0.0 }
    }

    pub fn elevator(&mut self, flight: &Flight) -> f64 {
        let error = flight.sensors().ias - self.target_mps;
        self.integral = clamp(self.integral + error / 120.0, -8.0, 8.0);
        let target = self.reference_pitch + clamp(0.02 * error + 0.002 * self.integral, -0.35, 0.35);
        self.pitch.elevator(flight, target)
    }
}

pub struct AltitudePilot {
    pitch: PitchPilot,
    target_msl: f64,
    reference_pitch: f64,
}

impl AltitudePilot {
    pub fn new(target_msl: f64, reference_pitch: f64, base_elevator: f64) -> Self {
        Self { pitch: PitchPilot::new(base_elevator), target_msl, reference_pitch }
    }

    pub fn elevator(&mut self, flight: &Flight) -> f64 {
        let s = flight.sensors();
        let target = self.reference_pitch
            + clamp(0.01 * (self.target_msl - s.msl) - 0.03 * s.vertical_speed, -0.2, 0.6);
        self.pitch.elevator(flight, target)
    }
}

pub struct WingLeveler {
    base_aileron: f64,
    base_rudder: f64,
}

impl WingLeveler {
    pub fn new(base_aileron: f64, base_rudder: f64) -> Self {
        Self { base_aileron, base_rudder }
    }

    pub fn apply(&self, flight: &mut Flight) {
        let s = flight.sensors();
        let roll_rate = flight.roll_rate();
        let yaw_rate = flight.yaw_rate();
        flight.controls.aileron = clamp(self.base_aileron - 1.2 * s.roll - 0.35 * roll_rate, -1.0, 1.0);
        flight.controls.rudder = clamp(self.base_rudder + 2.5 * s.beta - 0.6 * yaw_rate, -1.0, 1.0);
    }
}

pub struct RunwayPilot {
    heading_deg: f64,
}

impl RunwayPilot {
    pub fn new(heading_deg: f64) -> Self {
        Self { heading_deg }
    }

    pub fn apply(&self, flight: &mut Flight) {
        let heading = flight.sensors().heading;
        let yaw_rate = flight.yaw_rate();
        let error = (((self.heading_deg - heading + 540.0) % 360.0) - 180.0) * (std::f64::consts::PI / 180.0);
        flight.controls.rudder = clamp(2.5 * error - 0.5 * yaw_rate, -1.0, 1.0);
    }
}

pub fn peaks(samples: &[f64]) -> Vec<usize> {
    let mut indices = Vec::new();
    for i in 1..samples.len().saturating_sub(1) {
        if samples[i] > samples[i - 1] && samples[i] >= samples[i + 1] {
            indices.push(i);
        }
    }
    indices
}

// ============================================================================
// 4. Standard Flight Scenarios (`scenarios.ts`)
// ============================================================================

const STATIC_SETTLE_S: f64 = 5.0;

#[derive(Clone, Copy, Default)]
pub struct FieldConditions {
    pub pressure_altitude_ft: f64,
    pub temperature_delta: f64,
}

fn distance_from(flight: &Flight, start: Vec3) -> f64 {
    norm(sub(flight.state.position, start))
}

pub struct TakeoffDistances {
    pub ground_roll_ft: f64,
    pub over_50ft_ft: f64,
}

pub fn short_field_takeoff(conditions: FieldConditions) -> TakeoffDistances {
    let elevation_m =
        msl_for_pressure_altitude(conditions.pressure_altitude_ft * FOOT, conditions.temperature_delta);
    let mut weather = standard_weather();
    weather.temperature_delta = conditions.temperature_delta;
    let mut flight =
        Flight::on_ground(GroundRequest { heading_deg: 90.0, elevation_m, weather, ..Default::default() });
    flight.controls.brake_left = 1.0;
    flight.controls.brake_right = 1.0;
    flight.controls.flaps = poh::TAKEOFF_FLAPS_DEG / 30.0;
    flight.fly(STATIC_SETTLE_S);

    flight.controls.throttle = 1.0;
    flight.fly(5.0);
    let start_agl = flight.sensors().agl;
    let start = flight.state.position;
    flight.controls.brake_left = 0.0;
    flight.controls.brake_right = 0.0;

    let mut speed = SpeedPilot::new(poh::TAKEOFF_AT_50FT_KIAS * KNOT, 8.0 * DEG, 0.1);
    let runway = RunwayPilot::new(90.0);
    let wings = WingLeveler::new(0.0, 0.0);

    {
        let mut fly = |f: &mut Flight| {
            let s = f.sensors();
            f.controls.elevator =
                if s.ias < poh::TAKEOFF_LIFTOFF_KIAS * KNOT { 0.0 } else { speed.elevator(f) };
            if s.weight_on_wheels {
                runway.apply(f);
            } else {
                wings.apply(f);
            }
        };
        flight.fly_until(|f| !f.sensors().weight_on_wheels, 60.0, Some(&mut fly));
    }
    let ground_roll_ft = distance_from(&flight, start) / FOOT;
    {
        let mut fly = |f: &mut Flight| {
            let s = f.sensors();
            f.controls.elevator =
                if s.ias < poh::TAKEOFF_LIFTOFF_KIAS * KNOT { 0.0 } else { speed.elevator(f) };
            if s.weight_on_wheels {
                runway.apply(f);
            } else {
                wings.apply(f);
            }
        };
        flight.fly_until(|f| f.sensors().agl - start_agl > 50.0 * FOOT, 60.0, Some(&mut fly));
    }
    TakeoffDistances { ground_roll_ft, over_50ft_ft: distance_from(&flight, start) / FOOT }
}

pub fn short_field_landing_roll_ft(conditions: FieldConditions) -> f64 {
    let elevation_m =
        msl_for_pressure_altitude(conditions.pressure_altitude_ft * FOOT, conditions.temperature_delta);
    let mut weather = standard_weather();
    weather.temperature_delta = conditions.temperature_delta;
    let mut flight = Flight::on_ground(GroundRequest {
        heading_deg: 90.0,
        drop_m: 0.15,
        extra_pitch_deg: 2.0,
        elevation_m,
        weather,
        ..Default::default()
    });
    flight.controls.flaps = 1.0;
    flight.state.surfaces = [0.0, 0.0, 0.0, flight.aircraft.limits.flaps];
    flight.state.rpm = 900.0;

    let flare_tas = if flight.sensors().ias == 0.0 {
        let flare_eas = 1.1 * poh::STALL_KCAS_FLAPS_30_BANK0 * KNOT;
        flare_eas * (1.225 / flight.air_density()).sqrt()
    } else {
        flight.sensors().tas
    };
    let q = flight.state.attitude;
    let forward = [
        1.0 - 2.0 * (q[2] * q[2] + q[3] * q[3]),
        2.0 * (q[1] * q[2] + q[0] * q[3]),
        2.0 * (q[1] * q[3] - q[0] * q[2]),
    ];
    flight.state.velocity = scale(forward, flare_tas);

    flight.fly_until(|f| f.sensors().weight_on_wheels, 6.0, None::<fn(&mut Flight)>);
    let touchdown = flight.state.position;
    let runway = RunwayPilot::new(90.0);
    flight.fly_until(|f| f.sensors().gear_loads[0] > 100.0, 6.0, Some(|f: &mut Flight| runway.apply(f)));
    flight.controls.flaps = 0.0;
    flight.controls.brake_left = 1.0;
    flight.controls.brake_right = 1.0;
    flight.controls.elevator = 1.0;
    flight.fly_until(|f| f.speed_mps() < 0.3, 60.0, Some(|f: &mut Flight| runway.apply(f)));
    distance_from(&flight, touchdown) / FOOT
}

pub fn maximum_level_flight(altitude_m: f64, temperature_delta: f64) -> Flight {
    let cas_per_tas = 100.0 / kcas_to_ktas(100.0, altitude_m, temperature_delta);
    let mut low = 80.0;
    let mut high = 150.0;
    let mut fastest: Option<Flight> = None;
    for _ in 0..14 {
        let middle = (low + high) / 2.0;
        let mut req = FreeFlightRequest::new(middle * cas_per_tas, altitude_m);
        req.weather.temperature_delta = temperature_delta;
        match Flight::trimmed_checked(req) {
            Ok(f) => {
                fastest = Some(f);
                low = middle;
            }
            Err(_) => {
                high = middle;
            }
        }
    }
    fastest.expect("No level flight exists at this altitude")
}

pub fn full_throttle_climb(kcas: f64, start_msl_m: f64, window_s: f64, temperature_delta: f64) -> f64 {
    let mut req = FreeFlightRequest::new(kcas, start_msl_m);
    req.weather.temperature_delta = temperature_delta;
    let mut flight = Flight::trimmed(req);
    let mut pilot = SpeedPilot::new(kcas * KNOT, flight.sensors().pitch + 0.08, flight.controls.elevator);
    let wings = WingLeveler::new(flight.controls.aileron, flight.controls.rudder);
    flight.controls.throttle = 1.0;
    let mut hold = |f: &mut Flight| {
        f.controls.elevator = pilot.elevator(f);
        wings.apply(f);
    };
    flight.fly_with(25.0, &mut hold);
    let before = flight.sensors().msl;
    flight.fly_with(window_s, &mut hold);
    (flight.sensors().msl - before) / window_s
}

// ============================================================================
// 5. Suite 1: `atmosphere.test.ts`
// ============================================================================

#[test]
fn atmosphere_isa_and_wgs84_gravity() {
    const EARTH_RADIUS_M: f64 = 6356766.0;
    let geometric = |geopotential: f64| (EARTH_RADIUS_M * geopotential) / (EARTH_RADIUS_M - geopotential);
    let standard = [
        (0.0, 288.15, 101325.0, 1.225, 340.294),
        (11000.0, 216.65, 22632.06, 0.36391, 295.07),
        (20000.0, 216.65, 5474.89, 0.08803, 295.07),
    ];
    for (h, temperature, pressure, density, sound_speed) in standard {
        let air = isa(geometric(h), 0.0);
        assert!((air.temperature - temperature).abs() < 0.005, "ISA temperature at {h} m");
        assert!((air.pressure / pressure - 1.0).abs() < 2e-4, "ISA pressure at {h} m");
        assert!((air.density / density - 1.0).abs() < 2e-4, "ISA density at {h} m");
        assert!((air.sound_speed / sound_speed - 1.0).abs() < 2e-4, "ISA soundSpeed at {h} m");
    }

    assert!((normal_gravity(0.0, 0.0) - 9.7803253).abs() < 5e-6);
    assert!((normal_gravity(90.0 * DEG, 0.0) - 9.8321849).abs() < 5e-6);
    let gradient = (normal_gravity(45.0 * DEG, 0.0) - normal_gravity(45.0 * DEG, 1000.0)) / 1000.0;
    assert!((gradient - 3.086e-6).abs() < 5e-8);
}

// ============================================================================
// 6. Suite 2: `contact.test.ts`
// ============================================================================

fn landing_drop(step_hz: u32) -> (Flight, f64) {
    let mut flight = Flight::on_ground(GroundRequest {
        heading_deg: 90.0,
        drop_m: 0.05,
        extra_pitch_deg: 3.0,
        step_hz,
        ..Default::default()
    });
    flight.controls.flaps = 1.0;
    let speed = 1.15 * poh::STALL_KCAS_FLAPS_30_BANK0 * KNOT;
    let q = flight.state.attitude;
    let forward = [
        1.0 - 2.0 * (q[2] * q[2] + q[3] * q[3]),
        2.0 * (q[1] * q[2] + q[0] * q[3]),
        2.0 * (q[1] * q[3] - q[0] * q[2]),
    ];
    flight.state.velocity = scale(forward, speed);
    flight.state.surfaces = [0.0, 0.0, 0.0, flight.aircraft.limits.flaps];
    flight.add_sink(3.0);

    let mut peak_depth = f64::NEG_INFINITY;
    flight.fly_with(8.0, |f| {
        for &d in &f.gear_depths_m()[1..] {
            peak_depth = peak_depth.max(d);
        }
    });
    (flight, peak_depth)
}

fn parked(slope: f64, step_hz: u32) -> (f64, f64) {
    let mut flight = Flight::on_ground(GroundRequest {
        terrain: Some(sloped(slope)),
        extra_pitch_deg: slope.atan() / DEG,
        step_hz,
        ..Default::default()
    });
    flight.controls.brake_left = 1.0;
    flight.controls.brake_right = 1.0;
    flight.fly(5.0);
    let start = flight.state.position;
    let mut peak_speed: f64 = 0.0;
    flight.fly_with(60.0, |f| {
        peak_speed = peak_speed.max(f.speed_mps());
    });
    let creep = norm(sub(flight.state.position, start));
    (creep, peak_speed)
}

#[test]
fn contact_landing_drop_energy_and_parking() {
    // 1. Landing drop
    let (mut drop_flight, peak_depth) = landing_drop(120);
    assert!(!drop_flight.state.crashed);
    assert!(peak_depth <= drop_flight.aircraft.gear[1].max_travel);

    let before = drop_flight.sensors().agl;
    let mut highest = f64::NEG_INFINITY;
    let mut lowest = f64::INFINITY;
    drop_flight.fly_with(3.0, |f| {
        let agl = f.sensors().agl;
        highest = highest.max(agl);
        lowest = lowest.min(agl);
    });
    assert!(!drop_flight.state.crashed);
    assert!((before - drop_flight.sensors().agl).abs() < 0.05);
    assert!(highest - lowest < 0.05);

    // 2. Contact energy: 0.5 m drop from rest rebounds lower than it fell
    let mut drop_rest = Flight::on_ground(GroundRequest { drop_m: 0.5, ..Default::default() });
    let start_agl = drop_rest.sensors().agl;
    let mut first_contact = false;
    let mut rebound_peak = f64::NEG_INFINITY;
    let mut min_agl = f64::INFINITY;
    drop_rest.fly_with(5.0, |f| {
        let s = f.sensors();
        first_contact |= s.weight_on_wheels;
        min_agl = min_agl.min(s.agl);
        if first_contact && s.agl > min_agl {
            rebound_peak = rebound_peak.max(s.agl);
        }
    });
    assert!(rebound_peak < start_agl - 0.1);
    assert!(!drop_rest.state.crashed);

    // Wheels stay inside ground plane by no more than strut travel at rest
    let mut rest_flight = Flight::on_ground(GroundRequest::default());
    rest_flight.fly(6.0);
    let max_d = rest_flight.gear_depths_m().into_iter().fold(f64::NEG_INFINITY, f64::max);
    assert!(max_d < rest_flight.aircraft.gear[1].max_travel);
    assert!(max_d > 0.0);

    // 3. Parking: level ramp and 3 degree slope
    let (creep_level, speed_level) = parked(0.0, 120);
    assert!(creep_level < 0.01);
    assert!(speed_level < 0.01);

    let slope_3deg = (3.0 * DEG).tan();
    let (creep_slope, speed_slope) = parked(slope_3deg, 120);
    assert!(creep_slope < 0.01);
    assert!(speed_slope < 0.01);
}

#[test]
fn contact_convergence_480_vs_960_hz() {
    let slope_3deg = (3.0 * DEG).tan();
    let (creep_slope, _) = parked(slope_3deg, 120);

    // Contact convergence between 480 and 960 Hz (stepHz 120 vs 240)
    let (coarse_drop, coarse_depth) = landing_drop(120);
    let (fine_drop, fine_depth) = landing_drop(240);
    assert!((coarse_depth - fine_depth).abs() < 0.003);
    let drop_gap = norm(sub(coarse_drop.state.position, fine_drop.state.position));
    assert!(drop_gap < 0.25);

    let stop = |step_hz: u32| -> f64 {
        let mut flight =
            Flight::on_ground(GroundRequest { heading_deg: 90.0, step_hz, ..Default::default() });
        flight.fly(4.0);
        flight.controls.throttle = 1.0;
        flight.fly_until(|f| f.sensors().ground_speed > 20.0, 40.0, None::<fn(&mut Flight)>);
        flight.controls.throttle = 0.0;
        let start = flight.state.position;
        flight.controls.brake_left = 1.0;
        flight.controls.brake_right = 1.0;
        flight.fly_until(|f| f.speed_mps() < 0.3, 30.0, None::<fn(&mut Flight)>);
        norm(sub(flight.state.position, start))
    };
    let coarse_stop = stop(120);
    let fine_stop = stop(240);
    assert!((coarse_stop / fine_stop - 1.0).abs() < 0.01);

    let (fine_creep_slope, _) = parked(slope_3deg, 240);
    assert!((creep_slope - fine_creep_slope).abs() < 0.005);
}

// ============================================================================
// 7. Suite 3: `dynamics.test.ts`
// ============================================================================

#[test]
fn dynamics_modes_propulsion_integration_rotating_earth_and_energy() {
    // 1. Phugoid has a long, stable period
    let mut phugoid = Flight::trimmed(FreeFlightRequest::new(100.0, 1500.0));
    let trim_elev = phugoid.controls.elevator;
    phugoid.controls.elevator = trim_elev + 0.12;
    phugoid.fly(1.5);
    phugoid.controls.elevator = trim_elev;
    let mut speeds = Vec::with_capacity(240);
    for _ in 0..240 {
        phugoid.fly(0.5);
        speeds.push(phugoid.sensors().ias);
    }
    let crests: Vec<usize> = peaks(&speeds).into_iter().filter(|&idx| idx > 8).collect();
    assert!(crests.len() >= 2);
    let period = (crests[1] - crests[0]) as f64 * 0.5;
    assert!(period > 18.0 && period < 45.0);
    assert!(speeds[crests[1]] <= speeds[crests[0]] * 1.01);

    // 2. Short period settles within 5 s of an elevator doublet
    let mut sp = Flight::trimmed(FreeFlightRequest::new(100.0, 1500.0));
    let trim = sp.controls.elevator;
    sp.controls.elevator = trim + 0.2;
    sp.fly(0.5);
    sp.controls.elevator = trim - 0.2;
    sp.fly(0.5);
    sp.controls.elevator = trim;
    let peak = sp.pitch_rate().abs();
    sp.fly(5.0);
    assert!(peak > 1.0 * DEG);
    assert!(sp.pitch_rate().abs() < (0.15 * peak).max(0.5 * DEG));

    // 3. Dutch roll damps after a rudder doublet
    let mut dr = Flight::trimmed(FreeFlightRequest::new(100.0, 1500.0));
    let r_trim = dr.controls.rudder;
    dr.controls.rudder = r_trim + 0.3;
    dr.fly(1.0);
    dr.controls.rudder = r_trim - 0.3;
    dr.fly(1.0);
    dr.controls.rudder = r_trim;
    dr.fly(1.0);
    let mut early: f64 = 0.0;
    dr.fly_with(4.0, |f| {
        early = early.max(f.sensors().beta.abs());
    });
    dr.fly(6.0);
    let mut late: f64 = 0.0;
    dr.fly_with(4.0, |f| {
        late = late.max(f.sensors().beta.abs());
    });
    assert!(early > 0.2 * DEG);
    assert!(late < 0.5 * early);

    // 4. Rolls toward the aileron input
    let mut roll_f = Flight::trimmed(FreeFlightRequest::new(100.0, 1500.0));
    roll_f.controls.aileron += 0.3;
    roll_f.fly(3.0);
    assert!(roll_f.sensors().roll > 5.0 * DEG);

    // 5. RPM follows a throttle step with a finite lag
    let mut prop_f = Flight::trimmed(FreeFlightRequest::new(80.0, 500.0));
    prop_f.controls.throttle = 0.15;
    prop_f.fly(12.0);
    let low = prop_f.state.rpm;
    prop_f.controls.throttle = 1.0;
    prop_f.fly(0.05);
    let immediate = prop_f.state.rpm;
    prop_f.fly(12.0);
    let high = prop_f.state.rpm;
    assert!(high > low + 200.0);
    assert!((immediate - low) / (high - low) < 0.5);

    // 6. Integration accuracy: halving the timestep moves the 30 s endpoint by under 0.5 m
    let maneuver = |step_hz: u32| -> Flight {
        let mut req = FreeFlightRequest::new(100.0, 1500.0);
        req.step_hz = step_hz;
        let mut flight = Flight::trimmed(req);
        let t = flight.controls.elevator;
        flight.controls.elevator = t + 0.15;
        flight.controls.aileron += 0.2;
        flight.fly(4.0);
        flight.controls.elevator = t;
        flight.fly(26.0);
        flight
    };
    let coarse = maneuver(120);
    let fine = maneuver(240);
    assert!(norm(sub(coarse.state.position, fine.state.position)) < 0.5);

    // 7. Rotating Earth: holds level flight heading east at 60 degrees latitude
    let mut req60 = FreeFlightRequest::new(100.0, 1500.0);
    req60.heading_deg = 90.0;
    req60.lat = 60.0 * DEG;
    let mut east60 = Flight::trimmed(req60);
    let start_s = east60.sensors();
    east60.fly(60.0);
    assert!((east60.sensors().msl - start_s.msl).abs() < 20.0);
    assert!((east60.sensors().ias - start_s.ias).abs() < 1.5 * KNOT);

    // 8. Energy: never gains mechanical energy in a power-off glide
    let mut glide = Flight::trimmed(FreeFlightRequest::new(70.0, 2000.0));
    glide.controls.throttle = 0.0;
    glide.fly(20.0);
    let mut prev_e = glide.energy_j();
    for _ in 0..40 {
        glide.fly(1.0);
        let e = glide.energy_j();
        assert!(e <= prev_e + 1.0);
        prev_e = e;
    }
}

// ============================================================================
// 8. Suite 4: `envelope.test.ts`
// ============================================================================

fn oat_deviation(altitude_ft: f64, oat_c: f64) -> f64 {
    const CELSIUS_TO_KELVIN: f64 = 273.15;
    oat_c + CELSIUS_TO_KELVIN - isa(altitude_ft * FOOT, 0.0).temperature
}

#[test]
fn envelope_climb_poh_fig_5_6() {
    for (altitude_ft, kias, oat_c, expected_fpm) in held_out::CLIMB {
        let delta = oat_deviation(altitude_ft, oat_c);
        let start_m = msl_for_pressure_altitude(altitude_ft * FOOT, delta) - 100.0;
        let fpm = full_throttle_climb(kias, start_m, 20.0, delta) / FPM;
        assert!(
            (fpm / expected_fpm - 1.0).abs() < tolerance::CLIMB_FRACTION,
            "envelope climb {altitude_ft} ft, {oat_c} C: got {fpm:.1} fpm, want {expected_fpm} fpm"
        );
    }
}

#[test]
fn envelope_cruise_poh_fig_5_8() {
    for (altitude_ft, rpm, delta_c, ktas, gph) in held_out::CRUISE {
        let altitude_m = msl_for_pressure_altitude(altitude_ft * FOOT, delta_c);
        if (rpm - poh::geometry::REDLINE_RPM).abs() < 1e-6 {
            let flight = maximum_level_flight(altitude_m, delta_c);
            let s = flight.sensors();
            assert!((s.tas / KNOT - ktas).abs() < tolerance::FULL_THROTTLE_KTAS);
            assert!((flight.state.rpm - rpm).abs() < tolerance::CRUISE_RPM);
            assert!((s.fuel_flow / (gph * GPH) - 1.0).abs() < tolerance::CRUISE_FUEL_FRACTION);
        } else {
            let cas_per_tas = 100.0 / kcas_to_ktas(100.0, altitude_m, delta_c);
            let mut req = FreeFlightRequest::new(ktas * cas_per_tas, altitude_m);
            req.weather.temperature_delta = delta_c;
            let flight = Flight::trimmed(req);
            let s = flight.sensors();
            assert!((s.tas / KNOT - ktas).abs() < 0.5);
            assert!((flight.state.rpm - rpm).abs() < tolerance::CRUISE_RPM);
            assert!((s.fuel_flow / (gph * GPH) - 1.0).abs() < tolerance::CRUISE_FUEL_FRACTION);
        }
    }
}

#[test]
fn envelope_takeoff_poh_fig_5_4() {
    for (altitude_ft, oat_c, ground_roll_ft, over_50ft_ft) in held_out::TAKEOFF {
        let res = short_field_takeoff(FieldConditions {
            pressure_altitude_ft: altitude_ft,
            temperature_delta: oat_deviation(altitude_ft, oat_c),
        });
        assert!((res.ground_roll_ft / ground_roll_ft - 1.0).abs() < tolerance::TAKEOFF_ROLL_FRACTION);
        assert!((res.over_50ft_ft / over_50ft_ft - 1.0).abs() < tolerance::TAKEOFF_OVER_50FT_FRACTION);
    }
}

#[test]
fn envelope_landing_poh_short_field_table() {
    for (altitude_ft, oat_c, ground_roll_ft) in held_out::LANDING {
        let roll_ft = short_field_landing_roll_ft(FieldConditions {
            pressure_altitude_ft: altitude_ft,
            temperature_delta: oat_deviation(altitude_ft, oat_c),
        });
        assert!((roll_ft / ground_roll_ft - 1.0).abs() < tolerance::LANDING_ROLL_FRACTION);
    }
}

// ============================================================================
// 9. Suite 5: `field.test.ts`
// ============================================================================

#[test]
fn field_takeoff_landing_static_runup_and_ground_handling() {
    // 1. Take-off, POH page iii and figure 5-4
    let to = short_field_takeoff(FieldConditions::default());
    assert!((to.ground_roll_ft / poh::TAKEOFF_GROUND_ROLL_FT - 1.0).abs() < tolerance::TAKEOFF_ROLL_FRACTION);
    assert!(
        (to.over_50ft_ft / poh::TAKEOFF_OVER_50FT_FT - 1.0).abs() < tolerance::TAKEOFF_OVER_50FT_FRACTION
    );

    // 2. Landing, POH page iii
    let roll_ft = short_field_landing_roll_ft(FieldConditions::default());
    assert!((roll_ft / poh::LANDING_GROUND_ROLL_FT - 1.0).abs() < tolerance::LANDING_ROLL_FRACTION);

    // 3. Static run-up, POH section 2
    let mut runup = Flight::on_ground(GroundRequest { heading_deg: 90.0, ..Default::default() });
    runup.controls.brake_left = 1.0;
    runup.controls.brake_right = 1.0;
    runup.fly(STATIC_SETTLE_S);
    runup.controls.throttle = 1.0;
    runup.fly(10.0);
    assert!(runup.state.rpm >= poh::STATIC_RPM_MIN && runup.state.rpm <= poh::STATIC_RPM_MAX);

    // 4. Ground handling: turns toward rudder pedal at taxi speed
    let mut steer = Flight::on_ground(GroundRequest { heading_deg: 90.0, ..Default::default() });
    steer.fly(STATIC_SETTLE_S);
    steer.controls.throttle = 0.35;
    steer.fly_until(|f| f.sensors().ground_speed > 4.0, 40.0, None::<fn(&mut Flight)>);
    steer.controls.throttle = 0.15;
    steer.controls.rudder = 1.0;
    let start_hdg = steer.sensors().heading;
    steer.fly(4.0);
    let turned = ((steer.sensors().heading - start_hdg + 540.0) % 360.0) - 180.0;
    assert!(turned > 15.0);

    // 5. Differential braking yaws toward the braked wheel
    let mut diff_brake = Flight::on_ground(GroundRequest { heading_deg: 90.0, ..Default::default() });
    diff_brake.fly(STATIC_SETTLE_S);
    diff_brake.controls.throttle = 0.35;
    diff_brake.fly_until(|f| f.sensors().ground_speed > 4.0, 40.0, None::<fn(&mut Flight)>);
    diff_brake.controls.brake_left = 0.8;
    let start_hdg2 = diff_brake.sensors().heading;
    diff_brake.fly(2.0);
    let turned2 = ((diff_brake.sensors().heading - start_hdg2 + 540.0) % 360.0) - 180.0;
    assert!(turned2 < -2.0);
}

// ============================================================================
// 10. Suite 6: `mass-aero.test.ts`
// ============================================================================

#[test]
fn mass_aero_geometry_fuel_ground_effect_and_wind() {
    // 1. Geometry and limits against the handbook
    let aircraft = poh_aircraft();
    assert!((aircraft.wing_area - poh::geometry::WING_AREA_SQ_FT * 0.3048 * 0.3048).abs() < 0.05);
    assert!((aircraft.power / 745.7 - poh::geometry::POWER_BHP).abs() < 0.5);
    assert!((aircraft.prop_diameter - poh::geometry::PROP_DIAMETER_IN * 0.0254).abs() < 0.05);
    assert!((aircraft.fuel_capacity - poh::geometry::USABLE_FUEL_GAL * FUEL_KG_PER_US_GAL).abs() < 0.5);
    assert!(
        ((aircraft.gear[0].position[0] - aircraft.gear[1].position[0]) / 0.0254
            - poh::geometry::WHEEL_BASE_IN)
            .abs()
            < 3.0
    );

    let mut ground_f = Flight::on_ground(GroundRequest::default());
    ground_f.fly(6.0);
    let tip_below_cg = ground_f.aircraft.prop_diameter / 2.0;
    let clearance_in = (ground_f.sensors().agl - tip_below_cg) / 0.0254;
    assert!((clearance_in - poh::geometry::PROP_CLEARANCE_IN).abs() < 4.0);

    // 2. Fuel burn: reduces mass at modelled flow rate, moves roll inertia, starves when dry
    let mut burn_f = Flight::trimmed(FreeFlightRequest::new(100.0, 2400.0));
    let before_mass = burn_f.mass();
    let flow = burn_f.sensors().fuel_flow;
    let mut burned = 0.0;
    burn_f.fly_with(600.0, |f| {
        burned += f.sensors().fuel_flow / 120.0;
    });
    assert!(((before_mass - burn_f.mass()) / burned - 1.0).abs() < 0.01);
    assert!(flow > 5.0 * GPH);

    let full = mass_properties(&aircraft, aircraft.fuel_capacity);
    let low = mass_properties(&aircraft, 0.1 * aircraft.fuel_capacity);
    let burned_static = full.mass - low.mass;
    assert!(full.inertia[0] - low.inertia[0] > burned_static * 1.5 * 1.5);
    assert!(low.inertia[8] < full.inertia[8]);

    let mut dry_f = Flight::trimmed(FreeFlightRequest::new(100.0, 1500.0));
    dry_f.state.fuel = 0.0;
    let rpm_before = dry_f.state.rpm;
    dry_f.fly(10.0);
    assert!(dry_f.state.rpm < rpm_before);
    assert_eq!(dry_f.sensors().fuel_flow, 0.0);

    // 3. Ground effect, brief section 4
    let free = Flight::trimmed(FreeFlightRequest::new(70.0, 300.0));
    let span = free.aircraft.wing_span;
    let free_force = free.body_force();
    let force_at = |h_over_span: f64| free.with_ground_below(h_over_span * span).body_force();
    assert!(force_at(0.25)[2].abs() / free_force[2].abs() > 1.005);
    assert!(force_at(0.25)[0] > free_force[0]);
    assert!((force_at(1.2)[2] / free_force[2] - 1.0).abs() < 0.001);

    // 4. Wind and turbulence repeatability
    let mut windy_req = FreeFlightRequest::new(100.0, 1000.0);
    windy_req.heading_deg = 90.0;
    windy_req.weather.wind_direction = 270.0;
    windy_req.weather.wind_speed = 20.0 * KNOT;
    windy_req.weather.gust = 20.0 * KNOT;
    let windy = Flight::trimmed(windy_req);

    let mut calm_req = FreeFlightRequest::new(100.0, 1000.0);
    calm_req.heading_deg = 90.0;
    let calm = Flight::trimmed(calm_req);
    assert!((windy.sensors().ias - calm.sensors().ias).abs() < 0.05);
    assert!((windy.sensors().ground_speed - calm.sensors().ground_speed - 20.0 * KNOT).abs() < 0.5);

    let run_turb = |turbulence: f64| -> SensorFrame {
        let mut req = FreeFlightRequest::new(100.0, 1000.0);
        req.weather.turbulence = turbulence;
        let mut f = Flight::trimmed(req);
        f.fly(10.0);
        f.sensors()
    };
    let first = run_turb(0.6);
    let second = run_turb(0.6);
    let calm_t = run_turb(0.0);
    assert_eq!(first.ias.to_bits(), second.ias.to_bits());
    assert!((first.ias - calm_t.ias).abs() > 0.1);
    assert!(first.alpha.abs() < 25.0 * DEG);
}

// ============================================================================
// 11. Suite 7: `performance.test.ts`
// ============================================================================

#[test]
fn performance_climb_cruise_8000ft_and_glide() {
    // 1. Climb performance, POH figure 5-6
    let sl_fpm = full_throttle_climb(poh::CLIMB_SEA_LEVEL_KIAS, -120.0, 20.0, 0.0) / FPM;
    assert!((sl_fpm / poh::CLIMB_SEA_LEVEL_FPM - 1.0).abs() < tolerance::CLIMB_FRACTION);

    let fpm_8000 = full_throttle_climb(poh::CLIMB_AT_8000FT_KIAS, 8000.0 * FOOT - 60.0, 20.0, 0.0) / FPM;
    assert!((fpm_8000 / poh::CLIMB_AT_8000FT_FPM - 1.0).abs() < tolerance::CLIMB_FRACTION);

    // Service ceiling 14,000 ft: still climbs 100 fpm
    let ceiling_m = poh::SERVICE_CEILING_FT * FOOT;
    let ktas = kcas_to_ktas(72.0, ceiling_m, 0.0);
    let flight_path_deg = ((100.0 * FPM) / (ktas * KNOT)).asin() / DEG;
    let mut ceiling_req = FreeFlightRequest::new(72.0, ceiling_m);
    ceiling_req.flight_path_deg = flight_path_deg;
    let ceiling_flight = Flight::trimmed(ceiling_req);
    assert!(ceiling_flight.controls.throttle <= 1.0);

    // 2. Cruise performance, POH figure 5-8, 8000 ft
    let alt_8000m = 8000.0 * FOOT;
    for (rpm, _pct_bhp, ktas, gph) in poh::CRUISE_8000FT {
        let cas_per_tas = 100.0 / kcas_to_ktas(100.0, alt_8000m, 0.0);
        let flight = Flight::trimmed(FreeFlightRequest::new(ktas * cas_per_tas, alt_8000m));
        let s = flight.sensors();
        assert!((s.tas / KNOT - ktas).abs() < 0.5);
        assert!((flight.state.rpm - rpm).abs() < tolerance::CRUISE_RPM);
        assert!((s.fuel_flow / (gph * GPH) - 1.0).abs() < tolerance::CRUISE_FUEL_FRACTION);
    }

    let mut sustained = Flight::trimmed(FreeFlightRequest::new(100.0, alt_8000m));
    let start = sustained.sensors();
    sustained.fly(120.0);
    assert!((sustained.sensors().msl - start.msl).abs() < 15.0);
    assert!((sustained.sensors().ias - start.ias).abs() < 1.0);

    // 3. Glide, POH figure 3-1
    let mut glide = Flight::trimmed(FreeFlightRequest::new(poh::GLIDE_KIAS, 2000.0));
    let mut pilot =
        SpeedPilot::new(poh::GLIDE_KIAS * KNOT, glide.sensors().pitch - 0.1, glide.controls.elevator);
    let wings = WingLeveler::new(glide.controls.aileron, glide.controls.rudder);
    glide.controls.throttle = 0.0;
    let mut hold = |f: &mut Flight| {
        f.controls.elevator = pilot.elevator(f);
        wings.apply(f);
    };
    glide.fly_with(30.0, &mut hold);
    let dist_before = glide.distance_m();
    let msl_before = glide.sensors().msl;
    glide.fly_with(60.0, &mut hold);
    let ratio = (glide.distance_m() - dist_before) / (msl_before - glide.sensors().msl);
    let expected = (poh::GLIDE_GROUND_NM_FROM_12000FT * NM) / (12000.0 * FOOT);
    assert!((ratio / expected - 1.0).abs() < tolerance::GLIDE_RATIO_FRACTION);
}

// ============================================================================
// 12. Suite 8: `stall.test.ts`
// ============================================================================

struct StallEntry {
    alpha_at_break_deg: f64,
    nose_drop_deg: f64,
    warning_kcas: f64,
}

fn stall_entry(flap_fraction: f64) -> StallEntry {
    let mut flight = Flight::trimmed(FreeFlightRequest::new(75.0, 1500.0));
    let mut pilot =
        AltitudePilot::new(flight.sensors().msl, flight.sensors().pitch, flight.controls.elevator);
    let wings = WingLeveler::new(flight.controls.aileron, flight.controls.rudder);
    flight.controls.throttle = 0.0;
    flight.controls.flaps = flap_fraction;

    let mut minimum_ias = f64::INFINITY;
    let mut alpha_at_minimum = 0.0;
    let mut warning_kcas = f64::NAN;
    let mut peak_pitch = f64::NEG_INFINITY;
    {
        let mut step_fn = |f: &mut Flight| {
            f.controls.elevator = pilot.elevator(f);
            wings.apply(f);
            let s = f.sensors();
            if s.ias < minimum_ias {
                minimum_ias = s.ias;
                alpha_at_minimum = s.alpha;
            }
            if warning_kcas.is_nan() && s.stall > STALL_HORN_THRESHOLD {
                warning_kcas = s.ias / KNOT;
            }
            peak_pitch = peak_pitch.max(s.pitch);
        };
        flight.fly_until(
            |f| {
                let s = f.sensors();
                s.vertical_speed < -1.5 && s.alpha > 10.0 * DEG
            },
            120.0,
            Some(&mut step_fn),
        );
    }

    let mut lowest_pitch = f64::INFINITY;
    flight.fly_with(6.0, |f| {
        f.controls.elevator = 1.0;
        wings.apply(f);
        lowest_pitch = lowest_pitch.min(f.sensors().pitch);
    });
    StallEntry {
        alpha_at_break_deg: alpha_at_minimum / DEG,
        nose_drop_deg: (peak_pitch - lowest_pitch) / DEG,
        warning_kcas,
    }
}

#[test]
fn stall_one_g_speeds_and_stall_entry_behavior() {
    let cases = [
        ("flaps up", 0.0, poh::STALL_KCAS_FLAPS_UP_BANK0),
        ("flaps 10", 10.0 / 30.0, poh::STALL_KCAS_FLAPS_10_BANK0),
        ("flaps 30", 1.0, poh::STALL_KCAS_FLAPS_30_BANK0),
    ];
    for (name, flap_fraction, kcas) in cases {
        let got = trimmed_stall_kcas(flap_fraction);
        assert!(
            (got - kcas).abs() < tolerance::STALL_KCAS,
            "1g stall {name}: got {got:.2} KCAS, want {kcas} KCAS"
        );
    }

    let clean = stall_entry(0.0);
    let landing = stall_entry(1.0);
    for margin in
        [clean.warning_kcas - trimmed_stall_kcas(0.0), landing.warning_kcas - trimmed_stall_kcas(1.0)]
    {
        assert!(margin >= poh::STALL_WARNING_MARGIN_MIN_KT - 1.0);
        assert!(margin <= poh::STALL_WARNING_MARGIN_MAX_KT + 1.0);
    }
    assert!(clean.alpha_at_break_deg > 13.0 && clean.alpha_at_break_deg < 19.0);
    assert!(clean.nose_drop_deg > 3.0);
}
