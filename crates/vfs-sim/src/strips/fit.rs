//! M7 slice 4 step 3's fitting tool (docs/design/m7-calibration-fit.md): the nine parameters,
//! the overlay that applies them to a copy of the trainer and its strip profile, and the
//! optimizer. Test-only, and nothing here changes the legacy's definition or its code.
//!
//! The real fit waits for the holder's selection hash (step 2). Until then no handbook row enters
//! this but the training rows' conditions.
use std::collections::BTreeSet;

use vfs_core::flight_model::{
    LiftingSurfaceKind, PropellerFactorsDefinition, SectionPolarDefinition, StripAerodynamicsDefinition,
    StripControl,
};
use vfs_core::math::{DEG, smoothstep};
use vfs_core::types::AircraftDefinition;

use super::flight::{FlightError, Harness};
use super::profile;
use super::section::Polar;

pub(crate) mod held_out;
pub(crate) mod optimizer;
pub(crate) mod real;
pub(crate) mod report;
mod rows;
mod runs;
use optimizer::Bounded;
pub(crate) use rows::{each_measured_here, measured_here};

/// Section 2's table, in its order: A1 to A9.
const NAMES: [&str; 9] = [
    "A1 wing profile drag",
    "A2 tail and fin profile drag",
    "A3 body drag area, m2",
    "A4 wing cl_max",
    "A5 flaps cl_max increment",
    "A6 propeller thrust",
    "A7 propeller power",
    "A8 induction exponent",
    "A9 pumping fraction",
];
const PARAMETERS: [Bounded; 9] = [
    Bounded { estimate: 1.0, low: 0.8, high: 2.5, sigma: 0.5 },
    Bounded { estimate: 1.0, low: 0.8, high: 2.5, sigma: 0.5 },
    Bounded { estimate: 0.19, low: 0.10, high: 0.60, sigma: 0.15 },
    Bounded { estimate: 1.0, low: 0.85, high: 1.15, sigma: 0.08 },
    Bounded { estimate: 1.0, low: 0.7, high: 1.3, sigma: 0.15 },
    Bounded { estimate: 1.0, low: 0.8, high: 1.2, sigma: 0.1 },
    Bounded { estimate: 1.0, low: 0.8, high: 1.2, sigma: 0.1 },
    Bounded { estimate: 0.94, low: 0.7, high: 1.2, sigma: 0.15 },
    Bounded { estimate: 0.1, low: 0.0, high: 0.2, sigma: 0.05 },
];

/// Gate F5's p*: each parameter at its estimate plus 0.3 of the way to its upper bound.
pub(crate) fn known() -> Values {
    PARAMETERS.map(|b| b.estimate + 0.3 * (b.high - b.estimate))
}

/// The width past each peak over which a table's factor falls back to 1.
const FALL: f64 = 10.0 * DEG;

/// The parameters' values, in [`NAMES`]'s order.
pub(crate) type Values = [f64; 9];

pub(crate) fn estimates() -> Values {
    PARAMETERS.map(|p| p.estimate)
}

/// `polar`'s columns as the evaluator reads them, for its peaks.
fn read(polar: &SectionPolarDefinition) -> Result<Polar, FlightError> {
    Polar::new(&polar.alpha_rad, &polar.cl, &polar.cd, &polar.cm_quarter_chord).map_err(FlightError::Prepare)
}

/// cd′ = cd (1 + (k − 1) w): w is 1 from the polar's negative peak to its positive one, and
/// falls by smoothstep to 0 over the next 10° past each (section 3).
fn scale_drag(polar: &mut SectionPolarDefinition, k: f64) -> Result<(), FlightError> {
    let peaks = read(polar)?;
    for (alpha, cd) in polar.alpha_rad.iter().zip(&mut polar.cd) {
        let past = (alpha - peaks.alpha_max).max(peaks.alpha_min - alpha).max(0.0);
        *cd *= 1.0 + (k - 1.0) * (1.0 - smoothstep(0.0, FALL, past));
    }
    Ok(())
}

