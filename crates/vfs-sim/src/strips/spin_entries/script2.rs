//! The second script for the F 172N's 20 entries (docs/design/m7-stall-spin-diagnosis.md, part
//! 2), timed from the report's plot of 44a (page 130). Reported only: nothing is gated on it and
//! nothing is tuned to it. No rule here calls a spin: the height lost and each entry's own numbers
//! stand beside the trial's.
use std::fmt::Write;

use vfs_core::math::DEG;
use vfs_core::types::{Controls, EnvironmentSnapshot};

use super::super::flight::{FlightError, Harness};
use super::super::gate_h::{KT, env, the_harness};
use super::super::gate7::{Model, Sample};
use super::super::gate7r1::{Engine, Recovery};
use super::*;

/// The pull starts at this many times the entry's own V_S1.
const PULL_AT: f64 = 1.33;
/// The elevator's way from where it is to the stop: s from the pull, and the fraction.
const PULL: [[f64; 2]; 6] = [[0.0, 0.0], [2.8, 0.28], [3.8, 0.31], [4.8, 0.67], [6.3, 0.90], [8.3, 1.0]];
/// The rudder's start, from the pull, and how long it takes to be full.
const RUDDER_AT_S: f64 = 2.3;
const RUDDER_TAKES_S: f64 = 2.0;
/// When the ailerons leave the bank hold and when they're at the table's angle, from the rudder's
/// start.
const AILERONS_S: [f64; 2] = [1.0, 2.5];
/// The least hold with power, and the hold at idle, from the rudder's start.
const LEAST_HOLD_S: f64 = 3.0;
const IDLE_HOLD_S: f64 = 9.0;
/// "Departed before the rudder": gate 7's own break, or its slowest spin's turn.
const BREAK_BANK: f64 = 15.0 * DEG;
/// Page 73's line, and the one that parts the 20 entries.
const LINE_FT: f64 = 300.0;

/// The table's own numbers for a pair, the left entry's then the right's: V_S1 in kt, N in s
/// ("stop after N s"; none at idle) and the height lost in ft.
pub(super) struct Trial {
    stall_kt: [f64; 2],
    stop_after_s: Option<[f64; 2]>,
    lost_ft: [f64; 2],
}

const fn trial(stall_kt: [f64; 2], stop_after_s: Option<[f64; 2]>, lost_ft: [f64; 2]) -> Trial {
    Trial { stall_kt, stop_after_s, lost_ft }
}

/// Page 141, in [`ENTRIES`]'s order.
pub(super) const TRIALS: [Trial; 10] = [
    trial([45.0, 45.0], None, [200.0, 250.0]),
    trial([45.0, 43.0], None, [200.0, 250.0]),
    trial([43.0, 42.0], None, [200.0, 250.0]),
    trial([41.0, 42.0], None, [200.0, 150.0]),
    trial([38.0, 40.0], Some([6.0, 2.0]), [650.0, 700.0]),
    trial([35.0, 38.0], Some([1.0, 3.0]), [700.0, 300.0]),
    trial([35.0, 37.0], Some([3.0, 2.0]), [500.0, 250.0]),
    trial([32.0, 35.0], Some([2.0, 1.0]), [250.0, 700.0]),
    trial([40.0, 38.0], Some([2.0, 2.0]), [600.0, 500.0]),
    trial([38.0, 36.0], Some([1.0, 2.0]), [700.0, 500.0]),
];

