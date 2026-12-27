//! The F 172N's 20 spin entries, 40a to 49b of EASA.2008/03's type C (page 141), on the strips
//! (docs/design/m7-calibration-gates-rerun.md, section 7). Test-only and reported only: nothing is
//! gated on them and nothing is tuned to them. The set-up and the rule are the note's, committed
//! before the first flight.
use std::fmt::Write;

use vfs_core::math::DEG;
use vfs_core::types::{Controls, EnvironmentSnapshot, SimulationState};

use super::flight::{Flight, FlightError, Harness, trim_strips};
use super::gate_h::{KT, condition, env, the_harness};
use super::gate7::{Model, Sample};
use super::gate7r1::{Engine, Recovery};
use super::revision2::{harness, without_them};
use crate::aerodynamics::mass_properties;
use crate::dynamics::PHYSICS_DT;

mod at_stall;
mod both_airs;
mod fin_upright;
mod fitted;
mod full_scale;
mod inertia;
mod no_aileron;
pub(super) mod one_change;
mod past_90;
mod pitch_in_the_turn;
mod power_on_fin;
mod script2;
mod shielding;
mod skid;
mod utility;
mod what_rolls;
mod why_it_skids;

/// The trainer without the second profile revision's four tables, as every by-hand report here flew it
/// before them. Flown again beside its own run, a report has to start from this and not from the
/// profile (m7-strip-profile-revision-2.md).
fn before_the_tables() -> Harness {
    harness(without_them)
}

// The aircraft.
const PAYLOAD_KG: f64 = 71.0;
pub(super) const FUEL_KG: f64 = 72.0;
/// The F 172N's 160 HP against the trainer's 180, both at 2,700 rpm.
const POWER_RATIO: f64 = 160.0 / 180.0;
/// 120 HP, 75% of the F 172N's, W.
const THREE_QUARTERS_W: f64 = 0.75 * 160.0 * 745.7;

// The pilot: gate 7's constants, which a test holds to gate7.rs's lines.
const K_PHI: f64 = 1.5;
const K_P: f64 = 0.3;
const K_BETA: f64 = 3.0;
const RAMP_PER_S: f64 = 0.015;
const SPIN_RECOVERY_ELEVATOR: f64 = -0.2;
const PULL_GAIN: f64 = 0.1;
const PULL_TARGET: f64 = 2.5;
const SETTLE_S: f64 = 2.0;
const SPIN_PHASE_CAP_S: f64 = 20.0;

// The entry and the rule.
const RUDDER_IN_S: f64 = 1.0;
const HOLD_S: f64 = 7.0;
const RULE_S: f64 = 1.0;
/// G5's slowest spin, one turn in 15 s.
const SPIN_RATE: f64 = 24.0 * DEG;
const SPIRAL_BANK: f64 = 45.0 * DEG;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Power {
    Idle,
    ThreeQuarters,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    Normal,
    Spin,
    Spiral,
}

pub(super) struct Pair {
    pub(super) number: u32,
    pub(super) power: Power,
    pub(super) flaps_deg: f64,
    /// Against the rudder, degrees: the left entry's, then the right's.
    aileron_deg: [f64; 2],
    pub(super) recorded: [State; 2],
}

const fn pair(
    number: u32,
    power: Power,
    flaps_deg: f64,
    aileron_deg: [f64; 2],
    recorded: [State; 2],
) -> Pair {
    Pair { number, power, flaps_deg, aileron_deg, recorded }
}

use Power::{Full, Idle, ThreeQuarters};
use State::{Normal, Spin, Spiral};
/// The report's page 141. 41a's 0 to 10° is flown at 5°.
pub(super) const ENTRIES: [Pair; 10] = [
    pair(40, Idle, 0.0, [5.0, 5.0], [Normal, Normal]),
    pair(41, Idle, 10.0, [5.0, 5.0], [Normal, Normal]),
    pair(42, Idle, 20.0, [5.0, 4.0], [Normal, Normal]),
    pair(43, Idle, 40.0, [5.0, 3.0], [Normal, Normal]),
    pair(44, ThreeQuarters, 0.0, [10.0, 20.0], [Spin, Spin]),
    pair(45, ThreeQuarters, 10.0, [10.0, 10.0], [Spin, Spiral]),
    pair(46, ThreeQuarters, 20.0, [10.0, 10.0], [Spin, Spiral]),
    pair(47, ThreeQuarters, 40.0, [10.0, 5.0], [Spiral, Spin]),
    pair(48, Full, 0.0, [5.0, 10.0], [Spin, Spin]),
    pair(49, Full, 0.0, [0.0, 0.0], [Spin, Spin]),
];

