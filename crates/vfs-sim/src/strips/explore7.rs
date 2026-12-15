//! Step 4b's exploration after gate 7's failure (m7-strip-step4b.md, "As run"): static
//! evaluations, not flights, and not a gate. Nothing here changes gate 7's verdict, its events
//! or its pilot. Test-only; the tests are ignored and run once by hand, in release, each output
//! committed before it's read.
//!
//! - `explore_7a_the_pitch_in_sideslip`, the lead's sweep: at W1's trim (S1's: 70 kt, flaps 0,
//!   full fuel), each model at its own trim, β swept from 0 to −15° with nothing else changed.
//!   TAS, α, the attitude, the rates, the surfaces, the RPM and the strips' memory stay as
//!   trimmed. It reports the pitching moment about the CG for each model, and its split:
//!   - for the strips, into the wing's, the horizontal tail's and the fin's strips, the body
//!     element, and the rest (the propeller's and the gyroscopic terms);
//!   - for the legacy, by removing each surface in turn, the rest being its body terms and the
//!     propeller's;
//!   - the strips' tail twice: with the trim's lagged downwash (nothing else changed), and with
//!     this evaluation's own (instant).
//!
//!   Then the whole sweep runs again with the rudder at the skid's +0.5, surface and command.
//! - `explore_7b_the_roll_in_the_dive`: at P2's recovery dive as its 2 Hz record gives it at
//!   70.0 s (EAS 270.71 kt, α −2.03°, β +18.36°, p −43.5, q −0.7 and r +0.4 °/s, the elevator
//!   −0.2, the rudder −1, idle, flaps 0). It's rebuilt at sea level with TAS = EAS, level, since
//!   no force here depends on the attitude, with the propeller at its windmilling RPM and the
//!   strips' downwash instant. It reports the rolling, pitching and yawing moments against p,
//!   β and the rudder for both models, with the strips' split.
//! - `explore_7c_the_fin_in_sideslip`, after (a) read: at W1's trim, the same sweeps, the
//!   strips' fin alone. It reports its lift and drag in body axes, and its pitching moment split
//!   into the x-forces' part, the z-forces' part and its sections' own moments.
use vfs_core::geodesy::EARTH_RATE;
use vfs_core::math::{DEG, add, cross, norm, qnormalize, rotate, sub, unrotate};
use vfs_core::types::{AircraftDefinition, Controls, EnvironmentSnapshot, ForceResult, SimulationState};

use super::evaluate::{Downwash, Scratch};
use super::flight::{FlightError, Harness, trim_strips, trim_with};
use super::gate_h::{KT, condition, env, the_harness};
use super::gate7::flights;
use super::geometry::{FIN, TAIL, WING};
use crate::aerodynamics::{evaluate_forces_legacy_view, evaluate_forces_without_airframe};
use crate::dynamics::derivatives;

type Vec3 = [f64; 3];

/// The state `s` with its air (still) from the body's (cos α cos β, sin β, sin α cos β) at
/// speed `tas`, and its body rates `rates`, rad/s; nothing else changed.
fn with_air(s: &SimulationState, tas: f64, alpha: f64, beta: f64, rates: Vec3) -> SimulationState {
    let body = [tas * alpha.cos() * beta.cos(), tas * beta.sin(), tas * alpha.sin() * beta.cos()];
    SimulationState {
        velocity: rotate(s.attitude, body),
        omega: add(rates, unrotate(s.attitude, EARTH_RATE)),
        ..s.clone()
    }
}

/// The body's α and β of a still-air state, and its TAS.
fn air_of(s: &SimulationState) -> (f64, f64, f64) {
    let v = unrotate(s.attitude, s.velocity);
    let tas = norm(v);
    (v[2].atan2(v[0]), (v[1] / tas).asin(), tas)
}

/// One strips evaluation's moments about the CG: the total, then the wing's, the tail's and the
/// fin's strips, the body element's and the rest's; with the tail's and the wing's mean α_e, the
/// tail's and the wing's body-z force, and the tail's mean downwash used, m/s.
struct StripsRead {
    f: ForceResult,
    parts: [Vec3; 5],
    alpha_e: [f64; 3],
    fz: [f64; 3],
    downwash: f64,
}