/// cl′ = cl (1 + (k − 1) s): s rises by smoothstep from 0, where cl first reaches 0.6 cl_max
/// going up from the zero-lift angle, to 1 at the positive peak, and falls back by smoothstep to
/// 0 over the next 10° (section 3).
fn scale_peak(polar: &mut SectionPolarDefinition, k: f64) -> Result<(), FlightError> {
    let peaks = read(polar)?;
    let from = 0.6 * peaks.cl_max;
    let (alpha, cl) = (&polar.alpha_rad, &polar.cl);
    let start = (1..alpha.len())
        .find(|&i| alpha[i] > peaks.alpha_zero_lift && cl[i] >= from)
        .map(|i| alpha[i - 1] + (from - cl[i - 1]) / (cl[i] - cl[i - 1]) * (alpha[i] - alpha[i - 1]))
        .ok_or(FlightError::Prepare("a polar's cl never reaches 0.6 of its peak".into()))?;
    for (alpha, cl) in polar.alpha_rad.iter().zip(&mut polar.cl) {
        let s = if *alpha <= peaks.alpha_max {
            smoothstep(start, peaks.alpha_max, *alpha)
        } else {
            1.0 - smoothstep(0.0, FALL, alpha - peaks.alpha_max)
        };
        *cl *= 1.0 + (k - 1.0) * s;
    }
    Ok(())
}

/// The polars `kind`'s surfaces read.
fn polars_of(d: &StripAerodynamicsDefinition, wing: bool) -> BTreeSet<String> {
    d.surfaces
        .iter()
        .filter(|s| (s.kind == LiftingSurfaceKind::Wing) == wing)
        .flat_map(|s| s.panels.iter().map(|p| p.polar.clone()))
        .collect()
}

/// The stall warning's margin by the profile's rule (m7-strip-profile.rs, `warning_margin`), from
/// the table its strip reads: the smallest multiple of 0.25° at which cl at (α_max − margin) is at
/// most cl_max (53 / 60.5)². A4 scales cl_max, so the margin follows it (the amendment of 21
/// December).
fn warning_margin(d: &StripAerodynamicsDefinition) -> Result<f64, FlightError> {
    let panels = d.surfaces.iter().filter(|s| s.id == d.stall_warning.surface).flat_map(|s| &s.panels);
    let ids: BTreeSet<&String> = panels.map(|p| &p.polar).collect();
    let mut read_by_it = d.polars.iter().filter(|p| ids.contains(&p.id));
    let (Some(polar), None) = (read_by_it.next(), read_by_it.next()) else {
        return Err(FlightError::Refused("the stall warning's surface doesn't read one polar"));
    };
    let polar = read(polar)?;
    let limit = polar.cl_max * (53.0 / 60.5_f64).powi(2);
    (1..)
        .map(|k| f64::from(k) * 0.25 * DEG)
        .take_while(|m| polar.alpha_max - m > polar.alpha_zero_lift)
        .find(|m| polar.at(polar.alpha_max - m).cl <= limit)
        .ok_or(FlightError::Refused("no margin meets the stall warning's rule"))
}