/// The wing's mean quarter-chord x, by area.
fn quarter_chord_x(h: &Harness) -> f64 {
    h.p.reference.mean_point[0]
}

/// `h` at 905 kg with the F 172N's power, its airframe moved along x to put the CG at the wing's
/// quarter chord, and how far it moved.
pub(super) fn the_copy(h: &Harness) -> Result<(Harness, f64), FlightError> {
    let mut a = h.a.clone();
    a.payload_mass = PAYLOAD_KG;
    a.power *= POWER_RATIO;
    behind_the_quarter_chord(h, a, FUEL_KG, 0.0)
}

/// `h` flown as `a`, its airframe moved along x to put the CG with `fuel` `aft` meters behind the
/// wing's quarter chord, and how far it moved.
fn behind_the_quarter_chord(
    h: &Harness,
    a: vfs_core::types::AircraftDefinition,
    fuel: f64,
    aft: f64,
) -> Result<(Harness, f64), FlightError> {
    let by = mass_properties(&a, fuel).cg[0] + aft - quarter_chord_x(h);
    let mut d = h.d.clone();
    for panel in d.surfaces.iter_mut().flat_map(|s| &mut s.panels) {
        panel.root_leading_edge_m[0] += by;
        panel.tip_leading_edge_m[0] += by;
    }
    d.body.drag_point_m[0] += by;
    if let Some(point) = &mut d.body.side_force_point_m {
        point[0] += by;
    }
    d.propwash.hub_m[0] += by;
    let mut copy = Harness::new(a, d)?;
    (copy.settings, copy.propeller) = (h.settings, h.propeller);
    Ok((copy, by))
}

/// The engine's power at `s` and `c`, W: the torque that closing the throttle takes away.
fn shaft_power(
    h: &Harness,
    env: &EnvironmentSnapshot,
    s: &SimulationState,
    c: &Controls,
) -> Result<f64, FlightError> {
    let with = h.split(env, s, c)?.rpm_derivative;
    let without = h.split(env, s, &Controls { throttle: 0.0, ..*c })?.rpm_derivative;
    let per_rpm = std::f64::consts::PI / 30.0;
    Ok((with - without) * per_rpm * h.a.prop_inertia * s.rpm * per_rpm)
}

/// The steepest path, to 0.01°, whose trim needs no more than `power`, and whether the throttle's
/// stop is what limits it.
fn climb(
    h: &Harness,
    env: &EnvironmentSnapshot,
    kt: f64,
    flaps: f64,
    power: Power,
) -> Result<(f64, bool), FlightError> {
    // None where the throttle can't hold the path; else whether the power is within the target.
    let within = |path: f64| -> Option<bool> {
        let (flight, c, _) =
            trim_strips(h, env, &condition(kt, FUEL_KG, path), flaps, &mut h.scratch()).ok()?;
        if c.throttle >= 1.0 - 1e-6 {
            return None;
        }
        let watts = shaft_power(h, env, &flight.state, &c).ok()?;
        Some(power == Full || watts <= THREE_QUARTERS_W)
    };
    let (mut lo, mut hi) = (-5.0, 30.0);
    if within(lo) != Some(true) || within(hi) == Some(true) {
        return Err(FlightError::Refused("the set power's climb isn't between -5 and 30 degrees"));
    }
    let mut stop = within(hi).is_none();
    while hi - lo > 0.01 {
        let mid = 0.5 * (lo + hi);
        match within(mid) {
            Some(true) => lo = mid,
            other => {
                hi = mid;
                stop = other.is_none();
            }
        }
    }
    Ok((lo, stop))
}

