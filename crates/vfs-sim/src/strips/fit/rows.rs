//! The air fit's rows (docs/design/m7-calibration-fit.md, section 2, and its "Before code"
//! section): the acceptance reference's figures (`tests/acceptance.rs`, `reference_c172s`), each
//! measured by its channel's method in m7-calibration-policy.md, section 1, on the strips.
use std::sync::Arc;

use vfs_core::math::{DEG, hypot, norm, qnormalize, rotate, solve, unrotate};
use vfs_core::types::{
    AircraftDefinition, Controls, EnvironmentSnapshot, ForceResult, SensorFrame, SimulationState, Weather,
    neutral_controls,
};

use super::super::evaluate::{Downwash, Scratch};
use super::super::flight::{Flight, Harness, trim_strips};
use super::optimizer;
use crate::dynamics::PHYSICS_DT;
use crate::handbook::{
    FOOT, Flown, KNOT, LAT_DEG, LON_DEG, POUND, SpeedPilot, WingLeveler, kcas_to_ktas,
    msl_for_pressure_altitude, oat_deviation,
};
use crate::sensors::read_sensors;
use crate::terrain::AnalyticTerrain;
use crate::trim::{InitialCondition, create_state};

const FPM: f64 = FOOT / 60.0;
pub(super) const NM: f64 = 1852.0;
/// A US gallon of fuel an hour, kg/s, at the handbook's 6 lb a gallon.
pub(super) const GPH: f64 = 6.0 * POUND / 3600.0;
const FAR_BELOW_M: f64 = -5000.0;
pub(super) const REDLINE_RPM: f64 = 2700.0;

/// The acceptance reference's figures, ported verbatim.
pub(super) mod reference {
    /// Figure 5-3, page 5-12: power off, most rearward CG: (flaps, degrees, KCAS).
    pub(in super::super) const STALL: [(f64, f64); 3] = [(0.0, 53.0), (10.0, 50.0), (30.0, 48.0)];
    /// Figure 5-6, page 5-17: full throttle, flaps up, ISA: (KIAS, start MSL m, ft, fpm).
    pub(in super::super) const CLIMB_POH: [(f64, f64, f64, f64); 2] =
        [(74.0, -120.0, 0.0, 730.0), (72.0, 8000.0 * super::FOOT - 60.0, 8000.0, 405.0)];
    /// Section 2, the powerplant's note: the static RPM range at full throttle.
    pub(in super::super) const STATIC_RPM: (f64, f64) = (2300.0, 2400.0);
    /// Figure 5-8, page 5-20: 8,000 ft, standard temperature: (rpm, ktas, gph).
    pub(in super::super) const CRUISE_8000FT: [(f64, f64, f64); 2] =
        [(2700.0, 124.0, 10.4), (2500.0, 112.0, 8.6)];
    /// Figure 3-1, page 3-14: 68 KIAS, propeller windmilling, flaps up: 18 nm from 12,000 ft.
    pub(in super::super) const GLIDE_KIAS: f64 = 68.0;
    pub(in super::super) const GLIDE_NM_FROM_12000FT: f64 = 18.0;
    /// Figure 5-6, page 5-17: (altitude ft, KIAS, OAT °C, fpm).
    pub(in super::super) const CLIMB: [(f64, f64, f64, f64); 7] = [
        (0.0, 74.0, -20.0, 855.0),
        (0.0, 74.0, 40.0, 645.0),
        (2000.0, 73.0, 20.0, 625.0),
        (4000.0, 73.0, 0.0, 620.0),
        (6000.0, 73.0, 20.0, 450.0),
        (10000.0, 72.0, 0.0, 300.0),
        (12000.0, 72.0, -20.0, 255.0),
    ];
    /// Figure 5-8, pages 5-19 and 5-20: (altitude ft, rpm, ISA deviation °C, ktas, gph).
    pub(in super::super) const CRUISE: [(f64, f64, f64, f64, f64); 11] = [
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
}

/// A row's channel, with the policy's frozen tolerance and the reading uncertainty it states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Channel {
    Stall,
    Climb,
    LevelSpeed,
    CruiseRpm,
    FuelFlow,
    StaticRpm,
    Glide,
}

impl Channel {
    pub(super) fn unit(self) -> &'static str {
        match self {
            Channel::Stall => "KCAS",
            Channel::Climb => "fpm",
            Channel::LevelSpeed => "KTAS",
            Channel::CruiseRpm | Channel::StaticRpm => "RPM",
            Channel::FuelFlow => "gph",
            Channel::Glide => "ratio",
        }
    }

    /// u: the larger of the tolerance and the reading uncertainty (policy, sections 1 and 4). The
    /// static RPM's is half its range.
    pub(super) fn u(self, observed: f64) -> f64 {
        let (tolerance, reading) = match self {
            Channel::Stall => (3.0, 0.5),
            Channel::Climb => (0.1 * observed, 2.5),
            Channel::LevelSpeed => (1.0, 0.5),
            Channel::CruiseRpm => (75.0, 0.0),
            Channel::FuelFlow => (0.1 * observed, 0.05),
            Channel::StaticRpm => (0.5 * (reference::STATIC_RPM.1 - reference::STATIC_RPM.0), 0.0),
            Channel::Glide => (0.15 * observed, observed / 36.0),
        };
        tolerance.max(reading)
    }

    /// (prediction − observation) / u; a range row's distance outside its range over half its
    /// width, `observed` being its middle.
    pub(super) fn residual(self, observed: f64, predicted: f64) -> f64 {
        let u = self.u(observed);
        let off = predicted - observed;
        if self == Channel::StaticRpm { (off.abs() - u).max(0.0).copysign(off) / u } else { off / u }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Row {
    pub(super) source: String,
    pub(super) channel: Channel,
    pub(super) observed: f64,
}

/// What one evaluation flies or trims. It gives one row's value, or a cruise's two.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Condition {
    Stall {
        flaps: f64,
    },
    Climb {
        kias: f64,
        start_msl: f64,
        delta: f64,
    },
    StaticRpm,
    /// The fastest level flight at full throttle: its speed and fuel flow, the RPM reported.
    LevelSpeed {
        msl: f64,
        delta: f64,
    },
    /// Level flight at a speed: its RPM and fuel flow.
    Cruise {
        msl: f64,
        delta: f64,
        ktas: f64,
    },
    Glide,
}

