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
//! - `explore_7d_the_break_against_the_rudder`, the lead's third item (named (c) in the lead's
//!   list; (c) was taken, so (d)): P1's and P4's break, the strips only. S1's entry is flown
//!   again to the break by a replica of gate 7's pilot (gate7.rs is frozen and its engine is
//!   private), and the replica's break is checked bit for bit against `gate7::fly`'s record,
//!   and its continuation under the pro-spin's commands against the record's 2 Hz history,
//!   before anything is printed. It reports the rolling and yawing moments split six ways:
//!   the left wing's strips, the right wing's, the tail's, the fin's (its rudder with it), the
//!   body element's and the rest's (the propeller's and the gyroscopic terms):
//!   - every 0.25 s over the 5 s before the break, as flown and with the aileron and rudder
//!     surfaces neutral (the holds' residuals removed);
//!   - at the break, with the rudder neutral, at full pro-spin, and with the other surfaces
//!     varied, then with p scaled from 0 to twice the break's;
//!   - over the 2 s after the break, flown on with the pro-spin's commands, and again with the
//!     rudder neutral.
use vfs_core::geodesy::{EARTH_RATE, from_ecef, ned_basis, ned_quaternion};
use vfs_core::math::{
    DEG, add, clamp, cross, dot, euler, inverse, mat_vec, norm, qconj, qmul, qnormalize, rotate, scale, sub,
    unrotate,
};
use vfs_core::types::{AircraftDefinition, Controls, EnvironmentSnapshot, ForceResult, SimulationState};

use super::evaluate::{Downwash, Scratch};
use super::flight::{Flight, FlightError, Harness, trim_strips, trim_with};
use super::gate_h::{KT, condition, env, the_harness};
use super::gate7::{Model, Script, Spec, flights, fly};
use super::geometry::{FIN, TAIL, WING};
use crate::aerodynamics::{evaluate_forces_legacy_view, evaluate_forces_without_airframe};
use crate::dynamics::{PHYSICS_DT, derivatives};

type Vec3 = [f64; 3];