/// 44a's plot, in the report's signs: t s, IAS kt, elevator (pull negative), rudder and aileron
/// (left positive), bank, heading, α and β, all in °. The pull is at 8.2 s. The rudder's axis ends
/// at 20°.
const PLOT_PULL_S: f64 = 8.2;
const PLOT: [[f64; 9]; 12] = [
    [8.0, 52.1, -7.4, 0.9, -2.0, -4.0, 316.0, 16.0, 5.0],
    [8.2, 50.6, -7.4, 0.9, -1.7, -1.0, 316.0, 18.0, 5.0],
    [10.0, 47.7, -10.8, 0.9, -2.0, -4.0, 317.0, 23.0, 8.0],
    [10.5, 46.0, -11.9, 1.2, -2.0, -1.0, 317.0, 23.0, 8.0],
    [12.0, 44.6, -13.5, 15.1, -5.1, -4.0, 308.0, 24.0, 18.0],
    [12.5, 46.0, -15.9, 17.8, -9.3, -9.0, 304.0, 27.0, 20.0],
    [13.0, 44.6, -20.5, 19.6, -10.5, -12.0, 299.0, 29.0, 27.0],
    [14.0, 40.0, -24.0, 20.0, -10.5, -13.0, 296.0, 33.0, 33.0],
    [15.0, 40.0, -25.2, 20.0, -8.7, -13.0, 296.0, 34.0, 31.0],
    [16.0, 40.0, -26.5, 20.0, -9.8, -16.0, 293.0, 31.0, 28.0],
    [17.0, 40.0, -26.7, 20.0, -13.5, -40.0, 284.0, 29.0, 25.0],
    [17.5, 41.7, -5.5, 0.4, -11.4, -58.0, 283.0, 25.0, 10.0],
];

/// The elevator's fraction of the way to the stop, `s` seconds into the pull.
fn pulled(s: f64) -> f64 {
    let after = PULL.partition_point(|p| p[0] <= s);
    match (after, PULL.get(after)) {
        (0, _) => 0.0,
        (_, None) => 1.0,
        (_, Some(next)) => {
            let last = PULL[after - 1];
            last[1] + (s - last[0]) / (next[0] - last[0]) * (next[1] - last[1])
        }
    }
}

/// How far the rudder and the ailerons have gone from the holds' to the entry's own, `s` seconds
/// from the rudder's start.
fn crossed(s: f64) -> [f64; 2] {
    let [from, to] = AILERONS_S;
    [s / RUDDER_TAKES_S, (s - from) / (to - from)].map(|w| w.clamp(0.0, 1.0))
}

/// The hold from the rudder's start, s.
fn hold_for(stop_after_s: Option<f64>) -> f64 {
    stop_after_s.map_or(IDLE_HOLD_S, |n| n.max(LEAST_HOLD_S))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Settle,
    Approach,
    Pull,
    Hold,
    Recover,
    PullOut,
}

/// How an entry ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Outcome {
    /// Past the break's bank or turn when the rudder went in.
    departed: bool,
    /// From the rudder's start to the lowest point, ft; a least value unless `level`.
    lost_ft: f64,
    /// Flying level again before the caps.
    level: bool,
}

impl Outcome {
    /// Whether it lost more than the line; none where the caps leave that open.
    fn over(&self) -> Option<bool> {
        (self.level || self.lost_ft > LINE_FT).then_some(self.lost_ft > LINE_FT)
    }

    /// Whether it's on the trial's side of the line. A departure before the rudder never is.
    fn matches(&self, lost_ft: f64) -> bool {
        !self.departed && self.over() == Some(lost_ft > LINE_FT)
    }
}

/// `x` in a line, the turn and the bank toward the rudder.
fn state(x: &Sample, side: f64, heading: f64) -> String {
    let w = x.wings.unwrap_or([f64::NAN; 2]);
    format!(
        "bank {:.1}° and turn {:.1}°/s toward the rudder, heading changed {:.0}°, α {:.1}° (left {:.1}°, right \
         {:.1}°), β {:.1}°, {:.1} kt, the warning {:.2}",
        side * x.phi / DEG,
        side * x.turn / DEG,
        heading / DEG,
        x.alpha / DEG,
        w[0] / DEG,
        w[1] / DEG,
        x.beta / DEG,
        x.eas / KT,
        x.warning
    )
}

/// What a flight shows its watcher each tick: its sample, the commands in effect, the stage and
/// the seconds from the pull. It returns true to end the flight there.
pub(super) type Look<'l> = &'l mut dyn FnMut(&Sample, &Controls, Stage, f64) -> bool;