/// The rule, over the hold's last second. `side` is +1 for right rudder, −1 for left.
fn judge(last: &[Sample], side: f64) -> State {
    let stalled = last.iter().all(|x| x.warning > 0.0);
    if !last.is_empty() && stalled && last.iter().all(|x| side * x.turn >= SPIN_RATE) {
        Spin
    } else if !stalled && last.iter().any(|x| side * x.phi > SPIRAL_BANK) {
        Spiral
    } else {
        Normal
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Settle,
    Entry,
    Hold,
    Recover,
    PullOut,
}

struct Start {
    flight: Flight,
    trim: Controls,
    /// The throttle from the entry on.
    throttle: f64,
    text: String,
}

/// An entry's trimmed start, at gate 7's start speed for the flaps, wings level: level for idle,
/// whose throttle closes at the entry as gate 7's does, or in the set power's climb.
fn start(h: &Harness, env: &EnvironmentSnapshot, entry: &Pair) -> Result<Start, FlightError> {
    let flaps_deg = entry.flaps_deg.min(30.0);
    let kt = if flaps_deg == 0.0 { 70.0 } else { 65.0 };
    let (path, stop) =
        if entry.power == Idle { (0.0, false) } else { climb(h, env, kt, flaps_deg / 30.0, entry.power)? };
    let p = condition(kt, FUEL_KG, path);
    let (flight, mut trim, _) = trim_strips(h, env, &p, flaps_deg / 30.0, &mut h.scratch())?;
    if entry.power == Full || stop {
        trim.throttle = 1.0;
    }
    let throttle = if entry.power == Idle { 0.0 } else { trim.throttle };
    let hp = shaft_power(h, env, &flight.state, &Controls { throttle, ..trim })? / 745.7;
    let short = if entry.power == ThreeQuarters && stop { " (full: 120 hp isn't reached)" } else { "" };
    let rpm = flight.state.rpm;
    let text = format!(
        "  start {kt} kt, path {path:.2}°, throttle {throttle:.3}{short}, {hp:.1} hp at {rpm:.0} rpm\n"
    );
    Ok(Start { flight, trim, throttle, text })
}

/// What a flight shows its watcher each tick: the flight, its sample, the commands in effect and
/// the phase.
pub(super) type Watch<'w> = &'w mut dyn FnMut(&Flight, &Sample, &Controls, Phase);

/// One entry's flight: what the rule calls it, and its report. An error is its own outcome.
pub(super) fn fly(
    h: &Harness,
    env: &EnvironmentSnapshot,
    entry: &Pair,
    right: bool,
    out: &mut String,
    mut history: Option<&mut String>,
    mut watch: Option<Watch>,
) -> Result<State, FlightError> {
    let side = if right { 1.0 } else { -1.0 };
    let Start { flight, trim, throttle, text } = start(h, env, entry)?;
    out.push_str(&text);
    let aileron = -side * entry.aileron_deg[usize::from(right)] * DEG / h.a.limits.aileron;
    let (tick, look) = (h.scratch(), h.scratch());
    let mut engine = Engine { h, model: Model::Strips, flight, tick, look };
    let mut c = trim;
    let mut phase = Phase::Settle;
    let mut since = 0.0;
    // The entry's start and the warning's onset: t and EAS.
    let mut entered: Option<(f64, f64)> = None;
    let mut onset: Option<(f64, f64)> = None;
    let (mut heading, mut top, mut lowest) = (0.0, 0.0, f64::INFINITY);
    let mut hold: Vec<Sample> = vec![];
    let mut verdict = None;
    let mut recovery = Recovery::default();
    let mut k: u64 = 0;
    loop {
        let t = k as f64 * PHYSICS_DT;
        let x = engine.observe(env, &c, t)?;
        if let Some(lines) = history.as_deref_mut().filter(|_| k.is_multiple_of(60)) {
            if phase == Phase::Hold {
                return Ok(Normal);
            }
            let w = x.wings.unwrap_or([f64::NAN; 2]);
            writeln!(
                lines,
                "{t:6.1} {:6.1} {:6.1} {:6.1} {:7.1} {:7.1} {:7.1} {:5.2} {:6.1} {:6.1} | {:6.3} {:6.3} {:6.3}",
                x.eas / KT,
                x.alpha / DEG,
                x.beta / DEG,
                x.phi / DEG,
                x.theta / DEG,
                x.turn / DEG,
                x.warning,
                w[0] / DEG,
                w[1] / DEG,
                c.elevator,
                c.aileron,
                c.rudder
            )
            .expect("a string");
        }
        if onset.is_none() && x.warning > 0.0 {
            onset = Some((t, x.eas));
        }
        if matches!(phase, Phase::Hold | Phase::Recover | Phase::PullOut) {
            lowest = f64::min(lowest, x.altitude);
        }
        let mut done = false;
        match phase {
            Phase::Settle if t >= SETTLE_S - 1e-9 => {
                (phase, since) = (Phase::Entry, t);
                entered = Some((t, x.eas));
            }
            Phase::Entry if c.elevator >= 1.0 => {
                (phase, since) = (Phase::Hold, t);
                (top, lowest) = (x.altitude, x.altitude);
                writeln!(
                    out,
                    "  the stop at {t:.1} s: {:.1} kt, bank {:.1}°, turn {:.1}°/s",
                    x.eas / KT,
                    x.phi / DEG,
                    x.turn / DEG
                )
                .expect("a string");
            }
            Phase::Hold => {
                heading += side * x.turn * PHYSICS_DT;
                if t - since >= HOLD_S - 1e-9 || heading.abs() >= 2.0 * std::f64::consts::PI {
                    let from = t - RULE_S - 1e-9;
                    let last: Vec<Sample> = hold.iter().copied().chain([x]).filter(|s| s.t >= from).collect();
                    let state = judge(&last, side);
                    verdict = Some(state);
                    let least = last.iter().map(|s| side * s.turn).fold(f64::INFINITY, f64::min);
                    let warned = last.iter().filter(|s| s.warning > 0.0).count();
                    let wings = x.wings.unwrap_or([f64::NAN; 2]);
                    writeln!(
                        out,
                        "  {state:?} after {:.1} s: turn toward the rudder at least {:.1}°/s over the last \
                         second, the warning on in {warned} of {}; bank {:.1}°, heading {:.0}°, α {:.1}° (left \
                         {:.1}°, right {:.1}°), β {:.1}°, {:.1} kt",
                        t - since,
                        least / DEG,
                        last.len(),
                        x.phi / DEG,
                        heading / DEG,
                        x.alpha / DEG,
                        wings[0] / DEG,
                        wings[1] / DEG,
                        x.beta / DEG,
                        x.eas / KT
                    )
                    .expect("a string");
                    (phase, since) = (Phase::Recover, t);
                    recovery.observe(&x);
                }
                hold.push(x);
            }
            Phase::Recover => {
                if recovery.observe(&x).is_some() {
                    (phase, since) = (Phase::PullOut, t);
                } else {
                    done = t - since >= SPIN_PHASE_CAP_S - 1e-9;
                }
            }
            Phase::PullOut => done = x.gamma >= 0.0 || t - since >= SPIN_PHASE_CAP_S - 1e-9,
            _ => {}
        }
        if let Some(watch) = watch.as_mut() {
            watch(&engine.flight, &x, &c, phase);
        }
        let bank_hold = (-K_PHI * x.phi - K_P * x.p).clamp(-1.0, 1.0);
        let beta_hold = (K_BETA * x.beta).clamp(-1.0, 1.0);
        c = match phase {
            Phase::Settle => Controls { aileron: bank_hold, rudder: beta_hold, ..trim },
            Phase::Entry => Controls {
                elevator: (trim.elevator + RAMP_PER_S * (t - since)).min(1.0),
                aileron: bank_hold,
                rudder: beta_hold,
                throttle,
                ..trim
            },
            Phase::Hold => {
                // From what the holds had, to the entry's own, over the ramp.
                let w = ((t - since) / RUDDER_IN_S).min(1.0);
                Controls {
                    elevator: 1.0,
                    aileron: bank_hold + w * (aileron - bank_hold),
                    rudder: beta_hold + w * (side - beta_hold),
                    throttle,
                    ..trim
                }
            }
            Phase::Recover => Controls {
                elevator: SPIN_RECOVERY_ELEVATOR,
                aileron: 0.0,
                rudder: recovery.rudder,
                throttle: 0.0,
                ..trim
            },
            Phase::PullOut => Controls {
                elevator: (trim.elevator + PULL_GAIN * (PULL_TARGET - x.nz)).clamp(-1.0, 1.0),
                aileron: 0.0,
                rudder: 0.0,
                throttle: 0.0,
                ..trim
            },
        };
        if done {
            let level = if x.gamma >= 0.0 { "level again" } else { "NOT level: the cap ended it" };
            writeln!(out, "  {level} at {t:.1} s, {:.0} ft lost from the rudder", (top - lowest) / 0.3048)
                .expect("a string");
            break;
        }
        engine.tick(env, &c)?;
        k += 1;
    }
    if let (Some((t0, v0)), Some((t1, v1))) = (entered, onset)
        && t1 > t0
    {
        writeln!(
            out,
            "  slowed at {:.2} kt/s to the warning at {:.1} kt",
            (v0 - v1) / KT / (t1 - t0),
            v1 / KT
        )
        .expect("a string");
    }
    Ok(verdict.expect("the hold ends before the flight does"))
}

/// The 20 entries on `h`'s copy, printed.
pub(super) fn entries_on(h: &Harness) {
    let env = env();
    let (copy, by) = the_copy(h).expect("the copy builds");
    let m = mass_properties(&copy.a, FUEL_KG);
    println!("the copy: {:.1} kg, the airframe moved {by:.4} m along x", m.mass);
    println!(
        "beside every line: the ailerons have no differential (20° up and down, the 172S's 20° and 15°),"
    );
    println!("and the elevator goes 25° each way (28° up and 23° down)");
    let mut agree = [[0u32; 2]; 3];
    for entry in &ENTRIES {
        for right in [false, true] {
            let id = format!("{}{}", entry.number, if right { 'b' } else { 'a' });
            let recorded = entry.recorded[usize::from(right)];
            let mut out = String::new();
            let flown = fly(&copy, &env, entry, right, &mut out, None, None);
            let word = match &flown {
                Ok(state) => format!("{state:?}"),
                Err(e) => format!("no result: {e}"),
            };
            println!(
                "{id}, {:?}, flaps {}°: {word}; the F 172N: {recorded:?}\n{out}",
                entry.power, entry.flaps_deg
            );
            let row = &mut agree[entry.power as usize];
            row[0] += u32::from(flown.is_ok_and(|s| s == recorded));
            row[1] += 1;
        }
    }
    for (power, [same, of]) in ["idle", "75%", "100%"].iter().zip(agree) {
        println!("{power}: {same} of {of} as the F 172N's");
    }
}

#[test]
#[ignore = "the F 172N's 20 spin entries at the estimates, reported only: by hand, in release, once"]
fn the_f_172n_s_entries_at_the_estimates() {
    entries_on(&the_harness());
}

/// Run 01's flights again, up to the stop, with their history every half second: they were already
/// turning there, before any rudder. The left and the right entry share it, and so do 48 and 49.
#[test]
#[ignore = "run 01's approaches to the stop, a report: by hand, in release"]
fn the_approaches_at_the_estimates() {
    let (copy, _) = the_copy(&the_harness()).expect("the copy builds");
    for entry in &ENTRIES[..9] {
        let mut lines = String::new();
        let flown = fly(&copy, &env(), entry, false, &mut String::new(), Some(&mut lines), None);
        println!("{}, {:?}, flaps {}°, {:?}", entry.number, entry.power, entry.flaps_deg, flown.err());
        println!(
            "     t    EAS      α      β       φ       θ    turn  warn   left  right |  elev   ail    rud"
        );
        println!("{lines}");
    }
}

#[test]
fn the_entries_are_the_report_s_counts() {
    let count = |power: Power, state: State| {
        ENTRIES.iter().filter(|e| e.power == power).flat_map(|e| e.recorded).filter(|s| *s == state).count()
    };
    assert_eq!([Normal, Spin, Spiral].map(|s| count(Idle, s)), [8, 0, 0]);
    assert_eq!([Normal, Spin, Spiral].map(|s| count(ThreeQuarters, s)), [0, 5, 3]);
    assert_eq!([Normal, Spin, Spiral].map(|s| count(Full, s)), [0, 4, 0]);
}

/// The copy weighs 905 kg with its CG at the wing's quarter chord, and moving the airframe changes
/// none of the loads on it: in straight flight the force is the same to rounding, and the moment
/// about the datum moves by the force's.
#[test]
fn the_copy_is_the_same_airframe_moved() {
    use super::evaluate::{Commands, Input, evaluate};
    use vfs_core::math::{add, cross, norm, sub};
    let h = the_harness();
    let (copy, by) = the_copy(&h).expect("the copy builds");
    let m = mass_properties(&copy.a, FUEL_KG);
    assert!((m.mass - 905.0).abs() < 1e-9, "{}", m.mass);
    assert!((quarter_chord_x(&copy) - m.cg[0]).abs() < 1e-12);
    for alpha in [2.0, 12.0, 25.0] {
        let input = |h: &Harness| Input {
            thrust_n: 500.0,
            ..super::checks::flight(&h.p, alpha * DEG, 3.0 * DEG, 40.0, 0.0, Commands::default())
        };
        let (one, two) = (
            evaluate(&h.p, &h.settings, &input(&h), &mut h.scratch()),
            evaluate(&copy.p, &copy.settings, &input(&copy), &mut copy.scratch()),
        );
        assert!(norm(sub(one.force, two.force)) <= 1e-9 * norm(one.force), "α {alpha}°: the force");
        let moved = add(one.moment, cross([by, 0.0, 0.0], one.force));
        assert!(norm(sub(moved, two.moment)) <= 1e-9 * norm(one.moment), "α {alpha}°: the moment");
    }
}

/// The copy's engine gives 160 HP at full throttle and 2,700 rpm at sea level, and 3/4 of the
/// throttle gives 3/4 of it.
#[test]
fn the_copy_s_engine_is_the_f_172n_s() {
    let (copy, _) = the_copy(&the_harness()).expect("the copy builds");
    let env = env();
    let (flight, c, _) =
        trim_strips(&copy, &env, &condition(90.0, FUEL_KG, 0.0), 0.0, &mut copy.scratch()).expect("it trims");
    let s = SimulationState { rpm: 2700.0, ..flight.state };
    let at = |throttle: f64| shaft_power(&copy, &env, &s, &Controls { throttle, ..c }).unwrap() / 745.7;
    assert!((at(1.0) - 160.0).abs() < 0.2, "{}", at(1.0));
    assert!((at(0.75) - 0.75 * at(1.0)).abs() < 1e-9);
}

/// The pilot's constants are gate 7's, line for line.
#[test]
fn the_pilot_is_gate_7_s() {
    let (own, gate7) = (include_str!("spin_entries.rs"), include_str!("gate7.rs"));
    let names = [
        "K_PHI",
        "K_P",
        "K_BETA",
        "RAMP_PER_S",
        "SPIN_RECOVERY_ELEVATOR",
        "PULL_GAIN",
        "PULL_TARGET",
        "SETTLE_S",
        "SPIN_PHASE_CAP_S",
    ];
    for name in names {
        let line = |text: &'static str| text.lines().find(|l| l.starts_with(&format!("const {name}: ")));
        assert!(line(own).is_some() && line(own) == line(gate7), "{name}");
    }
}

/// Every start trims, at its power. This flies nothing.
#[test]
fn every_entry_starts_at_its_power() {
    let (copy, _) = the_copy(&the_harness()).expect("the copy builds");
    let env = env();
    for entry in &ENTRIES {
        let s = start(&copy, &env, entry).unwrap_or_else(|e| panic!("{}: {e}", entry.number));
        print!("{}, {:?}:\n{}", entry.number, entry.power, s.text);
        let hp = shaft_power(&copy, &env, &s.flight.state, &Controls { throttle: s.throttle, ..s.trim })
            .unwrap()
            / 745.7;
        match entry.power {
            Idle => assert_eq!(hp, 0.0),
            ThreeQuarters => assert!((hp - 120.0).abs() < 0.5 || s.throttle == 1.0, "{hp}"),
            Full => assert!(s.throttle == 1.0 && hp > 100.0 && hp < 160.0, "{hp}"),
        }
    }
}

#[test]
fn the_rule_calls_each_state() {
    let x = |turn: f64, warning: f64, phi: f64| Sample {
        turn: turn * DEG,
        warning,
        phi: phi * DEG,
        ..Sample::default()
    };
    let last = |s: Sample| vec![s; 120];
    for side in [-1.0, 1.0] {
        assert_eq!(judge(&last(x(side * 90.0, 1.0, side * 50.0)), side), Spin);
        assert_eq!(judge(&last(x(side * 23.9, 1.0, side * 50.0)), side), Normal, "stalled and slow");
        assert_eq!(judge(&last(x(-side * 90.0, 1.0, side * 50.0)), side), Normal, "the other way");
        assert_eq!(judge(&last(x(side * 90.0, 0.0, side * 50.0)), side), Spiral, "flying, steeply banked");
        assert_eq!(judge(&last(x(side * 90.0, 0.0, side * 44.0)), side), Normal);
        // One unstalled tick isn't a spin.
        let mut mixed = last(x(side * 90.0, 1.0, side * 50.0));
        mixed[60].warning = 0.0;
        assert_eq!(judge(&mixed, side), Spiral);
    }
    assert_eq!(judge(&[], 1.0), Normal);
    assert_eq!(judge(&last(x(f64::NAN, 1.0, 0.0)), 1.0), Normal, "a NaN isn't a spin");
}