/// The state `s` with its air (still) from the body's (cos α cos β, sin β, sin α cos β) at
/// speed `tas`, and its body rates `rates`, rad/s; nothing else changed.
pub(super) fn with_air(s: &SimulationState, tas: f64, alpha: f64, beta: f64, rates: Vec3) -> SimulationState {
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
pub(super) struct StripsRead {
    pub(super) f: ForceResult,
    pub(super) parts: [Vec3; 5],
    pub(super) alpha_e: [f64; 3],
    fz: [f64; 3],
    downwash: f64,
}

pub(super) fn strips_read(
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
pub(super) fn qs(a: &AircraftDefinition, f: &ForceResult) -> f64 {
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

// Exploration (d). The entry's constants, copied from gate7.rs (section 4, frozen there); the
// replica is checked against `gate7::fly` before anything is read from it.
const SETTLE_S: f64 = 2.0;
const RAMP_PER_S: f64 = 0.015;
const K_PHI: f64 = 1.5;
const K_P: f64 = 0.3;
const K_BETA: f64 = 3.0;
const BREAK_Q: f64 = -2.0 * DEG;
const BREAK_Q_S: f64 = 0.25;
const BREAK_BANK: f64 = 15.0 * DEG;
const BREAK_FULL_AFT_S: f64 = 3.0;
/// Sea level ISA density, kg/m³, for EAS.
const RHO0: f64 = 1.225;
/// The samples' spacing, ticks (0.25 s), and the spans read before and after the break, s.
const SAMPLE_EVERY: u64 = 30;
const BEFORE_S: f64 = 5.0;
const AFTER_S: f64 = 2.0;

/// What gate 7's observer reads at a state, angles in rad and rates in rad/s.
#[derive(Debug, Clone, Copy)]
struct Seen {
    eas: f64,
    alpha: f64,
    beta: f64,
    phi: f64,
    p: f64,
    q: f64,
    r: f64,
    turn: f64,
    warning: f64,
}

/// Gate 7's `Engine::observe`, its fields the pilot and this exploration read.
fn seen(h: &Harness, env: &EnvironmentSnapshot, flight: &Flight, c: &Controls, sc: &mut Scratch) -> Seen {
    let s = &flight.state;
    let attitude = qnormalize(s.attitude).expect("normalizes");
    let normalized = SimulationState { attitude, ..s.clone() };
    let (f, _) = h.forces(env, &normalized, c, Downwash::Lagged(&flight.memory), sc).expect("evaluates");
    let g = from_ecef(s.position);
    let angles = euler(qmul(qconj(ned_quaternion(g.lat, g.lon).expect("the NED frame")), attitude));
    let rates = sub(s.omega, unrotate(attitude, EARTH_RATE));
    let down = ned_basis(g.lat, g.lon)[2];
    Seen {
        eas: f.tas * (f.atmosphere.density / RHO0).sqrt(),
        alpha: f.alpha,
        beta: f.beta,
        phi: angles[0],
        p: rates[0],
        q: rates[1],
        r: rates[2],
        turn: dot(rotate(attitude, rates), down),
        warning: f.stall,
    }
}

/// Gate 7's `Held`.
#[derive(Debug, Clone, Copy, Default)]
struct Held(Option<f64>);

impl Held {
    fn for_at_least(&mut self, on: bool, t: f64, span: f64) -> bool {
        if !on {
            self.0 = None;
            return false;
        }
        let since = *self.0.get_or_insert(t);
        t - since >= span - 1e-9
    }
}

/// S1's entry flown to its break as gate 7 flies it: the flight at the break, the tick's
/// index, the commands in effect over the tick before it, the trim's commands, the break's EAS
/// and kind, and the flight with its commands every SAMPLE_EVERY ticks before it.
struct AtBreak {
    flight: Flight,
    k: u64,
    c: Controls,
    trim: Controls,
    eas: f64,
    kind: char,
    samples: Vec<(u64, Flight, Controls)>,
}

fn to_the_break(h: &Harness, env: &EnvironmentSnapshot, spec: &Spec) -> AtBreak {
    let p = condition(spec.start_kt, spec.fuel, 0.0);
    let mut tick = h.scratch();
    let (mut flight, trim, _) =
        trim_strips(h, env, &p, spec.flaps_deg / 30.0, &mut tick).expect("the strips trim");
    let mut look = h.scratch();
    let e_trim = trim.elevator;
    let mut c = trim;
    let mut entry_start: Option<f64> = None;
    let (mut nose, mut full_aft) = (Held::default(), Held::default());
    let mut samples = vec![];
    let mut k: u64 = 0;
    loop {
        let t = k as f64 * PHYSICS_DT;
        let x = seen(h, env, &flight, &c, &mut look);
        if k.is_multiple_of(SAMPLE_EVERY) {
            samples.push((k, flight.clone(), c));
        }
        let aft = c.elevator > e_trim;
        let a_fires = nose.for_at_least(aft && x.q < BREAK_Q, t, BREAK_Q_S);
        let c_fires = full_aft.for_at_least(c.elevator >= 1.0, t, BREAK_FULL_AFT_S);
        let b_fires = x.phi.abs() > BREAK_BANK && x.warning > 0.0;
        if entry_start.is_some() {
            let kind = if a_fires {
                Some('a')
            } else if b_fires {
                Some('b')
            } else if c_fires {
                Some('c')
            } else {
                None
            };
            if let Some(kind) = kind {
                let from = k.saturating_sub((BEFORE_S / PHYSICS_DT).round() as u64);
                samples.retain(|(j, _, _)| *j >= from);
                return AtBreak { flight, k, c, trim, eas: x.eas, kind, samples };
            }
        }
        if entry_start.is_none() && t >= SETTLE_S - 1e-9 {
            entry_start = Some(t);
        }
        let bank_hold = clamp(K_PHI * (0.0 - x.phi) - K_P * x.p, -1.0, 1.0);
        let beta_hold = clamp(K_BETA * x.beta, -1.0, 1.0);
        c = match entry_start {
            None => Controls { elevator: e_trim, aileron: bank_hold, rudder: beta_hold, ..trim },
            Some(t0) => Controls {
                elevator: (e_trim + RAMP_PER_S * (t - t0)).min(1.0),
                aileron: bank_hold,
                rudder: beta_hold,
                throttle: 0.0,
                ..trim
            },
        };
        flight = h.tick(env, &flight, &c, &mut tick, PHYSICS_DT).expect("ticks");
        assert!(!flight.state.crashed, "the replica reached the ground");
        k += 1;
    }
}

/// Flies on from the break with `c` held for AFTER_S, the flight with its tick's index every
/// SAMPLE_EVERY ticks (on gate 7's clock) after the break.
fn fly_on(h: &Harness, env: &EnvironmentSnapshot, at: &AtBreak, c: &Controls) -> Vec<(u64, Flight)> {
    let mut tick = h.scratch();
    let mut flight = at.flight.clone();
    let mut out = vec![];
    let end = at.k + (AFTER_S / PHYSICS_DT).round() as u64;
    for k in at.k + 1..=end {
        flight = h.tick(env, &flight, c, &mut tick, PHYSICS_DT).expect("ticks");
        if k.is_multiple_of(SAMPLE_EVERY) {
            out.push((k, flight.clone()));
        }
    }
    out
}

/// One strips evaluation's moments about the CG split six ways: the left wing's strips (body
/// y < 0), the right wing's, the tail's, the fin's (its rudder with it), the body element's and
/// the rest's (the propeller's and the gyroscopic terms); with each wing's mean α_e.
pub(super) struct Sides {
    pub(super) f: ForceResult,
    pub(super) parts: [Vec3; 6],
    pub(super) wings: [f64; 2],
}

pub(super) fn sides_read(
    h: &Harness,
    env: &EnvironmentSnapshot,
    s: &SimulationState,
    c: &Controls,
    downwash: Downwash,
    sc: &mut Scratch,
) -> Sides {
    let read = strips_read(h, env, s, c, downwash, sc).expect("evaluates");
    let mut wing = [[0.0; 3]; 2];
    let (mut sum, mut n) = ([0.0; 2], [0.0; 2]);
    for (i, strip) in h.p.systems[WING].strips.iter().enumerate() {
        let side = usize::from(strip.reference[1] > 0.0);
        let r = &sc.work[WING].records[i];
        let m = add(cross(sub(strip.reference, read.f.cg), add(r.lift, r.drag)), r.moment);
        wing[side] = add(wing[side], m);
        sum[side] += r.alpha_e;
        n[side] += 1.0;
    }
    let p = read.parts;
    Sides {
        f: read.f,
        parts: [wing[0], wing[1], p[TAIL], p[FIN], p[3], p[4]],
        wings: [sum[0] / n[0], sum[1] / n[1]],
    }
}

/// C_l and C_n, total then split, at 6 decimals; and each wing's mean α_e, °.
fn split_text(h: &Harness, x: &Sides) -> String {
    let k = qs(&h.a, &x.f) * h.a.wing_span;
    let row = |axis: usize| {
        let v: Vec<String> = x.parts.iter().map(|m| format!("{:+.6}", m[axis] / k)).collect();
        format!("{:+.6} [{}]", x.f.moment[axis] / k, v.join(" "))
    };
    format!("C_l {} C_n {} α_e L {:6.2} R {:6.2}", row(0), row(2), x.wings[0] / DEG, x.wings[1] / DEG)
}

/// The state with its body rates (relative to the earth) set to `rates`.
pub(super) fn with_rates(s: &SimulationState, rates: Vec3) -> SimulationState {
    let attitude = qnormalize(s.attitude).expect("normalizes");
    SimulationState { omega: add(rates, unrotate(attitude, EARTH_RATE)), ..s.clone() }
}

/// A history line's columns (gate 7's `line`): t, then φ (column 4), p (6) and r (8).
fn history_at(history: &[String], t: f64) -> Option<Vec<String>> {
    history.iter().find_map(|l| {
        let cols: Vec<String> = l.split_whitespace().map(str::to_owned).collect();
        let lt: f64 = cols.first()?.parse().ok()?;
        ((lt - t).abs() < 1e-6).then_some(cols)
    })
}

#[test]
#[ignore = "step 4b's exploration (d), not a gate: run once by hand, in release, its output committed before it's read"]
fn explore_7d_the_break_against_the_rudder() {
    let h = the_harness();
    let env = env();
    let l = &h.a.limits;
    let specs: Vec<Spec> = flights().into_iter().filter(|s| s.id == "P1" || s.id == "P4").collect();
    assert_eq!(specs.len(), 2, "P1 and P4 are in the list");

    // The checks first: the replica's break against gate 7's record, bit for bit, and its
    // continuation under the pro-spin's commands against the record's history.
    let mut runs = vec![];
    for spec in &specs {
        let Script::Spin { direction, .. } = spec.script else { panic!("{} is a spin", spec.id) };
        let record = fly(&h, &env, Model::Strips, spec);
        let b = record.brk.expect("gate 7's record has a break");
        let at = to_the_break(&h, &env, spec);
        let t_b = at.k as f64 * PHYSICS_DT;
        assert!(
            t_b.to_bits() == b.t.to_bits() && at.eas.to_bits() == b.eas.to_bits() && at.kind == b.kind,
            "{}: the replica's break (t {t_b}, EAS {}, {}) isn't gate 7's (t {}, EAS {}, {})",
            spec.id,
            at.eas,
            at.kind,
            b.t,
            b.eas,
            b.kind
        );
        let pro = Controls { elevator: 1.0, aileron: 0.0, rudder: direction, throttle: 0.0, ..at.trim };
        let scripted = fly_on(&h, &env, &at, &pro);
        let mut look = h.scratch();
        let mut compared = 0;
        for (k, flight) in &scripted {
            let t = *k as f64 * PHYSICS_DT;
            let Some(cols) = history_at(&record.history, t) else { continue };
            let x = seen(&h, &env, flight, &pro, &mut look);
            let mine =
                [format!("{:.2}", x.phi / DEG), format!("{:.1}", x.p / DEG), format!("{:.1}", x.r / DEG)];
            let theirs = [cols[4].clone(), cols[6].clone(), cols[8].clone()];
            assert_eq!(
                mine, theirs,
                "{}: the replica's continuation at t {t} isn't gate 7's history",
                spec.id
            );
            compared += 1;
        }
        assert!(compared >= 3, "{}: only {compared} history lines compared", spec.id);
        let neutral = Controls { rudder: 0.0, ..pro };
        let unruddered = fly_on(&h, &env, &at, &neutral);
        println!(
            "{}: the replica's break is gate 7's, t {t_b:.4} s, EAS {:.2} kt, ({}); its continuation matches the history at {compared} lines",
            spec.id,
            at.eas / KT,
            at.kind
        );
        runs.push((spec, direction, at, pro, scripted, neutral, unruddered));
    }

    println!();
    println!("exploration (d), not a gate: the break's asymmetry against the rudder, the strips");
    println!(
        "C_l = M_x / (q S b), C_n = M_z / (q S b), about the CG; right roll and nose right positive; split [left wing, right wing, tail, fin with rudder, body, propeller and gyroscopic]"
    );
    println!("surfaces as fractions of their limits; α_e each wing's mean over its strips");
    for (spec, direction, at, pro, scripted, neutral, unruddered) in &runs {
        let mut sc = h.scratch();
        let t_b = at.k as f64 * PHYSICS_DT;
        println!();
        println!(
            "==== {} (fuel {:.1} kg), break at {t_b:.4} s; the pro-spin rudder is {direction:+.0} ({}) ====",
            spec.id,
            spec.fuel,
            if *direction < 0.0 { "left" } else { "right" }
        );

        println!();
        println!(
            "-- before the break, every 0.25 s: as flown, then with the aileron and rudder surfaces neutral --"
        );
        for (k, flight, c) in &at.samples {
            let s = &flight.state;
            let x = seen(&h, &env, flight, c, &mut sc);
            let flown = sides_read(&h, &env, s, c, Downwash::Lagged(&flight.memory), &mut sc);
            let mut surf = s.surfaces;
            surf[1] = 0.0;
            surf[2] = 0.0;
            let bare_s = SimulationState { surfaces: surf, ..s.clone() };
            let bare_c = Controls { aileron: 0.0, rudder: 0.0, ..*c };
            let bare = sides_read(&h, &env, &bare_s, &bare_c, Downwash::Lagged(&flight.memory), &mut sc);
            println!(
                "t {:6.2} EAS {:5.2} α {:5.2} β {:+6.3} φ {:+7.3} p {:+6.2} r {:+6.2} ail {:+.4} rud {:+.4} RPM {:4.0} warn {:.2}",
                *k as f64 * PHYSICS_DT,
                x.eas / KT,
                x.alpha / DEG,
                x.beta / DEG,
                x.phi / DEG,
                x.p / DEG,
                x.r / DEG,
                s.surfaces[1] / l.aileron,
                s.surfaces[2] / l.rudder,
                s.rpm,
                x.warning
            );
            println!("    flown {}", split_text(&h, &flown));
            println!("    bare  {}", split_text(&h, &bare));
        }

        println!();
        let s = &at.flight.state;
        let mem = &at.flight.memory;
        let x = seen(&h, &env, &at.flight, &at.c, &mut sc);
        println!(
            "-- at the break: EAS {:.2} kt, α {:.2}°, β {:+.3}°, φ {:+.2}°, p {:+.2} q {:+.2} r {:+.2} °/s, surfaces elevator {:+.4} aileron {:+.4} rudder {:+.4}, RPM {:.0}, warning {:.2} --",
            x.eas / KT,
            x.alpha / DEG,
            x.beta / DEG,
            x.phi / DEG,
            x.p / DEG,
            x.q / DEG,
            x.r / DEG,
            s.surfaces[0] / l.elevator,
            s.surfaces[1] / l.aileron,
            s.surfaces[2] / l.rudder,
            s.rpm,
            x.warning
        );
        let base = sides_read(&h, &env, s, &at.c, Downwash::Lagged(mem), &mut sc);
        let i = base.f.inertia;
        println!(
            "inertia kg m²: xx {:.1} yy {:.1} zz {:.1}, the tensor's xz element {:+.1}; q S b {:.1} N m",
            i[0],
            i[4],
            i[8],
            i[2],
            qs(&h.a, &base.f) * h.a.wing_span
        );
        let inv = inverse(i).expect("the inertia inverts");
        let coupling = scale(mat_vec(inv, cross(s.omega, mat_vec(i, s.omega))), -1.0);
        println!(
            "the inertial coupling −I⁻¹ (ω × I ω): ṗ {:+.2} q̇ {:+.2} ṙ {:+.2} °/s²",
            coupling[0] / DEG,
            coupling[1] / DEG,
            coupling[2] / DEG
        );
        let surfaces = |e: Option<f64>, a: Option<f64>, r: Option<f64>| {
            let mut v = s.surfaces;
            if let Some(e) = e {
                v[0] = e * l.elevator;
            }
            if let Some(a) = a {
                v[1] = a * l.aileron;
            }
            if let Some(r) = r {
                v[2] = r * l.rudder;
            }
            v
        };
        let d = *direction;
        let cases: [(&str, [f64; 4], Controls); 7] = [
            ("as at the break", s.surfaces, at.c),
            ("rudder neutral", surfaces(None, None, Some(0.0)), Controls { rudder: 0.0, ..at.c }),
            ("rudder full pro-spin", surfaces(None, None, Some(d)), Controls { rudder: d, ..at.c }),
            ("aileron neutral", surfaces(None, Some(0.0), None), Controls { aileron: 0.0, ..at.c }),
            (
                "aileron, rudder neutral",
                surfaces(None, Some(0.0), Some(0.0)),
                Controls { aileron: 0.0, rudder: 0.0, ..at.c },
            ),
            ("pro-spin's surfaces", surfaces(Some(1.0), Some(0.0), Some(d)), *pro),
            ("same, rudder neutral", surfaces(Some(1.0), Some(0.0), Some(0.0)), *neutral),
        ];
        for (label, surf, c) in &cases {
            let st = SimulationState { surfaces: *surf, ..s.clone() };
            let x = sides_read(&h, &env, &st, c, Downwash::Lagged(mem), &mut sc);
            let acc = mat_vec(inv, x.f.moment);
            println!(
                "{label:<24} {} | I⁻¹M: ṗ {:+7.2} ṙ {:+7.2} °/s²",
                split_text(&h, &x),
                acc[0] / DEG,
                acc[2] / DEG
            );
        }

        println!();
        println!(
            "-- at the break, p scaled (q and r as at the break, the surfaces as at the break with the rudder set) --"
        );
        let rates = sub(s.omega, unrotate(qnormalize(s.attitude).expect("normalizes"), EARTH_RATE));
        for rudder in [0.0, d] {
            for m in [0.0, 0.5, 1.0, 1.5, 2.0] {
                let st = SimulationState {
                    surfaces: surfaces(None, None, Some(rudder)),
                    ..with_rates(s, [m * rates[0], rates[1], rates[2]])
                };
                let c = Controls { rudder, ..at.c };
                let x = sides_read(&h, &env, &st, &c, Downwash::Lagged(mem), &mut sc);
                println!(
                    "rudder {rudder:+.0} p {:+7.2} °/s (p̂ {:+.4}) {}",
                    m * rates[0] / DEG,
                    m * rates[0] * h.a.wing_span / (2.0 * x.f.tas),
                    split_text(&h, &x)
                );
            }
        }

        for (label, c, flown) in
            [("the pro-spin's commands", pro, scripted), ("the same, rudder neutral", neutral, unruddered)]
        {
            println!();
            println!("-- after the break, {label} (rudder {:+.0}), every 0.25 s --", c.rudder);
            for (k, flight) in flown {
                let x = seen(&h, &env, flight, c, &mut sc);
                let read = sides_read(&h, &env, &flight.state, c, Downwash::Lagged(&flight.memory), &mut sc);
                println!(
                    "t {:6.2} EAS {:5.2} α {:5.2} β {:+6.2} φ {:+7.2} p {:+6.1} r {:+6.1} turn {:+6.1} {}",
                    *k as f64 * PHYSICS_DT,
                    x.eas / KT,
                    x.alpha / DEG,
                    x.beta / DEG,
                    x.phi / DEG,
                    x.p / DEG,
                    x.r / DEG,
                    x.turn / DEG,
                    split_text(&h, &read)
                );
            }
        }
    }
}