fn cruise(source: &str, msl: f64, delta: f64, rpm: f64, ktas: f64, gph: f64) -> (Condition, Vec<Row>) {
    let full = rpm == REDLINE_RPM;
    let first = if full { (Channel::LevelSpeed, ktas) } else { (Channel::CruiseRpm, rpm) };
    let rows = [first, (Channel::FuelFlow, gph)].map(|(channel, observed)| Row {
        source: source.to_owned(),
        channel,
        observed,
    });
    let condition =
        if full { Condition::LevelSpeed { msl, delta } } else { Condition::Cruise { msl, delta, ktas } };
    (condition, rows.to_vec())
}

/// Every condition and its rows, in the acceptance reference's order.
fn conditions() -> Vec<(Condition, Vec<Row>)> {
    let one = |condition, channel, observed, source| (condition, vec![Row { source, channel, observed }]);
    let mut out = vec![];
    for (deg, kcas) in reference::STALL {
        let source = format!("figure 5-3, page 5-12: flaps {deg:.0}, bank 0");
        out.push(one(Condition::Stall { flaps: deg / 30.0 }, Channel::Stall, kcas, source));
    }
    for (kias, start_msl, ft, fpm) in reference::CLIMB_POH {
        let source = format!("figure 5-6, page 5-17: {ft:.0} ft, {kias:.0} KIAS, ISA");
        out.push(one(Condition::Climb { kias, start_msl, delta: 0.0 }, Channel::Climb, fpm, source));
    }
    let (low, high) = reference::STATIC_RPM;
    let source = format!("section 2: static, full throttle, {low:.0} to {high:.0} RPM");
    out.push(one(Condition::StaticRpm, Channel::StaticRpm, 0.5 * (low + high), source));
    for (rpm, ktas, gph) in reference::CRUISE_8000FT {
        let source = format!("figure 5-8, page 5-20: 8000 ft, {rpm:.0} RPM, ISA");
        out.push(cruise(&source, 8000.0 * FOOT, 0.0, rpm, ktas, gph));
    }
    let glide = (reference::GLIDE_NM_FROM_12000FT * NM) / (12000.0 * FOOT);
    let source = "figure 3-1, page 3-14: 68 KIAS, 18 nm from 12000 ft".to_owned();
    out.push(one(Condition::Glide, Channel::Glide, glide, source));
    for (ft, kias, oat, fpm) in reference::CLIMB {
        let delta = oat_deviation(ft, oat);
        let start_msl = msl_for_pressure_altitude(ft * FOOT, delta) - 100.0;
        let source = format!("figure 5-6, page 5-17: {ft:.0} ft, {kias:.0} KIAS, {oat:.0} C");
        out.push(one(Condition::Climb { kias, start_msl, delta }, Channel::Climb, fpm, source));
    }
    for (ft, rpm, delta, ktas, gph) in reference::CRUISE {
        let source = format!("figure 5-8, pages 5-19 and 5-20: {ft:.0} ft, {rpm:.0} RPM, ISA {delta:+.0} C");
        out.push(cruise(&source, msl_for_pressure_altitude(ft * FOOT, delta), delta, rpm, ktas, gph));
    }
    out
}

pub(super) fn rows() -> Vec<Row> {
    conditions().into_iter().flat_map(|(_, rows)| rows).collect()
}

/// A prediction, with what the report prints beside it: the trim's final residual, a
/// full-throttle row's RPM, the stall's α and its failed evaluations.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Prediction {
    pub(super) value: f64,
    pub(super) note: String,
}

/// Every row's prediction on `h`, in [`rows`]' order, on as many threads as the machine has. The
/// first row that fails, in that order, is the error.
pub(super) fn predict(h: &Harness) -> Result<Vec<Prediction>, String> {
    predict_on(h, optimizer::threads())
}

/// [`predict`] on `threads`. Each condition is measured from its own start with its own scratch,
/// and the results are put back in order, so the count changes no bit (gate F4).
pub(super) fn predict_on(h: &Harness, threads: usize) -> Result<Vec<Prediction>, String> {
    let all = conditions();
    let measured = optimizer::in_order(all.len(), threads, |i| measure(h, all[i].0, true));
    let mut out = vec![];
    for (got, (_, rows)) in measured.into_iter().zip(&all) {
        let got = got.map_err(|e| format!("{}: {e}", rows[0].source))?;
        assert_eq!(got.len(), rows.len());
        out.extend(got);
    }
    Ok(out)
}

/// Every condition measured on this thread alone, for a test that sets what's this thread's; how
/// many rows they give. The values stay here.
pub(crate) fn measured_here(h: &Harness) -> Result<usize, String> {
    conditions().into_iter().try_fold(0, |n, (condition, _)| Ok(n + measure(h, condition, true)?.len()))
}