fn strips_read(
    h: &Harness,
    env: &EnvironmentSnapshot,
    s: &SimulationState,
    c: &Controls,
    downwash: Downwash,
    sc: &mut Scratch,
) -> Result<StripsRead, FlightError> {
    let s = SimulationState { attitude: qnormalize(s.attitude)?, ..s.clone() };
    let (f, _) = h.forces(env, &s, c, downwash, sc)?;
    let rest = evaluate_forces_without_airframe(&s, c, env, &h.a)?.moment;
    let mut parts = [[0.0; 3]; 5];
    let (mut alpha_e, mut fz) = ([0.0; 3], [0.0; 3]);
    for k in [WING, TAIL, FIN] {
        let n = h.p.systems[k].strips.len() as f64;
        for (i, strip) in h.p.systems[k].strips.iter().enumerate() {
            let r = &sc.work[k].records[i];
            let force = add(r.lift, r.drag);
            parts[k] = add(parts[k], add(cross(sub(strip.reference, f.cg), force), r.moment));
            alpha_e[k] += r.alpha_e / n;
            fz[k] += force[2];
        }
    }
    parts[4] = rest;
    parts[3] = sub(sub(sub(sub(f.moment, parts[0]), parts[1]), parts[2]), rest);
    let downwash = sc.tail_used.iter().sum::<f64>() / sc.tail_used.len() as f64;
    Ok(StripsRead { f, parts, alpha_e, fz, downwash })
}

/// The legacy's moment about the CG, then the wings', the tail's and the fin's by removing them
/// in turn, and the rest.
fn legacy_read(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    s: &SimulationState,
    c: &Controls,
) -> Result<(ForceResult, [Vec3; 4]), FlightError> {
    let s = SimulationState { attitude: qnormalize(s.attitude)?, ..s.clone() };
    let f = evaluate_forces_legacy_view(&s, c, env, a)?;
    let without = |ids: &[&str]| -> Result<Vec3, FlightError> {
        let b = AircraftDefinition {
            surfaces: a.surfaces.iter().filter(|x| !ids.contains(&x.id.as_str())).cloned().collect(),
            ..a.clone()
        };
        Ok(sub(f.moment, evaluate_forces_legacy_view(&s, c, env, &b)?.moment))
    };
    let wing = without(&["left-wing", "right-wing"])?;
    let tail = without(&["horizontal-tail"])?;
    let fin = without(&["vertical-tail"])?;
    let rest = sub(sub(sub(f.moment, wing), tail), fin);
    Ok((f, [wing, tail, fin, rest]))
}

/// q S, N.
fn qs(a: &AircraftDefinition, f: &ForceResult) -> f64 {
    0.5 * f.atmosphere.density * f.tas * f.tas * a.wing_area
}