/// The harness with the parameters applied, on a copy of `a` and of the profile (section 3).
/// Production, the trainer's definition and the profile are untouched.
pub(crate) fn overlaid(mut a: AircraftDefinition, p: &Values) -> Result<Harness, FlightError> {
    let [wing_drag, tail_drag, body, cl_max, flaps, thrust, power, induction, pumping] = *p;
    let (mut d, _) = profile::strip_profile();
    let (wing, tail) = (polars_of(&d, true), polars_of(&d, false));
    if wing.intersection(&tail).next().is_some() {
        return Err(FlightError::Refused("a polar on the wing and the tail can't take both factors"));
    }
    for polar in &mut d.polars {
        if wing.contains(&polar.id) {
            // The drag first: both factors' ranges are the unscaled polar's peaks.
            scale_drag(polar, wing_drag)?;
            scale_peak(polar, cl_max)?;
        } else if tail.contains(&polar.id) {
            scale_drag(polar, tail_drag)?;
        }
    }
    for control in d.surfaces.iter_mut().flat_map(|s| &mut s.controls) {
        if control.control == StripControl::Flaps {
            for point in &mut control.cl_max_increment {
                point[1] *= flaps;
            }
        }
    }
    d.stall_warning.margin_rad = warning_margin(&d)?;
    d.body.drag_area_m2 = body;
    a.engine_loss.induction_exponent = induction;
    a.engine_loss.pumping_fraction = pumping;
    let mut h = Harness::new(a, d)?;
    h.propeller = PropellerFactorsDefinition {
        thrust_factor: thrust,
        power_factor: power,
        ..PropellerFactorsDefinition::UNCHANGED
    };
    Ok(h)
}

pub(crate) mod tests {
    use vfs_core::math::norm;
    use vfs_core::types::{Controls, EnvironmentSnapshot, SimulationState, neutral_controls};

    use super::super::flight::trim_strips;
    use super::super::gate_h::{
        self, FULL_FUEL, condition, disturbed, env, memory_bits, on_the_gear, scripted, state_bits, trimmed,
    };
    use super::*;
    use crate::aerodynamics::evaluate_forces_without_airframe;
    use crate::aircraft::trainer;
    use crate::trim::InitialCondition;

    fn with(j: usize, value: f64) -> Values {
        let mut p = estimates();
        p[j] = value;
        p
    }

    fn laid(p: &Values) -> Harness {
        overlaid(trainer(), p).expect("the overlay builds")
    }

    /// Everything F2 compares at a state: the forces, moments, thrust, the RPM's rate (where the
    /// propeller's torque acts), the fuel flow and the stall; the packed state's rates; and the
    /// memory's targets.
    pub(crate) fn loads(
        h: &Harness,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
    ) -> Vec<u64> {
        let mut scratch = h.scratch();
        let memory = h.initial_memory(env, s, c, &mut scratch).expect("the memory");
        let f = h.lagged_forces(env, s, c, &memory).expect("the forces");
        let rates = h.derivatives(env, s, c, &memory, &mut scratch).expect("the rates");
        let own = [f.thrust, f.rpm_derivative, f.fuel_flow, f.stall];
        let loads = f.force.iter().chain(&f.moment).chain(&own).chain(&rates).map(|x| x.to_bits());
        loads.chain(memory_bits(&memory)).collect()
    }

    pub(crate) struct State {
        pub(crate) name: String,
        pub(crate) env: EnvironmentSnapshot,
        pub(crate) s: SimulationState,
        pub(crate) c: Controls,
    }

    /// The states F2 evaluates, trimmed on `h`: gate H's six for the split (one on the gear), its
    /// 90 kt trim and that trim disturbed, and step 4's report's three trims.
    pub(crate) fn states(h: &Harness) -> Vec<State> {
        let env = env();
        let mut out: Vec<State> = gate_h::cases(&env)
            .into_iter()
            .map(|(name, s, c, ..)| State { name: name.to_owned(), env: env.clone(), s, c })
            .collect();
        let (ground, s, c) = on_the_gear();
        out.push(State { name: "on the gear, 10 kt".into(), env: ground, s, c });
        let (trim, c) = trimmed(h, &env, 90.0);
        let (bumped, c1) = disturbed(&trim, &c);
        out.push(State { name: "gate H's trim".into(), env: env.clone(), s: trim.state, c });
        out.push(State { name: "gate H's trim, disturbed".into(), env: env.clone(), s: bumped.state, c: c1 });
        for (flaps, kt) in [(0.0, 90.0), (1.0 / 3.0, 80.0), (1.0, 80.0)] {
            let start = condition(kt, FULL_FUEL, 0.0);
            let (flight, c, _) = trim_strips(h, &env, &start, flaps, &mut h.scratch()).expect("a trim");
            let name = format!("report 4's trim, {kt} kt, flaps {flaps:.2}");
            out.push(State { name, env: env.clone(), s: flight.state, c });
        }
        out
    }