/// The same, with each condition's kind and its rows' values given to `each` as it's measured, for
/// a test that compares two versions of the model. They aren't for printing.
pub(crate) fn each_measured_here(
    h: &Harness,
    mut each: impl FnMut(&'static str, Vec<f64>),
) -> Result<(), String> {
    for (condition, _) in conditions() {
        let kind = match condition {
            Condition::Stall { .. } => "a 1 g stall",
            Condition::Climb { .. } => "a climb",
            Condition::StaticRpm => "the static RPM",
            Condition::LevelSpeed { .. } => "a fastest level flight",
            Condition::Cruise { .. } => "a cruise",
            Condition::Glide => "the glide",
        };
        each(kind, measure(h, condition, true)?.iter().map(|p| p.value).collect());
    }
    Ok(())
}

/// The one condition whose rows' source is `source`, for F6's diagnosis.
pub(super) fn predict_only(h: &Harness, source: &str) -> Result<Vec<Prediction>, String> {
    let (condition, _) = conditions()
        .into_iter()
        .find(|(_, rows)| rows[0].source == source)
        .ok_or_else(|| format!("no row is {source}"))?;
    measure(h, condition, true)
}

pub(super) fn residuals(observed: &[f64], predicted: &[Prediction]) -> Vec<f64> {
    let rows = rows();
    assert_eq!((observed.len(), predicted.len()), (rows.len(), rows.len()));
    rows.iter().zip(observed).zip(predicted).map(|((r, o), p)| r.channel.residual(*o, p.value)).collect()
}

/// `refined`: the trims carried past `trim_strips`'s 1e-5, and the level speed solved for
/// directly. Without it, each is the acceptance harness's own method, for the port's check.
pub(super) fn measure(h: &Harness, condition: Condition, refined: bool) -> Result<Vec<Prediction>, String> {
    match condition {
        Condition::Stall { flaps } => {
            let env = air(0.0);
            let mut scratch = h.scratch();
            let s = one_g_stall(&h.a, &env, flaps, |s, c| settled_forces(h, &env, s, c, &mut scratch))?;
            let note = format!("lift peaks at {:.2} deg; failed at {:?} deg", s.alpha_deg, s.failed);
            Ok(vec![Prediction { value: s.kcas, note }])
        }
        Condition::Climb { kias, start_msl, delta } => {
            let (fpm, residual) = climb(h, kias, start_msl, delta, refined)?;
            Ok(vec![Prediction { value: fpm, note: format!("the start's trim to {residual:.1e}") }])
        }
        Condition::StaticRpm => Ok(vec![Prediction {
            value: static_rpm(h)?,
            note: "the propeller's and engine's balance".into(),
        }]),
        Condition::LevelSpeed { msl, delta } => {
            let l = if refined { fastest_level(h, msl, delta) } else { fastest_by_halves(h, msl, delta) }?;
            let tas = tas_kt(h, &air(delta), &l)?;
            steady_rows(h, &l, delta, tas, format!("{:.1} RPM", l.state.rpm))
        }
        Condition::Cruise { msl, delta, ktas } => {
            let kcas = ktas * (100.0 / kcas_to_ktas(100.0, msl, delta));
            let l = level(h, &air(delta), &at(kcas, msl), refined)?;
            let tas = tas_kt(h, &air(delta), &l)?;
            steady_rows(h, &l, delta, l.state.rpm, format!("{tas:.2} KTAS"))
        }
        Condition::Glide => {
            let (ratio, residual) = glide(h, refined)?;
            Ok(vec![Prediction { value: ratio, note: format!("the start's trim to {residual:.1e}") }])
        }
    }
}

fn tas_kt(h: &Harness, env: &EnvironmentSnapshot, l: &Level) -> Result<f64, String> {
    Ok(read_sensors(&l.state, &l.controls, env, &h.a).map_err(|e| e.to_string())?.tas / KNOT)
}

/// A steady flight's first row and its fuel flow.
fn steady_rows(
    h: &Harness,
    l: &Level,
    delta: f64,
    first: f64,
    note: String,
) -> Result<Vec<Prediction>, String> {
    let flow = h.split(&air(delta), &l.state, &l.controls).map_err(|e| e.to_string())?.fuel_flow;
    let throttle = l.controls.throttle;
    let note = format!("{note}, throttle {throttle:.4}, the trim to {:.1e}", l.residual);
    Ok(vec![Prediction { value: first, note }, Prediction { value: flow / GPH, note: String::new() }])
}

/// The acceptance harness's free air: still, the terrain 5 km below sea level.
fn air(temperature_delta: f64) -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(LAT_DEG * DEG, LON_DEG * DEG, FAR_BELOW_M)),
        weather: Weather { temperature_delta, ..Weather::default() },
        utc: 0.0,
        turbulence_seed: 1,
    }
}

/// Its level start: north at `kcas`, full fuel.
fn at(kcas: f64, altitude_msl: f64) -> InitialCondition {
    InitialCondition {
        lat: LAT_DEG * DEG,
        lon: LON_DEG * DEG,
        altitude_msl,
        heading: 0.0,
        airspeed: kcas * KNOT,
        fuel: None,
        flight_path: Some(0.0),
    }
}

// ---------------------------------------------------------------------------------------------
// Steady level flight.

/// A steady level flight, wings level but for the trim's own bank-free aileron, rudder and β.
struct Level {
    state: SimulationState,
    controls: Controls,
    /// The norm of the seven equations `trim_with` solves, at the answer.
    residual: f64,
    /// Its unknowns: α, the elevator, the [`Third`], the aileron and rudder, β and the RPM.
    x: [f64; 7],
}

/// The third unknown: the throttle at a given speed, or the speed at full throttle.
#[derive(Clone, Copy, PartialEq)]
enum Third {
    Throttle,
    Airspeed,
}

/// A trim refined to this, m/s² and rad/s², has converged.
const CONVERGED: f64 = 1e-8;

/// `trim_strips` at `p`, carried on by Newton steps until the residual stops falling.
fn level(
    h: &Harness,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    refined: bool,
) -> Result<Level, String> {
    let mut scratch = h.scratch();
    let (_, controls, t) = trim_strips(h, env, p, 0.0, &mut scratch).map_err(|e| e.to_string())?;
    if !refined {
        return Ok(Level { state: t.state, controls, residual: t.residual, x: t.x });
    }
    let l = newton(h, env, p, Third::Throttle, t.x, &mut scratch)?;
    if l.controls.throttle > 1.0 {
        return Err(format!("level flight needs a throttle of {:.4}", l.controls.throttle));
    }
    Ok(l)
}