/// One entry by the second script: how it ended, or none where `look` ended it.
pub(super) fn fly_2(
    h: &Harness,
    env: &EnvironmentSnapshot,
    (entry, trial): (&Pair, &Trial),
    right: bool,
    out: &mut String,
    look: Look,
) -> Result<Option<Outcome>, FlightError> {
    let (which, side) = (usize::from(right), if right { 1.0 } else { -1.0 });
    let Start { flight, trim, throttle, text } = start(h, env, entry)?;
    out.push_str(&text);
    let aileron = -side * entry.aileron_deg[which] * DEG / h.a.limits.aileron;
    let pull_at = PULL_AT * trial.stall_kt[which] * KT;
    let stop_after = trial.stop_after_s.map(|n| n[which]);
    let mut engine = Engine { h, model: Model::Strips, flight, tick: h.scratch(), look: h.scratch() };
    let mut c = trim;
    let (mut stage, mut since) = (Stage::Settle, 0.0);
    let mut approach: Vec<[f64; 2]> = vec![];
    // The pull's start and the elevator there.
    let (mut pull, mut from) = (f64::INFINITY, 0.0);
    let (mut departed, mut heading, mut peak) = (false, 0.0, f64::NEG_INFINITY);
    let (mut top, mut lowest) = (0.0, f64::INFINITY);
    let mut at_n = stop_after;
    let mut recovery = Recovery::default();
    for k in 0u64.. {
        let t = k as f64 * PHYSICS_DT;
        let x = engine.observe(env, &c, t)?;
        if matches!(stage, Stage::Hold | Stage::Recover | Stage::PullOut) {
            lowest = f64::min(lowest, x.altitude);
        }
        let mut done = false;
        match stage {
            Stage::Settle if t >= SETTLE_S - 1e-9 => (stage, since) = (Stage::Approach, t),
            Stage::Approach => {
                approach.push([t, x.eas / KT]);
                if x.eas <= pull_at {
                    (stage, since, pull, from) = (Stage::Pull, t, t, c.elevator);
                    let rate = |over: f64| {
                        let then = approach[approach.partition_point(|a| a[0] < t - over)];
                        (then[1] - x.eas / KT) / (t - then[0])
                    };
                    writeln!(
                        out,
                        "  the pull at {t:.1} s, {:.1} kt, elevator {:+.3}; slowing at {:.2} kt/s over the approach and \
                         {:.2} over its last 3 s, the trial's 1",
                        x.eas / KT,
                        c.elevator,
                        rate(f64::INFINITY),
                        rate(3.0)
                    )
                    .expect("a string");
                } else if c.elevator >= 1.0 {
                    return Err(FlightError::Refused("the stop came before the pull's speed"));
                }
            }
            Stage::Pull if t - pull >= RUDDER_AT_S - 1e-9 => {
                (stage, since) = (Stage::Hold, t);
                (top, lowest, peak) = (x.altitude, x.altitude, x.alpha);
                departed = x.phi.abs() > BREAK_BANK || x.turn.abs() >= SPIN_RATE;
                let word = if departed { "DEPARTED BEFORE THE RUDDER" } else { "the rudder" };
                writeln!(out, "  {word} at {t:.1} s: {}", state(&x, side, 0.0)).expect("a string");
            }
            Stage::Hold => {
                heading += side * x.turn * PHYSICS_DT;
                peak = peak.max(x.alpha);
                if let Some(n) = at_n.filter(|n| t - since >= n - 1e-9) {
                    writeln!(out, "  at the table's {n:.0} s: {}", state(&x, side, heading))
                        .expect("a string");
                    at_n = None;
                }
                let turned = heading.abs() >= 2.0 * std::f64::consts::PI;
                if turned || t - since >= hold_for(stop_after) - 1e-9 {
                    if let Some(n) = at_n {
                        writeln!(out, "  a full turn came before the table's {n:.0} s").expect("a string");
                    }
                    writeln!(
                        out,
                        "  the hold's end, {:.1} s from the rudder: {}; the peak α {:.1}°",
                        t - since,
                        state(&x, side, heading),
                        peak / DEG
                    )
                    .expect("a string");
                    (stage, since) = (Stage::Recover, t);
                    recovery.observe(&x);
                }
            }
            Stage::Recover => {
                if recovery.observe(&x).is_some() {
                    writeln!(out, "  the recovery stopped it in {:.1} s", t - since).expect("a string");
                    (stage, since) = (Stage::PullOut, t);
                } else if t - since >= SPIN_PHASE_CAP_S - 1e-9 {
                    writeln!(
                        out,
                        "  the recovery DIDN'T STOP IT in {SPIN_PHASE_CAP_S:.0} s: {}",
                        state(&x, side, heading)
                    )
                    .expect("a string");
                    done = true;
                }
            }
            Stage::PullOut => done = x.gamma >= 0.0 || t - since >= SPIN_PHASE_CAP_S - 1e-9,
            _ => {}
        }
        if look(&x, &c, stage, t - pull) {
            return Ok(None);
        }
        if done {
            // A recovery that didn't stop has no lowest point yet, whatever its path just then.
            let level = stage == Stage::PullOut && x.gamma >= 0.0;
            let lost_ft = (top - lowest) / 0.3048;
            let least = if level { "" } else { "at least " };
            writeln!(
                out,
                "  {least}{lost_ft:.0} ft lost from the rudder's start; the trial's {:.0}",
                trial.lost_ft[which]
            )
            .expect("a string");
            return Ok(Some(Outcome { departed, lost_ft, level }));
        }
        let bank_hold = (-K_PHI * x.phi - K_P * x.p).clamp(-1.0, 1.0);
        let beta_hold = (K_BETA * x.beta).clamp(-1.0, 1.0);
        c = match stage {
            Stage::Settle => Controls { aileron: bank_hold, rudder: beta_hold, ..trim },
            Stage::Approach => Controls {
                elevator: (trim.elevator + RAMP_PER_S * (t - since)).min(1.0),
                aileron: bank_hold,
                rudder: beta_hold,
                throttle,
                ..trim
            },
            Stage::Pull | Stage::Hold => {
                let [rudder, ailerons] = if stage == Stage::Hold { crossed(t - since) } else { [0.0, 0.0] };
                Controls {
                    elevator: from + pulled(t - pull) * (1.0 - from),
                    aileron: bank_hold + ailerons * (aileron - bank_hold),
                    rudder: beta_hold + rudder * (side - beta_hold),
                    throttle,
                    ..trim
                }
            }
            Stage::Recover => Controls {
                elevator: SPIN_RECOVERY_ELEVATOR,
                aileron: 0.0,
                rudder: recovery.rudder,
                throttle: 0.0,
                ..trim
            },
            Stage::PullOut => Controls {
                elevator: (trim.elevator + PULL_GAIN * (PULL_TARGET - x.nz)).clamp(-1.0, 1.0),
                aileron: 0.0,
                rudder: 0.0,
                throttle: 0.0,
                ..trim
            },
        };
        engine.tick(env, &c)?;
    }
    unreachable!("the loop returns")
}