    /// Gate F2: at the estimates the overlay is the identity, bit for bit. The definitions; every
    /// state gate H and step 4's report evaluate, trimmed on each harness; and gate H's scripted
    /// flight, whose flaps travel both ways.
    #[test]
    fn f2_the_overlay_at_the_estimates_is_the_identity() {
        let (plain, over) = (Harness::trainer().unwrap(), laid(&estimates()));
        assert_eq!(serde_json::to_string(&plain.a).unwrap(), serde_json::to_string(&over.a).unwrap());
        assert_eq!(serde_json::to_string(&plain.d).unwrap(), serde_json::to_string(&over.d).unwrap());
        let (a, b) = (states(&plain), states(&over));
        assert_eq!((a.len(), b.len()), (11, 11));
        // Both harnesses take the propulsion through `split`, so it's compared with the function
        // it wraps too, every field by its shortest exact decimals.
        for State { name, env, s, c } in &a {
            let raw = evaluate_forces_without_airframe(s, c, env, &plain.a).unwrap();
            let split = over.split(env, s, c).unwrap();
            assert_eq!(format!("{raw:?}"), format!("{split:?}"), "{name}: the split at 1");
        }
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(state_bits(&a.s), state_bits(&b.s), "{}: the state", a.name);
            assert_eq!(loads(&plain, &a.env, &a.s, &a.c), loads(&over, &b.env, &b.s, &b.c), "{}", a.name);
        }
        let env = env();
        let (trim, c) = trimmed(&plain, &env, 80.0);
        assert_eq!(scripted(&plain, &env, &trim, &c), scripted(&over, &env, &trim, &c));
    }

    /// F2 can fail: each parameter away from its estimate changes some state's loads, and changes
    /// nothing at the states where it can't act.
    #[test]
    fn each_parameter_moves_the_loads_where_it_acts() {
        let plain = laid(&estimates());
        let states = states(&plain);
        let before: Vec<_> = states.iter().map(|t| loads(&plain, &t.env, &t.s, &t.c)).collect();
        for (j, b) in PARAMETERS.iter().enumerate() {
            let h = laid(&with(j, 0.5 * (b.estimate + b.high)));
            let moved: Vec<&str> = states
                .iter()
                .zip(&before)
                .filter(|(t, before)| loads(&h, &t.env, &t.s, &t.c) != **before)
                .map(|(t, _)| t.name.as_str())
                .collect();
            eprintln!("{}: {} of {}: {moved:?}", NAMES[j], moved.len(), states.len());
            match j {
                // The drags, the thrust and the power act everywhere.
                0..=2 | 5 | 6 => assert_eq!(moved.len(), states.len(), "{}", NAMES[j]),
                // The flaps' increment acts only with the flaps out: at two of the states.
                4 => assert!(moved.iter().all(|n| n.contains("flaps") && !n.contains("0.00")), "{moved:?}"),
                _ => {}
            }
        }
    }

    /// The parameters that set a field, or scale one, touch that field and nothing else in either
    /// definition; the propeller's two touch neither. The flaps' factor is on each point's
    /// increment, not on its angle.
    #[test]
    fn each_parameter_sets_its_own_field() {
        let plain = laid(&estimates());
        for j in [2, 4, 5, 6, 7, 8] {
            let value = PARAMETERS[j].high;
            let h = laid(&with(j, value));
            let (mut a, mut d, mut propeller) = (plain.a.clone(), plain.d.clone(), plain.propeller);
            match j {
                2 => d.body.drag_area_m2 = value,
                4 => {
                    let points: Vec<&mut [f64; 2]> = d
                        .surfaces
                        .iter_mut()
                        .flat_map(|s| &mut s.controls)
                        .flat_map(|c| &mut c.cl_max_increment)
                        .collect();
                    assert!(points.iter().any(|p| p[0] != 0.0 && p[1] != 0.0));
                    for [_, increment] in points {
                        *increment *= value;
                    }
                }
                7 => a.engine_loss.induction_exponent = value,
                8 => a.engine_loss.pumping_fraction = value,
                5 => propeller.thrust_factor = value,
                _ => propeller.power_factor = value,
            }
            assert_eq!(
                serde_json::to_string(&h.a).unwrap(),
                serde_json::to_string(&a).unwrap(),
                "{}",
                NAMES[j]
            );
            assert_eq!(
                serde_json::to_string(&h.d).unwrap(),
                serde_json::to_string(&d).unwrap(),
                "{}",
                NAMES[j]
            );
            assert_eq!(h.propeller, propeller, "{}", NAMES[j]);
        }
    }

    /// The engine's two losses act on the thin air of a climb, where the other states, at sea level
    /// ISA, give them nothing to act on.
    #[test]
    fn the_engine_s_losses_act_at_altitude() {
        let env = env();
        let start = InitialCondition { altitude_msl: 2438.4, ..condition(100.0, FULL_FUEL, 0.0) };
        let plain = laid(&estimates());
        let (flight, c, _) = trim_strips(&plain, &env, &start, 0.0, &mut plain.scratch()).expect("a trim");
        let before = loads(&plain, &env, &flight.state, &c);
        for j in [7, 8] {
            let h = laid(&with(j, PARAMETERS[j].high));
            assert_ne!(loads(&h, &env, &flight.state, &c), before, "{}", NAMES[j]);
        }
    }

    /// Section 3's shapes on the profile's own tables: cd's factor is k between the peaks and gone
    /// 10° past them; cl's peak scales by k, and the linear range and the deep stall don't move.
    #[test]
    fn the_tables_scale_where_the_note_says() {
        let (d, _) = profile::strip_profile();
        let wing = polars_of(&d, true);
        assert_eq!((wing.len(), polars_of(&d, false).len(), d.polars.len()), (1, 1, 2));
        for polar in &d.polars {
            let peaks = read(polar).unwrap();
            for k in [0.8, 2.5] {
                let mut scaled = polar.clone();
                scale_drag(&mut scaled, k).unwrap();
                assert_eq!((&scaled.cl, &scaled.cm_quarter_chord), (&polar.cl, &polar.cm_quarter_chord));
                for (i, &alpha) in polar.alpha_rad.iter().enumerate() {
                    let part = (scaled.cd[i] / polar.cd[i] - 1.0) / (k - 1.0);
                    if (peaks.alpha_min..=peaks.alpha_max).contains(&alpha) {
                        assert!((part - 1.0).abs() < 1e-12, "{} {alpha}", polar.id);
                    } else if alpha > peaks.alpha_max + FALL || alpha < peaks.alpha_min - FALL {
                        assert_eq!(scaled.cd[i], polar.cd[i], "{} {alpha}", polar.id);
                    } else {
                        assert!((-1e-12..=1.0 + 1e-12).contains(&part), "{} {alpha}: {part}", polar.id);
                    }
                }
            }
        }
        for polar in d.polars.iter().filter(|p| wing.contains(&p.id)) {
            let peaks = read(polar).unwrap();
            for k in [0.85, 0.95, 1.05, 1.15] {
                let mut scaled = polar.clone();
                scale_peak(&mut scaled, k).unwrap();
                let now = read(&scaled).unwrap();
                eprintln!(
                    "{} cl_max x {k}: {:.4} at {:.2} deg, from {:.4} at {:.2} deg: x {:.4}",
                    polar.id,
                    now.cl_max,
                    now.alpha_max / DEG,
                    peaks.cl_max,
                    peaks.alpha_max / DEG,
                    now.cl_max / peaks.cl_max
                );
                assert_eq!((&scaled.cd, &scaled.cm_quarter_chord), (&polar.cd, &polar.cm_quarter_chord));
                assert_eq!((now.lift_slope, now.alpha_zero_lift), (peaks.lift_slope, peaks.alpha_zero_lift));
                for (i, &alpha) in polar.alpha_rad.iter().enumerate() {
                    if alpha > peaks.alpha_max + FALL
                        || polar.cl[i] < 0.6 * peaks.cl_max && alpha < peaks.alpha_max
                    {
                        assert_eq!(scaled.cl[i], polar.cl[i], "{} {alpha}", polar.id);
                    }
                }
                assert!((now.cl_max / peaks.cl_max - k).abs() < 0.01, "{} {k}", polar.id);
            }
        }
    }

    /// Checks M1 and M2 of the warning's amendment: at the estimates the margin is the profile's
    /// to the bit; and at each A4 it's the note's, it meets the rule on the scaled table, and 0.25°
    /// less doesn't.
    #[test]
    fn the_warning_s_margin_follows_a4() {
        let own = profile::strip_profile().0.stall_warning.margin_rad;
        let bits = |h: &Harness| {
            let evaluated = h.p.warning.expect("a warning").margin;
            assert_eq!(evaluated.to_bits(), h.d.stall_warning.margin_rad.to_bits());
            evaluated.to_bits()
        };
        assert_eq!(bits(&laid(&estimates())), own.to_bits());
        let table =
            [(0.85, 8.0), (0.9, 7.5), (0.95, 6.75), (1.0, 6.25), (1.05, 6.0), (1.1, 5.5), (1.15, 5.25)];
        for (a4, degrees) in table {
            let h = laid(&with(3, a4));
            let margin = f64::from_bits(bits(&h));
            assert!((margin / DEG - degrees).abs() < 1e-9, "A4 {a4}: {}", margin / DEG);
            // The lift at an angle below the peak, over the peak's, by hand from the table's rows.
            let wing = polars_of(&h.d, true);
            let polar = h.d.polars.iter().find(|p| wing.contains(&p.id)).expect("the wing's polar");
            let near = |i: &usize| polar.alpha_rad[*i].abs() <= 30.0 * DEG;
            let top = (0..polar.cl.len()).filter(near).max_by(|&i, &j| polar.cl[i].total_cmp(&polar.cl[j]));
            let top = top.expect("a peak");
            let part = |below: f64| {
                let alpha = polar.alpha_rad[top] - below;
                let i = polar.alpha_rad.iter().position(|a| *a > alpha).expect("a row past it");
                let [(a0, c0), (a1, c1)] = [i - 1, i].map(|i| (polar.alpha_rad[i], polar.cl[i]));
                (c0 + (c1 - c0) * (alpha - a0) / (a1 - a0)) / polar.cl[top]
            };
            let limit = (53.0 / 60.5_f64).powi(2);
            assert!(part(margin) <= limit && part(margin - 0.25 * DEG) > limit, "A4 {a4}");
        }
    }

    /// cp's cubic at an advance ratio in its range, written again here: the review asks for the
    /// recovered torque beside the formula's own (bus 23924758).
    fn torque_by_the_formula(env: &EnvironmentSnapshot, s: &SimulationState, a: &AircraftDefinition) -> f64 {
        let f = evaluate_forces_without_airframe(s, &neutral_controls(), env, a).unwrap();
        let turns = s.rpm / 60.0;
        let j = norm(vfs_core::math::sub(s.velocity, f.wind)) / (turns * a.prop_diameter);
        assert!(j < 1.25, "J {j}");
        let cp =
            0.06 - 0.022183073826246576 * j + 0.058567973629838316 * j * j - 0.07998938158019016 * j * j * j;
        let d5 = a.prop_diameter * a.prop_diameter * a.prop_diameter * a.prop_diameter * a.prop_diameter;
        cp / (2.0 * std::f64::consts::PI) * f.atmosphere.density * turns * turns * d5
    }

    /// A6 scales the thrust, in the force and in the value the slipstream reads; A7 takes
    /// (A7 − 1) times the propeller's torque from the RPM's rate, on the ground too; and nothing
    /// else changes.
    #[test]
    fn the_propeller_s_factors_scale_its_thrust_and_torque() {
        let (kt, kp) = (1.1, 0.85);
        let mut p = with(5, kt);
        p[6] = kp;
        let (plain, over) = (laid(&estimates()), laid(&p));
        for State { name, env, s, c } in &states(&plain) {
            let before = plain.split(env, s, c).unwrap();
            let after = over.split(env, s, c).unwrap();
            assert!((after.thrust / before.thrust - kt).abs() < 1e-12, "{name}");
            let gained = after.force[0] - before.force[0];
            assert!((gained - (kt - 1.0) * before.thrust).abs() < 1e-9, "{name}: {gained} N");
            assert_eq!(before.moment, after.moment, "{name}");
            assert_eq!(before.fuel_flow, after.fuel_flow, "{name}");
            let radians = (after.rpm_derivative - before.rpm_derivative) * std::f64::consts::PI / 30.0;
            let torque = radians * plain.a.prop_inertia / (1.0 - kp);
            let formula = torque_by_the_formula(env, s, &plain.a);
            assert!((torque / formula - 1.0).abs() < 1e-9, "{name}: {torque} N m, the formula {formula}");
        }
    }

    /// The lags' targets read the thrust with its factor, as the forces do, and nothing of the
    /// torque's.
    #[test]
    fn the_lags_targets_read_the_factored_thrust() {
        let (plain, thrust, power) = (laid(&estimates()), laid(&with(5, 1.1)), laid(&with(6, 1.1)));
        for State { name, env, s, c } in &states(&plain) {
            let at = |h: &Harness| {
                memory_bits(&h.initial_memory(env, s, c, &mut h.scratch()).expect("the targets"))
            };
            assert_ne!(at(&thrust), at(&plain), "{name}: the thrust's factor");
            assert_eq!(at(&power), at(&plain), "{name}: the torque's factor");
        }
    }

    /// The table is the approved note's own, section 2, read from it: each estimate, bound and σ.
    #[test]
    fn the_parameters_are_the_note_s_table() {
        let note = include_str!(concat!(
            core::env!("CARGO_MANIFEST_DIR"),
            "/../../docs/design/m7-calibration-fit.md"
        ));
        let numbers = |cell: &str| -> Vec<f64> { cell.split(' ').filter_map(|w| w.parse().ok()).collect() };
        for (j, (name, b)) in NAMES.iter().zip(PARAMETERS).enumerate() {
            let label = format!("| A{} | ", j + 1);
            let mut lines = note.lines().filter(|l| l.starts_with(&label));
            let line = lines.next().unwrap_or_else(|| panic!("no row for {name}"));
            assert!(lines.next().is_none() && name.starts_with(&label[2..5]), "{name}");
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let (estimate, bound, sigma) = (numbers(cells[2]), numbers(cells[3]), numbers(cells[4]));
            assert_eq!(estimate[0], b.estimate, "{name}");
            assert_eq!((bound, sigma), (vec![b.low, b.high], vec![b.sigma]), "{name}");
        }
    }

    #[test]
    fn the_estimates_are_the_trainer_s_and_the_profile_s_own() {
        let (a, (d, _)) = (trainer(), profile::strip_profile());
        let own = [d.body.drag_area_m2, a.engine_loss.induction_exponent, a.engine_loss.pumping_fraction];
        assert_eq!([estimates()[2], estimates()[7], estimates()[8]], own);
        for (name, p) in NAMES.iter().zip(PARAMETERS) {
            assert!(p.low < p.estimate && p.estimate < p.high && p.sigma > 0.0, "{name}");
        }
    }
}