#[test]
#[ignore = "step 4b's exploration (a), not a gate: run once by hand, in release, its output committed before it's read"]
fn explore_7a_the_pitch_in_sideslip() {
    let h = the_harness();
    let env = env();
    let spec = flights().into_iter().find(|s| s.id == "W1").expect("W1 is in the list");
    let p = condition(spec.start_kt, spec.fuel, 0.0);
    let flaps = spec.flaps_deg / 30.0;
    let betas = [0.0, -2.5, -5.0, -7.5, -10.0, -12.5, -15.0];
    let chord = h.a.chord;
    println!("exploration (a), not a gate: W1's trim, β swept, the pitching moment about the CG");
    println!("C_m = M_y / (q S c), S {} m², c {} m; nose up positive", h.a.wing_area, chord);

    let mut sc = h.scratch();
    let (flight, trim, _) = trim_strips(&h, &env, &p, flaps, &mut sc).expect("the strips trim");
    let legacy =
        trim_with(&h.a, &env, &p, flaps, |s, c, e| derivatives(s, c, e, &h.a)).expect("the legacy trims");

    for rudder in [0.0, 0.5] {
        println!();
        println!("== rudder {rudder:+.1} ==");

        let s0 = &flight.state;
        let (alpha, beta0, tas) = air_of(s0);
        let c = Controls { rudder, ..trim };
        let mut surf = s0.surfaces;
        surf[2] = rudder * h.a.limits.rudder;
        println!(
            "strips: trim EAS {:.2} kt, α {:.3}°, β {:.4}°, elevator {:+.4}, throttle {:.4}, RPM {:.0}",
            tas / KT,
            alpha / DEG,
            beta0 / DEG,
            trim.elevator,
            trim.throttle,
            s0.rpm
        );
        println!(
            "     β     C_m   | wing    tail    fin     body    rest  | tail α_e  wing α_e  tail Fz N  wing Fz N  tail w m/s | instant: C_m  tail C_m  tail α_e  w m/s"
        );
        for b in betas {
            let s = SimulationState { surfaces: surf, ..with_air(s0, tas, alpha, b * DEG, [0.0; 3]) };
            let lag =
                strips_read(&h, &env, &s, &c, Downwash::Lagged(&flight.memory), &mut sc).expect("evaluates");
            let k = qs(&h.a, &lag.f) * chord;
            let now = strips_read(&h, &env, &s, &c, Downwash::Instant, &mut sc).expect("evaluates");
            println!(
                "{b:+7.1} {:+.5} | {:+.4} {:+.4} {:+.4} {:+.4} {:+.4} | {:8.3}  {:8.3}  {:+9.1}  {:+9.1}  {:+9.3}  | {:+.5}  {:+.5}  {:8.3}  {:+7.3}",
                lag.f.moment[1] / k,
                lag.parts[0][1] / k,
                lag.parts[1][1] / k,
                lag.parts[2][1] / k,
                lag.parts[3][1] / k,
                lag.parts[4][1] / k,
                lag.alpha_e[TAIL] / DEG,
                lag.alpha_e[WING] / DEG,
                lag.fz[TAIL],
                lag.fz[WING],
                lag.downwash,
                now.f.moment[1] / k,
                now.parts[1][1] / k,
                now.alpha_e[TAIL] / DEG,
                now.downwash,
            );
        }

        let s0 = &legacy.state;
        let (alpha, beta0, tas) = air_of(s0);
        let c = Controls { rudder, ..legacy.controls };
        let mut surf = s0.surfaces;
        surf[2] = rudder * h.a.limits.rudder;
        println!(
            "legacy: trim EAS {:.2} kt, α {:.3}°, β {:.4}°, elevator {:+.4}, throttle {:.4}, RPM {:.0}",
            tas / KT,
            alpha / DEG,
            beta0 / DEG,
            legacy.controls.elevator,
            legacy.controls.throttle,
            s0.rpm
        );
        println!("     β     C_m   | wing    tail    fin     rest  | n_z");
        for b in betas {
            let s = SimulationState { surfaces: surf, ..with_air(s0, tas, alpha, b * DEG, [0.0; 3]) };
            let (f, parts) = legacy_read(&h.a, &env, &s, &c).expect("evaluates");
            let k = qs(&h.a, &f) * chord;
            println!(
                "{b:+7.1} {:+.5} | {:+.4} {:+.4} {:+.4} {:+.4} | {:.4}",
                f.moment[1] / k,
                parts[0][1] / k,
                parts[1][1] / k,
                parts[2][1] / k,
                parts[3][1] / k,
                -f.force[2] / (f.mass * 9.80665),
            );
        }
    }
}

