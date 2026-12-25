//! The legacy evaluator as the strips' comparisons see it (m7-strip-step2.md, gate E's item 3
//! and "The legacy comparison"), and the strips at the same point.
//!
//! - The trainer at zero thrust (rpm 0, throttle 0) in still air at sea level's standard
//!   density, with the terrain 10 km below: no gear touches, and the legacy's ground effect is
//!   gone (its factor is 1 − 5 × 10⁻⁹ there).
//! - Fuel 0, so the CG is the dry CG, where the profile's body drag acts. The legacy takes
//!   moments about its CG; the strips' moment is moved there.
//! - The legacy's pitch buffet past its stall onset (±0.0015 stall² in Cm, varying with time) is
//!   taken out of its moment, so a comparison sees its aerodynamics alone.
//! - Commands are the legacy's: −1 to 1, the flaps 0 to 1. Rates are body rates, rad/s.
use std::sync::Arc;
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::{
    geodesy::EARTH_RATE,
    math::{DEG, Vec3, add, cross, rotate, sub, unrotate},
    types::{AircraftDefinition, Controls, EnvironmentSnapshot, SimulationState, Weather},
};

use super::cases::{DENSITY, SPEED};
use super::checks::coefficients;
use super::evaluate::{Commands, Input, Output, Scratch, Settings, evaluate};
use super::flight::Harness;
use super::geometry::Prepared;
use crate::{
    aerodynamics::{evaluate_forces_internal, mass_properties},
    aircraft::trainer,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state},
};

/// A flight point at 40 m/s: the air's angles, the body rates and the legacy's commands.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Point {
    pub(crate) alpha_deg: f64,
    pub(crate) beta_deg: f64,
    pub(crate) rates: Vec3,
    pub(crate) elevator: f64,
    pub(crate) aileron: f64,
    pub(crate) rudder: f64,
    pub(crate) trim: f64,
    pub(crate) flaps: f64,
}

impl Point {
    /// The CG's velocity through the air, body axes.
    pub(crate) fn velocity(&self) -> Vec3 {
        let (a, b) = (self.alpha_deg * DEG, self.beta_deg * DEG);
        [
            SPEED * fdlibm::cos(a) * fdlibm::cos(b),
            SPEED * fdlibm::sin(b),
            SPEED * fdlibm::sin(a) * fdlibm::cos(b),
        ]
    }

    pub(crate) fn commands(&self) -> Commands {
        Commands {
            elevator: self.elevator,
            aileron: self.aileron,
            rudder: self.rudder,
            trim: self.trim,
            flaps: self.flaps,
        }
    }
}

/// The coefficients and the warning an evaluator gives at a point: CX, CY, CZ over q S, Cl and
/// Cn over q S b, Cm over q S c̄, about the CG; the warning in [0, 1].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sample {
    pub(crate) c: [f64; 6],
    pub(crate) warning: f64,
}

/// The legacy evaluator on the trainer, as the module's header sets it up.
pub(crate) struct Legacy {
    pub(crate) a: AircraftDefinition,
    env: EnvironmentSnapshot,
    s: SimulationState,
    c: Controls,
}