/// The model's surfaces at `c` in the report's signs: elevator, rudder and aileron, °.
fn surfaces(h: &Harness, c: &Controls) -> [f64; 3] {
    let l = &h.a.limits;
    [-c.elevator * l.elevator, -c.rudder * l.rudder, -c.aileron * l.aileron].map(|v| v / DEG)
}

/// A line of 44a's comparison: s from the pull, then the plot's columns, the heading from the
/// pull's.
fn line(name: &str, v: [f64; 9]) -> String {
    let [s, ias, elevator, rudder, aileron, bank, heading, alpha, beta] = v;
    format!(
        "  {name:<9} {s:5.1} {ias:6.1} {elevator:7.1} {rudder:7.1} {aileron:7.1} {bank:7.1} {heading:7.1} \
         {alpha:6.1} {beta:6.1}"
    )
}

/// The 20 entries by the second script on `h`'s copy, printed.
pub(super) fn entries_by_the_second_script(h: &Harness) {
    let env = env();
    let (copy, _) = the_copy(h).expect("the copy builds");
    println!("the F 172N's 20 entries by the second script; no rule calls a spin");
    println!(
        "the height is from the rudder's start to the lowest point. Page 73 links over 300 ft to spiral"
    );
    println!(
        "dives as well as spins, some type H flights lost 500 to 700 ft with no tendency to spin, and the"
    );
    println!("recovery here isn't the trial's");
    let mut same = [[0u32; 2]; 3];
    let mut compared = String::new();
    for pair in ENTRIES.iter().zip(&TRIALS) {
        let (entry, trial) = pair;
        for right in [false, true] {
            let which = usize::from(right);
            let id = format!("{}{}", entry.number, ["a", "b"][which]);
            let (mut out, mut rows) = (String::new(), PLOT.iter().peekable());
            let (mut heading, mut last) = (0.0, None::<f64>);
            let mut look = |x: &Sample, c: &Controls, _: Stage, s: f64| {
                if id != "44a" {
                    return false;
                }
                if s >= 0.0 {
                    heading += last.map_or(0.0, |t| x.turn * (x.t - t));
                    last = Some(x.t);
                }
                // The plot's row before the pull has no tick here: the pull's time isn't known yet.
                while let Some(row) = rows.next_if(|r| s >= r[0] - PLOT_PULL_S - 1e-9) {
                    let mut plot = *row;
                    plot[0] -= PLOT_PULL_S;
                    plot[6] -= PLOT[1][6];
                    writeln!(compared, "{}", line("F 172N", plot)).expect("a string");
                    if plot[0] < 0.0 {
                        continue;
                    }
                    let [elevator, rudder, aileron] = surfaces(&copy, c);
                    let deg = |v: f64| v / DEG;
                    let own = [
                        s,
                        x.eas / KT,
                        elevator,
                        rudder,
                        aileron,
                        deg(x.phi),
                        deg(heading),
                        deg(x.alpha),
                        deg(x.beta),
                    ];
                    writeln!(compared, "{}", line("the model", own)).expect("a string");
                }
                false
            };
            let flown = fly_2(&copy, &env, pair, right, &mut out, &mut look);
            let word = match &flown {
                Ok(Some(o)) if o.departed => "departed before the rudder, so no match",
                Ok(Some(o)) => match o.over() {
                    Some(true) => "over 300 ft",
                    Some(false) => "300 ft or less",
                    None => "not over 300 ft yet when the cap ended it, so no match",
                },
                Ok(None) => "ended early",
                Err(_) => "no result",
            };
            if let Err(e) = &flown {
                writeln!(out, "  no result: {e}").expect("a string");
            }
            println!(
                "\n{id}, {:?}, flaps {}°: {word}; the F 172N: {:.0} ft, recorded as {:?}\n{out}",
                entry.power, entry.flaps_deg, trial.lost_ft[which], entry.recorded[which]
            );
            let row = &mut same[entry.power as usize];
            row[0] += u32::from(matches!(flown, Ok(Some(o)) if o.matches(trial.lost_ft[which])));
            row[1] += 1;
        }
    }
    for (power, [same, of]) in ["idle", "75%", "100%"].iter().zip(same) {
        println!("{power}: {same} of {of} on the F 172N's side of 300 ft");
    }
    println!(
        "\n44a beside its plot, in the report's signs; the plot's rudder stops at its axis's 20°, its α is"
    );
    println!("the vane's, which reads high, and the heading is the change since the pull");
    println!("                s    kt    elev  rudder    ail    bank heading      α      β");
    print!("{compared}");
}

