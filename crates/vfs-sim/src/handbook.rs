//! The acceptance harness's units, conditions and pilots (`tests/acceptance.rs`), ported
//! verbatim for the crate's own tests: it's an integration test, so the crate can't call it. The
//! ground-roll harness (`ground::taxi::air`) and the fitting tool (`strips::fit`) fly them.
//! Test-only.
use vfs_core::math::{Vec3, clamp, norm, sub, unrotate};
use vfs_core::types::{AircraftDefinition, Controls, SensorFrame, SimulationState};

use crate::atmosphere::{isa, true_airspeed};

pub(crate) const POUND: f64 = 0.45359237;
pub(crate) const FOOT: f64 = 0.3048;
pub(crate) const KNOT: f64 = 1852.0 / 3600.0;
pub(crate) const GROSS_WEIGHT_LB: f64 = 2550.0;
/// The acceptance harness's latitude and longitude.
pub(crate) const LAT_DEG: f64 = 40.0;
pub(crate) const LON_DEG: f64 = -75.0;

/// The handbook's reference configuration: 2550 lb with full usable fuel (`poh_aircraft`).
pub(crate) fn poh_aircraft() -> AircraftDefinition {
    weighing(GROSS_WEIGHT_LB)
}

/// The same at another weight, lb: full usable fuel, and the load that's left.
pub(crate) fn weighing(weight_lb: f64) -> AircraftDefinition {
    let mut a = crate::aircraft::trainer();
    let gross = weight_lb * POUND;
    a.payload_mass = gross - a.empty_mass - a.fuel_capacity;
    a
}

/// `msl_for_pressure_altitude`, verbatim.
pub(crate) fn msl_for_pressure_altitude(pressure_altitude_m: f64, temperature_delta: f64) -> f64 {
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

/// `oat_deviation`, verbatim.
pub(crate) fn oat_deviation(altitude_ft: f64, oat_c: f64) -> f64 {
    const CELSIUS_TO_KELVIN: f64 = 273.15;
    oat_c + CELSIUS_TO_KELVIN - isa(altitude_ft * FOOT, 0.0).temperature
}

/// `kcas_to_ktas`, verbatim.
pub(crate) fn kcas_to_ktas(kcas: f64, altitude_m: f64, temperature_delta: f64) -> f64 {
    true_airspeed(kcas * KNOT, &isa(altitude_m, temperature_delta)) / KNOT
}

/// What the pilots read and move: the acceptance harness's `Flight`, over whatever flies.
pub(crate) trait Flown {
    fn sensors(&self) -> SensorFrame;
    fn state(&self) -> &SimulationState;
    fn controls(&mut self) -> &mut Controls;

    fn earth_relative_rates(&self) -> Vec3 {
        let s = self.state();
        sub(s.omega, unrotate(s.attitude, [0.0, 0.0, 7.292115e-5]))
    }
    fn distance_from(&self, start: Vec3) -> f64 {
        norm(sub(self.state().position, start))
    }
}

/// The acceptance harness's pilots (`PitchPilot`, `SpeedPilot`, `WingLeveler`, `RunwayPilot`),
/// with their constants unchanged.
pub(crate) struct PitchPilot {
    base_elevator: f64,
    integral: f64,
}

impl PitchPilot {
    fn elevator(&mut self, flight: &impl Flown, target_pitch: f64) -> f64 {
        let error = target_pitch - flight.sensors().pitch;
        self.integral = clamp(self.integral + error / 120.0, -0.5, 0.5);
        let pitch_rate = flight.earth_relative_rates()[1];
        clamp(self.base_elevator + 3.0 * error + 1.2 * self.integral - 1.2 * pitch_rate, -1.0, 1.0)
    }
}

pub(crate) struct SpeedPilot {
    pitch: PitchPilot,
    target_mps: f64,
    reference_pitch: f64,
    integral: f64,
}

impl SpeedPilot {
    pub(crate) fn new(target_mps: f64, reference_pitch: f64, base_elevator: f64) -> Self {
        Self {
            pitch: PitchPilot { base_elevator, integral: 0.0 },
            target_mps,
            reference_pitch,
            integral: 0.0,
        }
    }

    /// Holds `target_mps` from now on.
    pub(crate) fn aim(&mut self, target_mps: f64) {
        self.target_mps = target_mps;
    }

    pub(crate) fn elevator(&mut self, flight: &impl Flown) -> f64 {
        let error = flight.sensors().ias - self.target_mps;
        self.integral = clamp(self.integral + error / 120.0, -8.0, 8.0);
        let target = self.reference_pitch + clamp(0.02 * error + 0.002 * self.integral, -0.35, 0.35);
        self.pitch.elevator(flight, target)
    }
}

pub(crate) struct WingLeveler {
    pub(crate) base_aileron: f64,
    pub(crate) base_rudder: f64,
}

impl WingLeveler {
    pub(crate) fn apply(&self, flight: &mut impl Flown) {
        let s = flight.sensors();
        let [roll_rate, _, yaw_rate] = flight.earth_relative_rates();
        let c = flight.controls();
        c.aileron = clamp(self.base_aileron - 1.2 * s.roll - 0.35 * roll_rate, -1.0, 1.0);
        c.rudder = clamp(self.base_rudder + 2.5 * s.beta - 0.6 * yaw_rate, -1.0, 1.0);
    }
}

pub(crate) struct RunwayPilot {
    pub(crate) heading_deg: f64,
}

impl RunwayPilot {
    pub(crate) fn apply(&self, flight: &mut impl Flown) {
        let heading = flight.sensors().heading;
        let yaw_rate = flight.earth_relative_rates()[2];
        let error = (((self.heading_deg - heading + 540.0) % 360.0) - 180.0) * (std::f64::consts::PI / 180.0);
        flight.controls().rudder = clamp(2.5 * error - 0.5 * yaw_rate, -1.0, 1.0);
    }
}