/// The speed at which full throttle holds level flight, solved for directly. It starts from the
/// fastest trim of 150, 140 ... 80 KCAS: near the least-drag speed, a start's balance hardly moves
/// with the speed, and Newton leaves for the slow side.
fn fastest_level(h: &Harness, msl: f64, delta: f64) -> Result<Level, String> {
    let env = air(delta);
    let mut scratch = h.scratch();
    let mut last = String::new();
    for kcas in (8..=15).rev().map(|tens| f64::from(tens) * 10.0) {
        let p = at(kcas, msl);
        match trim_strips(h, &env, &p, 0.0, &mut scratch) {
            Ok((_, _, t)) => {
                let mut x = t.x;
                x[2] = p.airspeed;
                return newton(h, &env, &p, Third::Airspeed, x, &mut scratch);
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("no level flight from 80 KCAS up: {last}"))
}

/// `maximum_level_flight`, verbatim: 14 halvings of 80 to 150 KTAS on whether the trim converges.
fn fastest_by_halves(h: &Harness, msl: f64, delta: f64) -> Result<Level, String> {
    let cas_per_tas = 100.0 / kcas_to_ktas(100.0, msl, delta);
    let (mut low, mut high) = (80.0, 150.0);
    let mut fastest = Err("no level flight".to_owned());
    for _ in 0..14 {
        let middle = (low + high) / 2.0;
        match level(h, &air(delta), &at(middle * cas_per_tas, msl), false) {
            Ok(l) => {
                fastest = Ok(l);
                low = middle;
            }
            Err(_) => high = middle,
        }
    }
    fastest
}

/// The state and controls `trim_with` makes from its unknowns, in calm air at flaps 0. The third
/// is the throttle, or the calibrated airspeed at full throttle.
fn make(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    third: Third,
    x: &[f64; 7],
) -> Result<(SimulationState, Controls), String> {
    use vfs_core::fdlibm::oracle::{cos, sin};
    let (throttle, p) = match third {
        Third::Throttle => (x[2], *p),
        Third::Airspeed => (1.0, InitialCondition { airspeed: x[2], ..*p }),
    };
    let controls =
        Controls { elevator: x[1], throttle, aileron: x[3], rudder: x[4], flaps: 0.0, ..neutral_controls() };
    let tas = norm(create_state(a, env, &p, 0.0).map_err(|e| e.to_string())?.velocity);
    let mut state = create_state(a, env, &p, x[0]).map_err(|e| e.to_string())?;
    state.rpm = x[6];
    let l = &a.limits;
    state.surfaces = [x[1] * l.elevator, x[3] * l.aileron, x[4] * l.rudder, 0.0];
    let along = [tas * cos(x[0]) * cos(x[5]), tas * sin(x[5]), tas * sin(x[0]) * cos(x[5])];
    state.velocity = rotate(state.attitude, along);
    Ok((state, controls))
}

/// `trim_with`'s seven equations: the body accelerations, m/s², the angular accelerations, rad/s²,
/// and the RPM's rate over 200, the memory at its targets.
fn equations(
    h: &Harness,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    third: Third,
    x: &[f64; 7],
    scratch: &mut Scratch,
) -> Result<[f64; 7], String> {
    let (s, c) = make(&h.a, env, p, third, x)?;
    let m = h.initial_memory(env, &s, &c, scratch).map_err(|e| e.to_string())?;
    let d = h.derivatives(env, &s, &c, &m, scratch).map_err(|e| e.to_string())?;
    let acc = unrotate(s.attitude, [d[3], d[4], d[5]]);
    Ok([acc[0], acc[1], acc[2], d[10], d[11], d[12], d[14] / 200.0])
}

/// Newton on `trim_with`'s seven equations from `x`, each step halved until the residual falls,
/// until no step lowers it.
fn newton(
    h: &Harness,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    third: Third,
    mut x: [f64; 7],
    scratch: &mut Scratch,
) -> Result<Level, String> {
    let mut equations = |x: &[f64; 7]| equations(h, env, p, third, x, scratch);
    let size = |r: &[f64; 7]| hypot(r);
    let steps = [1e-5, 1e-5, if third == Third::Throttle { 1e-5 } else { 1e-3 }, 1e-5, 1e-5, 1e-5, 0.1];
    let mut r = equations(&x)?;
    for _ in 0..40 {
        let mut matrix = vec![vec![0.0; 7]; 7];
        for j in 0..7 {
            let mut near = x;
            near[j] += steps[j];
            let moved = equations(&near)?;
            for i in 0..7 {
                matrix[i][j] = (moved[i] - r[i]) / steps[j];
            }
        }
        let delta = solve(&matrix, &r.map(|v| -v)).map_err(|e| format!("{e:?}"))?;
        let mut better = None;
        let mut fraction = 1.0;
        while better.is_none() && fraction >= 1.0 / 128.0 {
            let trial: [f64; 7] = std::array::from_fn(|i| x[i] + fraction * delta[i]);
            // A trial outside the model's reach is a step too long, not the row's failure.
            better = equations(&trial).ok().filter(|t| size(t) < size(&r)).map(|t| (trial, t));
            fraction /= 2.0;
        }
        let Some(next) = better else { break };
        (x, r) = next;
    }
    let residual = size(&r);
    if residual > CONVERGED || residual.is_nan() {
        return Err(format!("level flight doesn't solve: its residual stops at {residual:.1e}"));
    }
    let (state, controls) = make(&h.a, env, p, third, &x)?;
    Ok(Level { state, controls, residual, x })
}

// ---------------------------------------------------------------------------------------------
// The stall, the static run-up, and the flights.

/// The strips' forces at `s`, their memory at its targets there.
fn settled_forces(
    h: &Harness,
    env: &EnvironmentSnapshot,
    s: &SimulationState,
    c: &Controls,
    scratch: &mut Scratch,
) -> Result<ForceResult, String> {
    let s = SimulationState { attitude: qnormalize(s.attitude).map_err(|e| e.to_string())?, ..s.clone() };
    let m = h.initial_memory(env, &s, c, scratch).map_err(|e| e.to_string())?;
    h.forces(env, &s, c, Downwash::Lagged(&m), scratch).map(|(f, _)| f).map_err(|e| e.to_string())
}

struct Stall {
    kcas: f64,
    /// The α of the greatest trimmed lift.
    alpha_deg: f64,
    /// Every α with an evaluation that failed.
    failed: Vec<f64>,
}

/// `trimmed_stall_kcas`: the 1 g stall speed from the greatest trimmed lift, α from 0° to 24° by
/// 0.25°, the elevator by 40 halvings. An α whose moment the elevator can't zero is skipped; one
/// where an evaluation fails is counted, and fails the row at or below 2° past the peak.
fn one_g_stall(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    flaps: f64,
    mut forces: impl FnMut(&SimulationState, &Controls) -> Result<ForceResult, String>,
) -> Result<Stall, String> {
    let mut evaluate = |alpha: f64, elevator: f64| -> Result<ForceResult, String> {
        let start = InitialCondition { flight_path: None, ..at(60.0, 1500.0) };
        let mut state = create_state(a, env, &start, alpha).map_err(|e| e.to_string())?;
        state.rpm = 1000.0;
        state.surfaces = [elevator * a.limits.elevator, 0.0, 0.0, flaps * a.limits.flaps];
        forces(&state, &neutral_controls())
    };
    // The lift coefficient and the mass at an α, or None where the elevator can't trim it.
    let mut trimmed = |alpha: f64| -> Result<Option<(f64, f64)>, String> {
        let (mut low, mut high) = (-1.0, 1.0);
        if evaluate(alpha, low)?.moment[1] > 0.0 || evaluate(alpha, high)?.moment[1] < 0.0 {
            return Ok(None);
        }
        for _ in 0..40 {
            let middle = (low + high) / 2.0;
            if evaluate(alpha, middle)?.moment[1] > 0.0 {
                high = middle;
            } else {
                low = middle;
            }
        }
        let f = evaluate(alpha, (low + high) / 2.0)?;
        let lift = -f.force[2] * alpha.cos() + f.force[0] * alpha.sin();
        Ok(Some((lift / (f.dynamic_pressure * a.wing_area), f.mass)))
    };
    let (mut best, mut mass, mut alpha_deg, mut failed) = (0.0f64, 0.0, 0.0, vec![]);
    for step in 0..=96 {
        let deg = f64::from(step) * 0.25;
        match trimmed(deg * DEG) {
            Ok(Some((cl, m))) => {
                if cl > best {
                    alpha_deg = deg;
                }
                best = best.max(cl);
                mass = m;
            }
            Ok(None) => {}
            Err(_) => failed.push(deg),
        }
    }
    if best <= 0.0 {
        return Err("no angle of attack trims with lift".into());
    }
    if let Some(deg) = failed.iter().find(|deg| **deg <= alpha_deg + 2.0) {
        return Err(format!("the evaluation fails at {deg} deg, the lift's peak being at {alpha_deg} deg"));
    }
    let kcas = ((2.0 * mass * 9.80665) / (1.225 * a.wing_area * best)).sqrt() / KNOT;
    Ok(Stall { kcas, alpha_deg, failed })
}

/// The RPM at which the propeller's torque and the friction take all of the engine's, standing at
/// sea level ISA at full throttle: no airframe or ground term is in the RPM's rate.
pub(super) fn static_rpm(h: &Harness) -> Result<f64, String> {
    let env = air(0.0);
    let start = create_state(&h.a, &env, &at(0.0, 0.0), 0.0).map_err(|e| e.to_string())?;
    let c = Controls { throttle: 1.0, ..neutral_controls() };
    let rate = |rpm: f64| {
        let s = SimulationState { rpm, ..start.clone() };
        h.split(&env, &s, &c).map(|f| f.rpm_derivative).map_err(|e| e.to_string())
    };
    let (mut low, mut high) = (1000.0, 3300.0);
    if rate(low)? <= 0.0 || rate(high)? >= 0.0 {
        return Err("no static balance from 1,000 to 3,300 RPM".into());
    }
    for _ in 0..60 {
        let middle = (low + high) / 2.0;
        if rate(middle)? > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    Ok((low + high) / 2.0)
}

/// The acceptance harness's `Flight` on the strips' tick.
pub(super) struct Airborne<'a> {
    h: &'a Harness,
    env: EnvironmentSnapshot,
    flight: Flight,
    pub(super) controls: Controls,
    scratch: Scratch,
}

impl Flown for Airborne<'_> {
    fn sensors(&self) -> SensorFrame {
        read_sensors(&self.flight.state, &self.controls, &self.env, &self.h.a).expect("read_sensors")
    }
    fn state(&self) -> &SimulationState {
        &self.flight.state
    }
    fn controls(&mut self) -> &mut Controls {
        &mut self.controls
    }
}

impl<'a> Airborne<'a> {
    /// `Flight::trimmed`, with the trim's residual.
    pub(super) fn trimmed(
        h: &'a Harness,
        kcas: f64,
        msl: f64,
        delta: f64,
        refined: bool,
    ) -> Result<(Self, f64), String> {
        let env = air(delta);
        let l = level(h, &env, &at(kcas, msl), refined)?;
        let mut scratch = h.scratch();
        let memory =
            h.initial_memory(&env, &l.state, &l.controls, &mut scratch).map_err(|e| e.to_string())?;
        let flight = Flight { state: l.state, memory };
        Ok((Airborne { h, env, flight, controls: l.controls, scratch }, l.residual))
    }

    /// The engine's fuel flow now, kg/s.
    pub(super) fn fuel_flow(&self) -> Result<f64, String> {
        let split = self.h.split(&self.env, &self.flight.state, &self.controls);
        split.map(|s| s.fuel_flow).map_err(|e| e.to_string())
    }

    pub(super) fn fly_with(&mut self, seconds: f64, mut pilot: impl FnMut(&mut Self)) -> Result<(), String> {
        for _ in 0..(seconds * 120.0).round() as usize {
            pilot(self);
            self.flight = self
                .h
                .tick(&self.env, &self.flight, &self.controls, &mut self.scratch, PHYSICS_DT)
                .map_err(|e| format!("the tick at {:.4} s: {e}", self.flight.state.time))?;
        }
        Ok(())
    }
}

/// `full_throttle_climb`, fpm, with the start's trim residual: 25 s to settle, 20 s measured.
fn climb(h: &Harness, kias: f64, start_msl: f64, delta: f64, refined: bool) -> Result<(f64, f64), String> {
    let (mut flight, residual) = Airborne::trimmed(h, kias, start_msl, delta, refined)?;
    let c = flight.controls;
    let mut pilot = SpeedPilot::new(kias * KNOT, flight.sensors().pitch + 0.08, c.elevator);
    let wings = WingLeveler { base_aileron: c.aileron, base_rudder: c.rudder };
    flight.controls.throttle = 1.0;
    let mut hold = |f: &mut Airborne| {
        f.controls.elevator = pilot.elevator(f);
        wings.apply(f);
    };
    flight.fly_with(25.0, &mut hold)?;
    let before = flight.sensors().msl;
    flight.fly_with(20.0, &mut hold)?;
    Ok(((flight.sensors().msl - before) / 20.0 / FPM, residual))
}

/// The glide's ratio, with the start's trim residual: 30 s to settle, 60 s measured.
fn glide(h: &Harness, refined: bool) -> Result<(f64, f64), String> {
    let kias = reference::GLIDE_KIAS;
    let (mut flight, residual) = Airborne::trimmed(h, kias, 2000.0, 0.0, refined)?;
    let start = flight.flight.state.position;
    let c = flight.controls;
    let mut pilot = SpeedPilot::new(kias * KNOT, flight.sensors().pitch - 0.1, c.elevator);
    let wings = WingLeveler { base_aileron: c.aileron, base_rudder: c.rudder };
    flight.controls.throttle = 0.0;
    let mut hold = |f: &mut Airborne| {
        f.controls.elevator = pilot.elevator(f);
        wings.apply(f);
    };
    flight.fly_with(30.0, &mut hold)?;
    let (distance, msl) = (flight.distance_from(start), flight.sensors().msl);
    flight.fly_with(60.0, &mut hold)?;
    Ok(((flight.distance_from(start) - distance) / (msl - flight.sensors().msl), residual))
}

/// Every steady row's flight on `h`, for the report's forces.
pub(super) fn steady(
    h: &Harness,
) -> Result<Vec<(String, EnvironmentSnapshot, SimulationState, Controls)>, String> {
    let mut out = vec![];
    for (condition, rows) in conditions() {
        let (env, l) = match condition {
            Condition::LevelSpeed { msl, delta } => (air(delta), fastest_level(h, msl, delta)?),
            Condition::Cruise { msl, delta, ktas } => {
                let kcas = ktas * (100.0 / kcas_to_ktas(100.0, msl, delta));
                (air(delta), level(h, &air(delta), &at(kcas, msl), true)?)
            }
            _ => continue,
        };
        out.push((rows[0].source.clone(), env, l.state, l.controls));
    }
    Ok(out)
}

mod tests {
    use super::super::super::flight::{LEAST_ADVANCE, with_legacy_forces};
    use super::super::{estimates, overlaid};
    use super::*;
    use crate::aerodynamics::evaluate_forces;
    use crate::handbook::poh_aircraft;

    fn at_the_estimates() -> Harness {
        overlaid(poh_aircraft(), &estimates()).expect("the overlay builds")
    }

    /// The acceptance harness's own values on the legacy, printed from it once with `{:?}`, in
    /// [`conditions`]' order, the static RPM's place left at 0: its row isn't flown here.
    const ACCEPTANCE: [&[f64]; 27] = [
        &[54.47065567966906],
        &[52.35573296079434],
        &[48.98187577458112],
        &[760.9187976519511],
        &[416.335285206758],
        &[],
        &[124.72246176862419, 10.276163182644977],
        &[2469.7702147354216, 8.440677249861212],
        &[9.321826115955124],
        &[902.7174428769013],
        &[670.4459269714401],
        &[641.4215370745023],
        &[618.2775704197468],
        &[452.87188056372395],
        &[316.5030295549943],
        &[270.5210167364635],
        &[2536.371495720858, 10.224750819775451],
        &[2492.5542413182575, 9.390138082390635],
        &[2267.3690091670383, 7.632165752461088],
        &[2488.221417054449, 8.95401109282345],
        &[2270.496461154333, 7.366144090221394],
        &[125.85315769391524, 10.924279741065979],
        &[123.39789855371016, 9.705349406733205],
        &[122.46809132504619, 9.59291859390558],
        &[2472.336573444537, 8.115518848607385],
        &[2625.3528612116916, 8.849707661981817],
        &[2463.530790225911, 7.7389814478626135],
    ];

    /// Gate LT2 (m7-low-speed-thrust.md): the air fit's rows, on the frozen air file, don't see the
    /// standing thrust's factor. Each condition's values with it at 1.9 are those at 1 to the bit, and
    /// what they flew never came under the V/nD where it starts. The static RPM's row stands still, and
    /// it reads the propeller's power alone.
    #[test]
    #[ignore = "gate LT2: m7-low-speed-thrust.md; by hand, in release"]
    fn lt2_the_air_s_rows_don_t_see_the_standing_thrust() {
        use crate::strips::calibrated::{AIR, pinned};
        let air = pinned(AIR).expect("the frozen air file");
        println!("{}\nthe rows | the same to the bit | the least V/nD", air.record);
        let conditions = conditions();
        let flown = |i: usize| {
            let (condition, rows) = &conditions[i];
            let [plain, more] = [1.0, 1.9].map(|standing| {
                let mut h = pinned(AIR).expect("the frozen air file").harness;
                h.propeller.standing_thrust_factor = standing;
                LEAST_ADVANCE.with(|least| least.set(f64::INFINITY));
                let values = measure(&h, *condition, true).expect("the row flies");
                let bits: Vec<u64> = values.iter().map(|p| p.value.to_bits()).collect();
                (bits, LEAST_ADVANCE.with(|least| least.get()))
            });
            let moving = !matches!(condition, Condition::StaticRpm);
            (rows[0].source.clone(), plain.0 == more.0, moving, plain.1.min(more.1))
        };
        let all = optimizer::in_order(conditions.len(), optimizer::threads(), flown);
        for (source, same, _, least) in &all {
            println!("{source} | {same} | {least:.4}");
        }
        let seen: Vec<_> =
            all.iter().filter(|(_, same, moving, least)| !same || (*moving && *least < 0.42)).collect();
        assert!(seen.is_empty(), "{seen:?}");
    }

    /// The port flies the acceptance harness's rows: with the legacy's forces in the strips'
    /// place, every stall, climb, cruise, level speed and the glide equal its values to the bit.
    #[test]
    fn the_rows_methods_are_the_acceptance_harness_s() {
        // Compared where the values came from: some methods use the platform's sine. Elsewhere the
        // test compiles, so the Windows and macOS lints see what it uses, and returns.
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            eprintln!("the values were printed on x86_64 Linux; not run here");
            return;
        }
        let h = at_the_estimates();
        let mut wrong = vec![];
        for ((condition, rows), want) in conditions().into_iter().zip(ACCEPTANCE) {
            let got: Vec<f64> = match condition {
                Condition::StaticRpm => continue,
                Condition::Stall { flaps } => {
                    let env = air(0.0);
                    let legacy = |s: &SimulationState, c: &Controls| {
                        evaluate_forces(s, c, &env, &h.a).map_err(|e| e.to_string())
                    };
                    vec![one_g_stall(&h.a, &env, flaps, legacy).expect("a stall").kcas]
                }
                _ => {
                    let run = with_legacy_forces(|| measure(&h, condition, false));
                    run.expect("the legacy flies its row").iter().map(|p| p.value).collect()
                }
            };
            if got.iter().map(|x| x.to_bits()).ne(want.iter().map(|x| x.to_bits())) {
                wrong.push(format!("{}: {got:?}, want {want:?}", rows[0].source));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Items 1 and 2's checks, before F6 runs: the level speed solved for directly agrees with
    /// the bisection to 0.01 kt on every full-throttle row, and the static balance with the
    /// acceptance harness's run-up to 2 RPM.
    #[test]
    fn the_direct_solves_agree_with_the_methods_they_replace() {
        let h = at_the_estimates();
        let mut seen = 0;
        for (condition, rows) in conditions() {
            let Condition::LevelSpeed { msl, delta } = condition else { continue };
            seen += 1;
            let direct = fastest_level(&h, msl, delta).unwrap();
            let halves = fastest_by_halves(&h, msl, delta).unwrap();
            let [a, b] = [&direct, &halves].map(|l| tas_kt(&h, &air(delta), l).unwrap());
            eprintln!("{}: {a:.5} KTAS directly, {b:.5} by halves", rows[0].source);
            assert!((a - b).abs() < 0.01, "{}: {a} and {b}", rows[0].source);
        }
        assert_eq!(seen, 4);
        let (balance, run_up) = (static_rpm(&h).unwrap(), crate::ground::static_run_up_rpm());
        eprintln!("static: {balance:.3} RPM by the balance, {run_up:.3} by the run-up");
        assert!((balance - run_up).abs() < 2.0, "{balance} and {run_up}");
    }

    /// At the trim's own unknowns the tool's equations are the trim's, and refining it lowers the
    /// residual by moving the unknowns a little.
    #[test]
    fn the_refined_trim_solves_the_trim_s_equations() {
        let h = at_the_estimates();
        let (env, p) = (air(0.0), at(100.0, 2000.0));
        let mut scratch = h.scratch();
        let (_, _, t) = trim_strips(&h, &env, &p, 0.0, &mut scratch).unwrap();
        let there = hypot(&equations(&h, &env, &p, Third::Throttle, &t.x, &mut scratch).unwrap());
        assert_eq!(there.to_bits(), t.residual.to_bits());
        let l = level(&h, &env, &p, true).unwrap();
        eprintln!("the trim's residual {:.2e}, refined {:.2e}", t.residual, l.residual);
        assert!(l.residual <= CONVERGED && (l.state.rpm - t.state.rpm).abs() < 0.1);
    }

    /// `trim_strips` accepts a residual up to 1e-3, so it trims a little past the fastest level
    /// flight, its throttle held at 1. The refined trim finds the throttle that flight needs.
    #[test]
    fn a_speed_past_full_throttle_s_is_refused() {
        let h = at_the_estimates();
        let msl = 8000.0 * FOOT;
        let kcas = fastest_level(&h, msl, 0.0).unwrap().x[2] / KNOT;
        let past = |kt: f64, refined| level(&h, &air(0.0), &at(kcas + kt, msl), refined);
        assert!(past(0.003, false).is_ok(), "the trim alone accepts it");
        let why = past(0.003, true).err().expect("past full throttle");
        assert!(why.starts_with("level flight needs a throttle of 1.0"), "{why}");
        let below = past(-0.5, true).unwrap();
        assert!((0.98..1.0).contains(&below.controls.throttle), "{}", below.controls.throttle);
    }

    /// Item 6: an α that fails up to 2° past the lift's peak fails the row; past that it's
    /// counted; and an α the elevator can't trim is skipped, as the method has it.
    #[test]
    fn a_stall_row_fails_only_where_its_peak_could_move() {
        let h = at_the_estimates();
        let env = air(0.0);
        let stall = |fails: &dyn Fn(f64) -> bool| {
            one_g_stall(&h.a, &env, 0.0, |s, c| {
                let f = evaluate_forces(s, c, &env, &h.a).unwrap();
                if fails((f.alpha / DEG * 4.0).round() / 4.0) { Err("planted".into()) } else { Ok(f) }
            })
        };
        let whole = stall(&|_| false).unwrap();
        assert!(whole.failed.is_empty());
        let edge = whole.alpha_deg + 2.0;
        let past = stall(&|deg| deg > edge).unwrap();
        assert_eq!((past.kcas, past.failed.len()), (whole.kcas, ((24.0 - edge) * 4.0).round() as usize));
        assert!(stall(&|deg| deg == edge).is_err());
        assert!(stall(&|deg| deg == 0.0).is_err());
    }

    /// A row whose flight doesn't exist is an error that names it, never a value.
    #[test]
    fn a_row_that_cannot_fly_fails_by_name() {
        let mut p = estimates();
        (p[0], p[2], p[5]) = (2.5, 0.6, 0.8);
        let e = predict(&overlaid(poh_aircraft(), &p).unwrap()).unwrap_err();
        eprintln!("{e}");
        assert!(e.starts_with("figure 5-"), "{e}");
    }

    /// A refinement that doesn't reach the equations' answer is an error, never a value: from 30 to
    /// 45 KCAS the wing can't carry the weight, from an unknowns' start that flies at 100. Some
    /// speeds end at a singular matrix, and at least one at the residual's own check.
    #[test]
    fn a_trim_that_does_not_solve_is_refused() {
        let h = at_the_estimates();
        let env = air(0.0);
        let mut scratch = h.scratch();
        let (_, _, t) = trim_strips(&h, &env, &at(100.0, 2000.0), 0.0, &mut scratch).unwrap();
        let whys = [30.0, 35.0, 40.0, 45.0].map(|kcas| {
            let slow = newton(&h, &env, &at(kcas, 2000.0), Third::Throttle, t.x, &mut scratch);
            slow.err().unwrap_or_else(|| panic!("a trim at {kcas} KCAS"))
        });
        eprintln!("{whys:?}");
        let stops = |why: &String| why.starts_with("level flight doesn't solve: its residual stops at");
        assert!(whys.iter().any(stops), "{whys:?}");
    }

    /// The ported figures are the acceptance harness's own, read from its source.
    #[test]
    fn the_figures_are_the_acceptance_reference_s() {
        let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/acceptance.rs"));
        let figures = |name: &str| -> Vec<f64> {
            let start = format!("pub const {name}: ");
            assert_eq!(source.matches(&start).count(), 1, "{name}");
            let line = source.split(&start).nth(1).unwrap().split(';').skip_while(|p| !p.contains('='));
            let value = line.take(1).collect::<String>();
            let value = value.split_once('=').unwrap().1.to_owned();
            value.split(['(', ')', '[', ']', ',', ' ', '\n']).filter_map(|w| w.parse().ok()).collect()
        };
        let one = |name: &str| -> f64 {
            let v = figures(name);
            assert_eq!(v.len(), 1, "{name}: {v:?}");
            v[0]
        };
        let stall = ["UP", "10", "30"].map(|f| one(&format!("STALL_KCAS_FLAPS_{f}_BANK0")));
        assert_eq!(reference::STALL.map(|(_, kcas)| kcas), stall);
        assert_eq!(reference::STALL.map(|(deg, _)| deg), [0.0, 10.0, 30.0]);
        let climb = ["SEA_LEVEL", "AT_8000FT"]
            .map(|at| (one(&format!("CLIMB_{at}_KIAS")), one(&format!("CLIMB_{at}_FPM"))));
        assert_eq!(reference::CLIMB_POH.map(|(kias, _, _, fpm)| (kias, fpm)), climb);
        assert_eq!(reference::STATIC_RPM, (one("STATIC_RPM_MIN"), one("STATIC_RPM_MAX")));
        assert_eq!(reference::GLIDE_KIAS, one("GLIDE_KIAS"));
        assert_eq!(reference::GLIDE_NM_FROM_12000FT, one("GLIDE_GROUND_NM_FROM_12000FT"));
        // The original's second column is the percent power, which isn't a row.
        let cruise = reference::CRUISE_8000FT.map(|(rpm, ktas, gph)| [rpm, ktas, gph]);
        let original = figures("CRUISE_8000FT");
        assert_eq!(original.len(), 8);
        let kept: Vec<f64> =
            original.iter().enumerate().filter(|(i, _)| i % 4 != 1).map(|(_, x)| *x).collect();
        assert_eq!(cruise.concat(), kept);
        assert_eq!(reference::CLIMB.map(|(a, b, c, d)| [a, b, c, d]).concat(), figures("CLIMB"));
        assert_eq!(reference::CRUISE.map(|(a, b, c, d, e)| [a, b, c, d, e]).concat(), figures("CRUISE"));
    }

    #[test]
    fn the_rows_are_the_training_subset_s_with_the_policy_s_weights() {
        let rows = rows();
        let count = |c| rows.iter().filter(|r| r.channel == c).count();
        let counts = [
            Channel::Stall,
            Channel::Climb,
            Channel::LevelSpeed,
            Channel::CruiseRpm,
            Channel::FuelFlow,
            Channel::StaticRpm,
            Channel::Glide,
        ]
        .map(count);
        assert_eq!((rows.len(), counts), (40, [3, 9, 4, 9, 13, 1, 1]));
        // The policy: the tolerance is the larger in every row.
        assert_eq!(Channel::Climb.u(255.0), 25.5);
        assert_eq!(Channel::FuelFlow.u(7.4), 0.1 * 7.4);
        assert_eq!(Channel::Glide.u(9.0), 0.15 * 9.0);
        let s = |rpm| Channel::StaticRpm.residual(2350.0, rpm);
        assert_eq!([s(2300.0), s(2333.0), s(2400.0), s(2425.0), s(2250.0)], [0.0, 0.0, 0.0, 0.5, -1.0]);
        assert_eq!(Channel::Climb.residual(500.0, 475.0), -0.5);
    }
}