#[test]
#[ignore = "the second script's 20 entries at the estimates, reported only: by hand, in release, once, after its review"]
fn the_second_script_at_the_estimates() {
    entries_by_the_second_script(&the_harness());
}

/// The three schedules, at 44a's own times.
#[test]
fn the_script_is_44a_s_timing() {
    for [s, fraction] in PULL {
        assert!((pulled(s) - fraction).abs() < 1e-12, "{s} s");
    }
    assert_eq!([pulled(-1.0), pulled(20.0)], [0.0, 1.0]);
    assert!((pulled(1.4) - 0.14).abs() < 1e-12 && (pulled(4.3) - 0.49).abs() < 1e-12);
    // The fractions are the plot's, from the pull's elevator to its furthest aft, −26.7°.
    let plotted = |s: f64| {
        let row = PLOT.iter().find(|r| (r[0] - PLOT_PULL_S - s).abs() < 1e-9).expect("a plotted time");
        (row[2] - PLOT[1][2]) / (PLOT[10][2] - PLOT[1][2])
    };
    for (s, near) in [(3.8, 0.32), (4.8, 0.68)] {
        assert!((plotted(s) - near).abs() < 0.011 && (pulled(s) - plotted(s)).abs() < 0.02, "{s} s");
    }
    assert_eq!(crossed(0.0), [0.0, 0.0]);
    assert_eq!(crossed(1.0), [0.5, 0.0]);
    assert_eq!(crossed(1.75), [0.875, 0.5]);
    assert_eq!(crossed(2.5), [1.0, 1.0]);
    assert_eq!([None, Some(1.0), Some(3.0), Some(6.0)].map(hold_for), [9.0, 3.0, 3.0, 6.0]);
}