#[test]
#[ignore = "step 4b's exploration (b), not a gate: run once by hand, in release, its output committed before it's read"]
fn explore_7b_the_roll_in_the_dive() {
    let h = the_harness();
    let env = env();
    let spec = flights().into_iter().find(|s| s.id == "P2").expect("P2 is in the list");
    let p = condition(spec.start_kt, spec.fuel, 0.0);
    let mut sc = h.scratch();
    let (flight, trim, _) = trim_strips(&h, &env, &p, 0.0, &mut sc).expect("the strips trim");
    let span = h.a.wing_span;
    let l = &h.a.limits;
    let tas = 270.71 * KT;
    let (alpha, beta) = (-2.03 * DEG, 18.36 * DEG);
    let (p_rec, q_rec, r_rec) = (-43.5 * DEG, -0.7 * DEG, 0.4 * DEG);
    let c = Controls { elevator: -0.2, aileron: 0.0, rudder: -1.0, throttle: 0.0, ..trim };
    let base = SimulationState {
        surfaces: [c.elevator * l.elevator, 0.0, c.rudder * l.rudder, 0.0],
        ..flight.state.clone()
    };
    // The windmilling RPM at the recorded air, by bisection on the propeller's RPM rate.
    let s_air = with_air(&base, tas, alpha, beta, [p_rec, q_rec, r_rec]);
    let rate = |rpm: f64| {
        let s = SimulationState { rpm, ..s_air.clone() };
        evaluate_forces_without_airframe(&s, &c, &env, &h.a).expect("evaluates").rpm_derivative
    };
    let (mut lo, mut hi) = (100.0, 8000.0);
    let rpm = if rate(lo) > 0.0 && rate(hi) < 0.0 {
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if rate(mid) > 0.0 { lo = mid } else { hi = mid }
        }
        0.5 * (lo + hi)
    } else {
        println!("the windmilling RPM isn't bracketed in 100 to 8,000; the trim's is used");
        base.rpm
    };
    let base = SimulationState { rpm, ..base };
    println!("exploration (b), not a gate: P2's recovery dive at 70.0 s, rebuilt at sea level, TAS = EAS");
    println!(
        "TAS {:.2} kt, α {:.2}°, β {:+.2}°, p {:+.1} q {:+.1} r {:+.1} °/s, elevator {:+.1}, rudder {:+.1}, idle, RPM {rpm:.0}",
        tas / KT,
        alpha / DEG,
        beta / DEG,
        p_rec / DEG,
        q_rec / DEG,
        r_rec / DEG,
        c.elevator,
        c.rudder
    );
    println!(
        "C_l = M_x / (q S b), C_n = M_z / (q S b), C_m = M_y / (q S c); p̂ = p b / 2V; right roll, nose up, nose right positive"
    );

    let row = |label: &str, pdeg: f64, bdeg: f64, rudder: f64, sc: &mut Scratch| {
        let c = Controls { rudder, ..c };
        let s = SimulationState {
            surfaces: [c.elevator * l.elevator, 0.0, rudder * l.rudder, 0.0],
            ..with_air(&base, tas, alpha, bdeg * DEG, [pdeg * DEG, q_rec, r_rec])
        };
        let st = strips_read(&h, &env, &s, &c, Downwash::Instant, sc).expect("evaluates");
        let (lf, lp) = legacy_read(&h.a, &env, &s, &c).expect("evaluates");
        let kb = qs(&h.a, &st.f) * span;
        let kc = qs(&h.a, &st.f) * h.a.chord;
        let lb = qs(&h.a, &lf) * span;
        println!(
            "{label:<12} p {pdeg:+6.1} (p̂ {:+.4}) β {bdeg:+6.2} rudder {rudder:+.1} | strips C_l {:+.5} [wing {:+.5} tail {:+.5} fin {:+.5} body {:+.5}] C_n {:+.5} C_m {:+.5} wing α_e {:+.2}° | legacy C_l {:+.5} [wing {:+.5} tail {:+.5} fin {:+.5} rest {:+.5}] C_n {:+.5}",
            pdeg * DEG * span / (2.0 * tas),
            st.f.moment[0] / kb,
            st.parts[0][0] / kb,
            st.parts[1][0] / kb,
            st.parts[2][0] / kb,
            (st.parts[3][0] + st.parts[4][0]) / kb,
            st.f.moment[2] / kb,
            st.f.moment[1] / kc,
            st.alpha_e[WING] / DEG,
            lf.moment[0] / lb,
            lp[0][0] / lb,
            lp[1][0] / lb,
            lp[2][0] / lb,
            lp[3][0] / lb,
            lf.moment[2] / lb,
        );
    };
    println!();
    println!("as recorded");
    row("recorded", p_rec / DEG, beta / DEG, -1.0, &mut sc);
    println!();
    println!("p swept, β and the rudder as recorded");
    for pdeg in [-80.0, -60.0, -43.5, -30.0, -15.0, 0.0, 15.0] {
        row("p", pdeg, beta / DEG, -1.0, &mut sc);
    }
    println!();
    println!("β swept at p 0, the rudder as recorded and neutral");
    for rudder in [-1.0, 0.0] {
        for bdeg in [0.0, 6.0, 12.0, 18.36] {
            row("β", 0.0, bdeg, rudder, &mut sc);
        }
    }
}