impl Legacy {
    pub(crate) fn new() -> Legacy {
        let a = trainer();
        let (lat, lon) = (40.05 * DEG, -75.0 * DEG);
        let env = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(lat, lon, -10_000.0)),
            weather: Weather::default(),
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let initial = InitialCondition {
            lat,
            lon,
            altitude_msl: 0.0,
            airspeed: SPEED,
            fuel: Some(0.0),
            ..Default::default()
        };
        let mut s = create_state(&a, &env, &initial, 0.0).expect("a state");
        s.rpm = 0.0;
        let c = Controls { throttle: 0.0, ..vfs_core::types::neutral_controls() };
        Legacy { a, env, s, c }
    }

    /// The dry CG, where the legacy takes moments.
    pub(crate) fn cg(&self) -> Vec3 {
        mass_properties(&self.a, self.s.fuel).cg
    }

    /// The legacy's static thrust at 2,700 RPM, N: its propeller at full throttle and rest in
    /// still air at sea level (m7-strip-step3.md, gate 5 item 2 and gate W item 5).
    pub(crate) fn static_thrust(&self) -> f64 {
        let (s, c) = self.static_state();
        let f = evaluate_forces_internal(&s, &c, &self.env, &self.a).expect("the legacy's forces");
        assert!((f.atmosphere.density - DENSITY).abs() < 1e-3, "sea level: {}", f.atmosphere.density);
        f.thrust
    }

    /// [`Legacy::static_thrust`]'s state and controls.
    fn static_state(&self) -> (SimulationState, Controls) {
        let mut s = self.s.clone();
        s.rpm = 2700.0;
        s.velocity = [0.0; 3];
        s.omega = unrotate(s.attitude, EARTH_RATE);
        (s, Controls { throttle: 1.0, ..self.c })
    }

    /// The static thrust of `h`'s propeller, its factor applied: the legacy's own, to the bit,
    /// where the factor is 1 (m7-calibration-gates-rerun.md, section 4).
    pub(crate) fn static_thrust_of(&self, h: &Harness) -> f64 {
        let (s, c) = self.static_state();
        h.split(&self.env, &s, &c).expect("the split's forces").thrust
    }

    /// The legacy's force and moment about its CG, body axes, and its thrust, at a body velocity
    /// through the air with no rotation, the propeller at `rpm` and full throttle, and an
    /// elevator command (step 3's reported runs).
    pub(crate) fn loads(&self, velocity: Vec3, rpm: f64, elevator: f64) -> (Vec3, Vec3, f64) {
        let mut s = self.s.clone();
        s.rpm = rpm;
        s.velocity = rotate(s.attitude, velocity);
        s.omega = unrotate(s.attitude, EARTH_RATE);
        s.surfaces = [elevator * self.a.limits.elevator, 0.0, 0.0, 0.0];
        let c = Controls { throttle: 1.0, ..self.c };
        let f = evaluate_forces_internal(&s, &c, &self.env, &self.a).expect("the legacy's forces");
        (f.force, f.moment, f.thrust)
    }

    /// The dry mass, kg.
    pub(crate) fn mass(&self) -> f64 {
        mass_properties(&self.a, self.s.fuel).mass
    }

    pub(crate) fn sample(&self, x: &Point) -> Sample {
        let mut s = self.s.clone();
        s.velocity = rotate(s.attitude, x.velocity());
        s.omega = add(x.rates, unrotate(s.attitude, EARTH_RATE));
        let l = &self.a.limits;
        s.surfaces = [x.elevator * l.elevator, x.aileron * l.aileron, x.rudder * l.rudder, x.flaps * l.flaps];
        let c = Controls { trim: x.trim, ..self.c };
        let f = evaluate_forces_internal(&s, &c, &self.env, &self.a).expect("the legacy's forces");
        assert!(
            (f.alpha - x.alpha_deg * DEG).abs() < 1e-9 && (f.beta - x.beta_deg * DEG).abs() < 1e-9,
            "the legacy sees α {} and β {}",
            f.alpha / DEG,
            f.beta / DEG
        );
        assert_eq!(f.thrust, 0.0, "zero thrust");
        assert!((f.atmosphere.density - DENSITY).abs() < 1e-3, "sea level: {}", f.atmosphere.density);
        let (q, a) = (f.dynamic_pressure, &self.a);
        let mut moment = f.moment;
        // The buffet, as the legacy adds it.
        moment[1] -= f.stall
            * f.stall
            * q
            * a.wing_area
            * a.chord
            * 0.0015
            * fdlibm::sin(39.0 * s.time + f64::from(s.rng) * 0.0001);
        let (qs, qsb, qsc) = (q * a.wing_area, q * a.wing_area * a.wing_span, q * a.wing_area * a.chord);
        Sample {
            c: [
                f.force[0] / qs,
                f.force[1] / qs,
                f.force[2] / qs,
                moment[0] / qsb,
                moment[1] / qsc,
                moment[2] / qsb,
            ],
            warning: f.stall,
        }
    }
}

/// The strips at a point, their moment moved to `cg`, the legacy's.
pub(crate) fn strips(
    p: &Prepared,
    settings: &Settings,
    scratch: &mut Scratch,
    cg: Vec3,
    x: &Point,
) -> Sample {
    let input = Input {
        point: cg,
        velocity: x.velocity(),
        rates: x.rates,
        density: DENSITY,
        commands: x.commands(),
        ground: None,
        thrust_n: 0.0,
        gradient: None,
    };
    let mut out: Output = evaluate(p, settings, &input, scratch);
    out.moment = sub(out.moment, cross(cg, out.force));
    Sample { c: coefficients(p, &out, 0.5 * DENSITY * SPEED * SPEED), warning: out.warning }
}