/// The table's rows: over 300 ft is each recorded spin and nothing else, and only the entries with
/// power have an N.
#[test]
fn the_trials_are_the_report_s() {
    for (entry, trial) in ENTRIES.iter().zip(&TRIALS) {
        assert_eq!(entry.power == Idle, trial.stop_after_s.is_none(), "{}", entry.number);
        for (recorded, lost) in entry.recorded.iter().zip(trial.lost_ft) {
            assert_eq!(*recorded == Spin, lost > LINE_FT, "{}: {lost} ft", entry.number);
        }
    }
}

#[test]
fn a_match_needs_a_side_of_the_line() {
    let one = |departed, lost_ft, level| Outcome { departed, lost_ft, level };
    assert!(one(false, 500.0, true).matches(650.0) && !one(false, 500.0, true).matches(300.0));
    assert!(one(false, 300.0, true).matches(300.0) && !one(false, 300.0, true).matches(500.0));
    // Still going down at the cap: over the line is known, under it isn't.
    assert!(one(false, 500.0, false).matches(650.0));
    assert!(!one(false, 200.0, false).matches(250.0) && !one(false, 200.0, false).matches(650.0));
    assert!(!one(true, 500.0, true).matches(650.0));
}

/// 48b's approach reaches its pull speed, and 0.5 s into the pull, before anything the script
/// reports, the elevator is on its way and the holds still have the rudder and the ailerons.
#[test]
fn the_pull_starts_at_its_speed() {
    let (copy, _) = the_copy(&the_harness()).expect("the copy builds");
    let (mut first, mut last) = (None::<(f64, f64)>, None::<(f64, Controls)>);
    let mut look = |x: &Sample, c: &Controls, stage: Stage, s: f64| {
        if stage == Stage::Pull {
            first.get_or_insert((x.eas / KT, c.elevator));
            last = Some((s, *c));
        }
        s >= 0.5
    };
    let mut out = String::new();
    let ended = fly_2(&copy, &env(), (&ENTRIES[8], &TRIALS[8]), true, &mut out, &mut look).expect("it flies");
    print!("{out}");
    assert_eq!(ended, None);
    let ((kt, from), (s, c)) = (first.expect("the pull"), last.expect("the pull"));
    assert!(kt <= PULL_AT * 38.0 && kt > PULL_AT * 38.0 - 0.05, "{kt} kt");
    // The commands in effect are the tick before's.
    let expected = from + pulled(s - PHYSICS_DT) * (1.0 - from);
    assert!((c.elevator - expected).abs() < 1e-9, "{} against {expected}", c.elevator);
    assert!(c.rudder.abs() < 0.5 && c.aileron.abs() < 0.5 && c.throttle == 1.0);
}