#[test]
#[ignore = "step 4b's exploration (c), not a gate: run once by hand, in release, its output committed before it's read"]
fn explore_7c_the_fin_in_sideslip() {
    let h = the_harness();
    let env = env();
    let spec = flights().into_iter().find(|s| s.id == "W1").expect("W1 is in the list");
    let p = condition(spec.start_kt, spec.fuel, 0.0);
    let mut sc = h.scratch();
    let (flight, trim, _) =
        trim_strips(&h, &env, &p, spec.flaps_deg / 30.0, &mut sc).expect("the strips trim");
    let s0 = &flight.state;
    let (alpha, _, tas) = air_of(s0);
    println!(
        "exploration (c), not a gate: W1's trim, β swept, the strips' fin: its force and pitching moment"
    );
    let f0 = evaluate_forces_without_airframe(s0, &trim, &env, &h.a).expect("evaluates");
    let fin = &h.p.systems[FIN].strips;
    for (i, strip) in [(0, &fin[0]), (fin.len() - 1, &fin[fin.len() - 1])] {
        let r = sub(strip.reference, f0.cg);
        println!(
            "fin strip {i}: reference from the CG ({:+.3}, {:+.3}, {:+.3}) m, span axis ({:+.4}, {:+.4}, {:+.4})",
            r[0], r[1], r[2], strip.span_axis[0], strip.span_axis[1], strip.span_axis[2]
        );
    }
    println!(
        "forces in N, body axes; C_m parts: from x-forces (r_z F_x), from z-forces (−r_x F_z), sections' own"
    );
    for rudder in [0.0, 0.5] {
        println!();
        println!("== rudder {rudder:+.1}, the trim's lagged downwash ==");
        println!(
            "     β  | lift x      y       z    | drag x      y       z    | fin C_m  = x-forces  z-forces  sections"
        );
        let c = Controls { rudder, ..trim };
        let mut surf = s0.surfaces;
        surf[2] = rudder * h.a.limits.rudder;
        for b in [0.0, -2.5, -5.0, -7.5, -10.0, -12.5, -15.0] {
            let s = SimulationState { surfaces: surf, ..with_air(s0, tas, alpha, b * DEG, [0.0; 3]) };
            let read =
                strips_read(&h, &env, &s, &c, Downwash::Lagged(&flight.memory), &mut sc).expect("evaluates");
            let k = qs(&h.a, &read.f) * h.a.chord;
            let (mut lift, mut drag, mut from_x, mut from_z, mut own) = ([0.0; 3], [0.0; 3], 0.0, 0.0, 0.0);
            for (i, strip) in fin.iter().enumerate() {
                let rec = &sc.work[FIN].records[i];
                let r = sub(strip.reference, read.f.cg);
                let force = add(rec.lift, rec.drag);
                lift = add(lift, rec.lift);
                drag = add(drag, rec.drag);
                from_x += r[2] * force[0];
                from_z -= r[0] * force[2];
                own += rec.moment[1];
            }
            println!(
                "{b:+6.1}  | {:+7.1} {:+7.1} {:+7.1} | {:+7.1} {:+7.1} {:+7.1} | {:+.5} = {:+.5}  {:+.5}  {:+.5}",
                lift[0],
                lift[1],
                lift[2],
                drag[0],
                drag[1],
                drag[2],
                read.parts[FIN][1] / k,
                from_x / k,
                from_z / k,
                own / k,
            );
        }
    }
}
