//! Gate 7, revision 1 (docs/design/m7-strip-step4b-revision1.md, approved in bus `da3ba73e`):
//! gate 7's 27 flights with revision 1's scripted pilot. `strips/gate7.rs` stays as frozen, with
//! its tests and run 41's result. This module flies the same flights (`gate7::flights`) through
//! the same harness, with three changes to the pilot, each a fault the diagnosis placed in the
//! pilot, not the model:
//! - **the skids (W1-W4, section 1):** a skid settle of T_S before the entry, the rudder at the
//!   flight's ±0.5, the elevator and the throttle at the trim's, the bank hold at φ_c 0, and the
//!   break not armed. The throttle goes to idle at the entry's first tick, as gate7.rs's does;
//! - **the spin entry (P1-P8, section 2):** the handbook's. From the warning's onset the elevator
//!   ramps to full aft over T_E and the rudder to full in the spin's direction over its last
//!   T_R, the ailerons neutral and idle. The pro-spin starts at the ramps' end, and the turns
//!   count from there. The break is recorded and drives nothing;
//! - **the recovery (P1-P8, section 3):** full rudder against the measured rotation, neutral at
//!   the first tick below the stop rate, which opens a 1 s window, and back in against the
//!   rotation if it resumes inside the window. The stop is the first tick of the window that
//!   completes.
//!
//! Gate 7's G1-G4 are gate7.rs's own `verdicts`, unchanged. G5 reads the pro-spin from the ramps'
//! end. G6 counts the absolute turns from the first recovery action to the stop and gains "stays
//! stopped": the warning at 0 from the stop to level flight (section 4).
//!
//! Everything else is gate7.rs's: the flights, loadings and start speeds, the settle, the bank
//! roll-in and the slow entry, the stall recovery, the throttle schedule, the β hold's law, the
//! events and their thresholds. gate7.rs's private constants are repeated here.
//! `the_constants_repeated_from_gate7_are_gate7_s` checks each such line against gate7.rs's source,
//! and `the_pilot_s_constants_print_as_gate7_s` their values against `gate7::constants`. The
//! engine, the observer, `Held`, the start's trim and the history's line are copied from gate7.rs
//! as they are. `the_s_and_b_flights_fly_as_gate7_s_on_the_legacy` flies the 15 flights whose
//! script revision 1 doesn't change, on the legacy, through both modules, and requires the same
//! records.
//!
//! The tests:
//! - in every run: the two constant checks, the S and B flights' check, the ramps, the
//!   recovery's stop on made-up turn rates, and section 5's two shakedown rules on made-up
//!   records. None of them flies a W or P flight;
//! - ignored, each run once by hand in release, its output committed before it's read:
//!   - `gate_7_revision_1_shakedown_the_pilot_on_the_legacy`: runs 47 and 47b to 47d, section 5's shakedown;
//!   - `gate_7_revision_1_the_strips`: run 48, the gate, once.
use vfs_core::flight_model::StripAerodynamicsState;
use vfs_core::geodesy::{EARTH_RATE, from_ecef, ned_basis, ned_quaternion};
use vfs_core::math::{DEG, clamp, dot, euler, norm, qconj, qmul, qnormalize, rotate, sub, unrotate};
use vfs_core::types::{Controls, EnvironmentSnapshot, SimulationState};

use super::evaluate::{Downwash, Scratch};
use super::flight::{Flight, FlightError, Harness, trim_strips, trim_with};
use super::gate_h::{KT, condition, env, the_harness};
use super::gate7::{self, Break, Model, Sample, Script, Spec, SpinRecord, flights};
use super::geometry::WING;
use crate::aerodynamics::evaluate_forces_legacy_view;
use crate::dynamics::{PHYSICS_DT, advance, derivatives};

// The pilot, gate7.rs's (the step 4b note's section 4), repeated.
const K_PHI: f64 = 1.5;
const K_P: f64 = 0.3;
const K_BETA: f64 = 3.0;
const RUDDER_SIGN: f64 = 1.0;
const RAMP_PER_S: f64 = 0.015;
const STALL_RECOVERY_OFFSET: f64 = -0.2;
const STALL_RECOVERY_HOLD_S: f64 = 1.0;
const SPIN_RECOVERY_ELEVATOR: f64 = -0.2;
const PULL_GAIN: f64 = 0.1;
const PULL_TARGET: f64 = 2.5;
const SETTLE_S: f64 = 2.0;
const ROLL_IN_S: f64 = 6.0;
const SKID_RUDDER: f64 = 0.5;

// The events and the gates, gate7.rs's, frozen, repeated.
const BREAK_Q: f64 = -2.0 * DEG;
const BREAK_Q_S: f64 = 0.25;
const BREAK_BANK: f64 = 15.0 * DEG;
const BREAK_FULL_AFT_S: f64 = 3.0;
const RECOVERED_BANK: f64 = 10.0 * DEG;
const RECOVERED_SPEED: f64 = 1.2;
const RECOVERY_S: f64 = 15.0;
const SPIN_MIN_S: f64 = 3.0;
const SPIN_CAP_S: f64 = 15.0;
const STOPPED_RATE: f64 = 15.0 * DEG;
const STOPPED_S: f64 = 1.0;
const G4_WINDOW_S: f64 = 2.0;
const G5_DELAY_S: f64 = 1.0;
const SPIN_PHASE_CAP_S: f64 = 20.0;
const LEVEL_S: f64 = 2.0;
const HISTORY_EVERY: u64 = 60;
const RHO0: f64 = 1.225;
const G0: f64 = 9.80665;

/// Every line above that repeats one of gate7.rs's, as gate7.rs has it.
const FROZEN_LINES: [&str; 31] = [
    "const K_PHI: f64 = 1.5;",
    "const K_P: f64 = 0.3;",
    "const K_BETA: f64 = 3.0;",
    "const RUDDER_SIGN: f64 = 1.0;",
    "const RAMP_PER_S: f64 = 0.015;",
    "const STALL_RECOVERY_OFFSET: f64 = -0.2;",
    "const STALL_RECOVERY_HOLD_S: f64 = 1.0;",
    "const SPIN_RECOVERY_ELEVATOR: f64 = -0.2;",
    "const PULL_GAIN: f64 = 0.1;",
    "const PULL_TARGET: f64 = 2.5;",
    "const SETTLE_S: f64 = 2.0;",
    "const ROLL_IN_S: f64 = 6.0;",
    "const SKID_RUDDER: f64 = 0.5;",
    "const BREAK_Q: f64 = -2.0 * DEG;",
    "const BREAK_Q_S: f64 = 0.25;",
    "const BREAK_BANK: f64 = 15.0 * DEG;",
    "const BREAK_FULL_AFT_S: f64 = 3.0;",
    "const RECOVERED_BANK: f64 = 10.0 * DEG;",
    "const RECOVERED_SPEED: f64 = 1.2;",
    "const RECOVERY_S: f64 = 15.0;",
    "const SPIN_MIN_S: f64 = 3.0;",
    "const SPIN_CAP_S: f64 = 15.0;",
    "const STOPPED_RATE: f64 = 15.0 * DEG;",
    "const STOPPED_S: f64 = 1.0;",
    "const G4_WINDOW_S: f64 = 2.0;",
    "const G5_DELAY_S: f64 = 1.0;",
    "const SPIN_PHASE_CAP_S: f64 = 20.0;",
    "const LEVEL_S: f64 = 2.0;",
    "const HISTORY_EVERY: u64 = 60;",
    "const RHO0: f64 = 1.225;",
    "const G0: f64 = 9.80665;",
];

// Revision 1's pilot (sections 1, 2 and 5). They move only in the legacy shakedown, by section
// 5's rules, each move recorded with its reason, and never from a strips flight.

/// The skid settle, s (section 1). It may only lengthen, in 2 s steps (section 5). 6 s as
/// proposed. Runs 47 (6 s) and 47b (8 s) flew the settle at idle and didn't meet the rule; with
/// the trim's power kept through the settle, it started again from 6 s (bus `7e82d181`). 8 s from
/// run 47c by section 5's rule (W1's last second |r| 2.06 °/s, over 2 °/s).
const T_S: f64 = 8.0;
/// The spin entry's elevator ramp, from the warning's onset to full aft, s (section 2). It moves
/// in 0.5 s steps, by section 5's rule, within [T_E_MIN, T_E_MAX].
pub(super) const T_E: f64 = 3.0;
/// The rudder's ramp over the elevator's last T_R, s, unless T_E is below 2 s (section 5).
const T_R: f64 = 1.0;
/// G5's added sentence: the least α and turn rate as the first recovery action begins ([`verdicts`]).
const G5_ALPHA: f64 = 20.0 * DEG;
const G5_TURN: f64 = 45.0 * DEG;

// Section 5's shakedown rules, as written.

/// T_s's rule: no legacy W flight above these over the skid settle's last SETTLE_TAIL_S.
const SETTLE_TAIL_S: f64 = 1.0;
const SETTLE_Q_LIMIT: f64 = 0.5 * DEG;
const SETTLE_R_LIMIT: f64 = 2.0 * DEG;
const T_S_STEP: f64 = 2.0;
/// T_e's rule: each legacy spin's break no earlier than the rudder ramp's start and no later
/// than BREAK_AFTER_RAMPS_S after the ramps' end; T_e moves in T_E_STEP within the range.
const BREAK_AFTER_RAMPS_S: f64 = 1.0;
const T_E_STEP: f64 = 0.5;
const T_E_MIN: f64 = 1.5;
const T_E_MAX: f64 = 6.0;

/// T_r for a T_e (section 5): T_R, or T_e / 2 when T_e is below 2 s.
pub(super) fn t_r(t_e: f64) -> f64 {
    if t_e < 2.0 { t_e / 2.0 } else { T_R }
}

/// The spin entry's commands τ s after the warning's onset (section 2, item 2): the elevator
/// from `e0`, its command at the onset, to full aft over `t_e`, and the rudder from 0 to full in
/// `direction` over the last `t_r` of it, so both reach full together.
pub(super) fn ramps(tau: f64, e0: f64, direction: f64, t_e: f64, t_r: f64) -> (f64, f64) {
    let elevator = e0 + (1.0 - e0) * (tau / t_e).clamp(0.0, 1.0);
    let rudder = direction * ((tau - (t_e - t_r)) / t_r).clamp(0.0, 1.0);
    (elevator, rudder)
}

/// A model in flight, as gate7.rs's: the state (and the strips' memory), the tick's scratch and
/// the observer's.
pub(super) struct Engine<'h> {
    pub(super) h: &'h Harness,
    pub(super) model: Model,
    pub(super) flight: Flight,
    pub(super) tick: Scratch,
    pub(super) look: Scratch,
}

impl Engine<'_> {
    pub(super) fn tick(&mut self, env: &EnvironmentSnapshot, c: &Controls) -> Result<(), FlightError> {
        match self.model {
            Model::Strips => self.flight = self.h.tick(env, &self.flight, c, &mut self.tick, PHYSICS_DT)?,
            Model::Legacy => self.flight.state = advance(&self.flight.state, c, env, &self.h.a, PHYSICS_DT)?,
        }
        if self.flight.state.crashed {
            return Err(FlightError::Refused("the flight reached the ground"));
        }
        Ok(())
    }

    /// The state as it is, with `c` the commands in effect.
    pub(super) fn observe(
        &mut self,
        env: &EnvironmentSnapshot,
        c: &Controls,
        t: f64,
    ) -> Result<Sample, FlightError> {
        let s = &self.flight.state;
        let attitude = qnormalize(s.attitude)?;
        let normalized = SimulationState { attitude, ..s.clone() };
        let (f, wings) = match self.model {
            Model::Strips => {
                let memory = Downwash::Lagged(&self.flight.memory);
                let (f, _) = self.h.forces(env, &normalized, c, memory, &mut self.look)?;
                (f, Some(wing_means(self.h, &self.look)))
            }
            Model::Legacy => (evaluate_forces_legacy_view(&normalized, c, env, &self.h.a)?, None),
        };
        let g = from_ecef(s.position);
        let angles = euler(qmul(qconj(ned_quaternion(g.lat, g.lon)?), attitude));
        let rates = sub(s.omega, unrotate(attitude, EARTH_RATE));
        let down = ned_basis(g.lat, g.lon)[2];
        let speed = norm(s.velocity);
        Ok(Sample {
            t,
            eas: f.tas * (f.atmosphere.density / RHO0).sqrt(),
            alpha: f.alpha,
            beta: f.beta,
            phi: angles[0],
            theta: angles[1],
            p: rates[0],
            q: rates[1],
            r: rates[2],
            turn: dot(rotate(attitude, rates), down),
            nz: -f.force[2] / (f.mass * G0),
            altitude: g.altitude,
            gamma: if speed > 0.0 { (-dot(s.velocity, down) / speed).asin() } else { 0.0 },
            warning: f.stall,
            wings,
        })
    }
}

/// gate7.rs's: the plain mean of α_e over each wing's strips, left (y < 0) then right, from the
/// last evaluation in `sc`.
fn wing_means(h: &Harness, sc: &Scratch) -> [f64; 2] {
    let (mut sum, mut n) = ([0.0; 2], [0.0; 2]);
    for (i, strip) in h.p.systems[WING].strips.iter().enumerate() {
        let side = usize::from(strip.reference[1] > 0.0);
        sum[side] += sc.work[WING].records[i].alpha_e;
        n[side] += 1.0;
    }
    [sum[0] / n[0], sum[1] / n[1]]
}

/// The pilot's phases: gate7.rs's, with the skid settle (W) and the spin entry's ramps (P).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Settle,
    RollIn,
    SkidSettle,
    Entry,
    Ramps,
    Recover,
    ProSpin,
    SpinRecover,
    PullOut,
    Level,
}

impl Phase {
    fn letter(self) -> char {
        match self {
            Phase::Settle => 's',
            Phase::RollIn => 'i',
            Phase::SkidSettle => 'k',
            Phase::Entry => 'e',
            Phase::Ramps => 'n',
            Phase::Recover => 'r',
            Phase::ProSpin => 'P',
            Phase::SpinRecover => 'R',
            Phase::PullOut => 'O',
            Phase::Level => 'L',
        }
    }
}

/// gate7.rs's: a condition's start, for "held for a time".
#[derive(Debug, Clone, Copy, Default)]
struct Held(Option<f64>);

impl Held {
    /// Whether `on` has held from its start to `t` for at least `span`.
    fn for_at_least(&mut self, on: bool, t: f64, span: f64) -> bool {
        if !on {
            self.0 = None;
            return false;
        }
        let since = *self.0.get_or_insert(t);
        t - since >= span - 1e-9
    }
}

/// The skid settle's last second (section 1, recorded, not gated): the largest |q| and |r|, and
/// β's range.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tail {
    pub(crate) q: f64,
    pub(crate) r: f64,
    pub(crate) beta: (f64, f64),
}

impl Tail {
    fn new() -> Self {
        Tail { q: 0.0, r: 0.0, beta: (f64::INFINITY, f64::NEG_INFINITY) }
    }

    fn add(&mut self, x: &Sample) {
        self.q = self.q.max(x.q.abs());
        self.r = self.r.max(x.r.abs());
        self.beta = (self.beta.0.min(x.beta), self.beta.1.max(x.beta));
    }
}

/// The stop, from the window that completed (section 3, step 3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Stop {
    /// The window's first tick.
    at: f64,
    /// The absolute turns from the first recovery action to it.
    turns: f64,
    /// Whether the warning came on inside the window, and its largest |turn rate|.
    warning: bool,
    rate: f64,
}

/// The spin recovery's rudder and its stop (section 3), tick by tick from the first recovery
/// action.
#[derive(Debug, Clone, Default)]
pub(super) struct Recovery {
    /// The rudder now: 0, or full against the rotation measured when it last went in.
    pub(super) rudder: f64,
    /// The open window's start: the rate has been below STOPPED_RATE since then.
    quiet: Held,
    /// The absolute turns since the first recovery action, and at the open window's start.
    turns: f64,
    window_turns: f64,
    /// The rudder's sign and the turn rate at the first recovery action.
    first: Option<(f64, f64)>,
    /// How often full rudder went back in after a window had opened.
    reapplied: u32,
    window_warning: bool,
    window_rate: f64,
}

impl Recovery {
    /// One tick at `x`, the first recovery action's tick first. It sets the rudder for the next
    /// tick, and returns the stop at the tick its window completes.
    pub(super) fn observe(&mut self, x: &Sample) -> Option<Stop> {
        let below = x.turn.abs() < STOPPED_RATE;
        let was_open = self.quiet.0.is_some();
        let complete = self.quiet.for_at_least(below, x.t, STOPPED_S);
        if below && !was_open {
            self.rudder = 0.0;
            self.window_turns = self.turns;
            self.window_warning = false;
            self.window_rate = 0.0;
        }
        if !below && (was_open || self.first.is_none()) {
            if was_open {
                self.reapplied += 1;
            }
            self.rudder = -x.turn.signum();
        }
        if self.first.is_none() {
            self.first = Some((self.rudder, x.turn));
        }
        if self.quiet.0.is_some() {
            self.window_warning |= x.warning > 0.0;
            self.window_rate = self.window_rate.max(x.turn.abs());
        }
        self.turns += x.turn.abs() * PHYSICS_DT / (2.0 * std::f64::consts::PI);
        match (complete, self.quiet.0) {
            (true, Some(at)) => Some(Stop {
                at,
                turns: self.window_turns,
                warning: self.window_warning,
                rate: self.window_rate,
            }),
            _ => None,
        }
    }
}

/// Revision 1's records, beside gate7.rs's (section 4's "reported, not gated", and G6's
/// "stays stopped").
#[derive(Debug, Clone, Default)]
pub(crate) struct Revision {
    /// W: the skid settle's last second.
    pub(crate) tail: Option<Tail>,
    /// P: the warning's onset that started the ramps: t, EAS and the elevator's command then.
    pub(crate) ramps_from: Option<(f64, f64, f64)>,
    /// P: the slow entry reached full aft with no warning.
    pub(crate) no_onset: bool,
    /// P: the rudder's fraction in the spin's direction, and n_z, at the break.
    pub(crate) break_rudder: Option<f64>,
    pub(crate) break_nz: Option<f64>,
    /// P: the rudder and the turn rate at the first recovery action, and the reapplications.
    pub(crate) first: Option<(f64, f64)>,
    /// P: α at the first recovery action, for G5.
    pub(crate) first_alpha: Option<f64>,
    pub(crate) reapplied: u32,
    /// P: whether the warning stayed at 0 from the stop to level flight, and the largest |turn
    /// rate| over that span.
    pub(crate) stays_stopped: Option<bool>,
    pub(crate) rate_after_stop: Option<f64>,
    /// P: the largest EAS from the first recovery action to level flight.
    pub(crate) eas_recovery: Option<f64>,
}

/// A flight's record: gate7.rs's, and revision 1's beside it.
#[derive(Debug, Clone)]
pub(crate) struct Record {
    pub(crate) base: gate7::Record,
    pub(crate) rev: Revision,
}

/// gate7.rs's empty record.
fn base(spec: &Spec, model: Model) -> gate7::Record {
    gate7::Record {
        id: spec.id,
        model,
        script: spec.script,
        error: None,
        trim: None,
        entry: None,
        onset: None,
        brk: None,
        v_stall: None,
        second: None,
        recovered: None,
        departure: None,
        alpha_max: f64::NEG_INFINITY,
        p: (f64::INFINITY, f64::NEG_INFINITY),
        q: (f64::INFINITY, f64::NEG_INFINITY),
        r: (f64::INFINITY, f64::NEG_INFINITY),
        nz_max: f64::NEG_INFINITY,
        eas_max: f64::NEG_INFINITY,
        height_lost: None,
        spin: None,
        history: vec![],
    }
}

/// gate7.rs's: trims `spec`'s start on `model`: the engine, the trim's commands and its α.
fn start<'h>(
    h: &'h Harness,
    env: &EnvironmentSnapshot,
    model: Model,
    spec: &Spec,
) -> Result<(Engine<'h>, Controls, f64), FlightError> {
    let p = condition(spec.start_kt, spec.fuel, 0.0);
    let flaps = spec.flaps_deg / 30.0;
    let mut tick = h.scratch();
    let (flight, c, alpha) = match model {
        Model::Strips => {
            let (flight, c, t) = trim_strips(h, env, &p, flaps, &mut tick)?;
            (flight, c, t.x[0])
        }
        Model::Legacy => {
            let t = trim_with(&h.a, env, &p, flaps, |s, c, e| derivatives(s, c, e, &h.a))?;
            let memory = StripAerodynamicsState { tail_downwash_mps: vec![], fin_sidewash_mps: vec![] };
            (Flight { state: t.state, memory }, t.controls, t.x[0])
        }
    };
    let look = h.scratch();
    Ok((Engine { h, model, flight, tick, look }, c, alpha))
}

thread_local! {
    /// The last flight's state at its end, for a diagnosis that starts there.
    pub(super) static LAST: std::cell::RefCell<Option<Flight>> = const { std::cell::RefCell::new(None) };
}

/// Flies `spec` on `model` by revision 1's script, recording as it goes. A harness error ends
/// the flight with its record so far and the error.
pub(crate) fn fly(h: &Harness, env: &EnvironmentSnapshot, model: Model, spec: &Spec) -> Record {
    let mut record = Record { base: base(spec, model), rev: Revision::default() };
    if let Err(e) = fly_into(h, env, model, spec, &mut record) {
        record.base.error = Some(e.to_string());
    }
    record
}

fn fly_into(
    h: &Harness,
    env: &EnvironmentSnapshot,
    model: Model,
    spec: &Spec,
    record: &mut Record,
) -> Result<(), FlightError> {
    let Record { base: rec, rev } = record;
    let (mut engine, trim, alpha) = start(h, env, model, spec)?;
    let e_trim = trim.elevator;
    let (bank, skid, spin) = match spec.script {
        Script::Stall { bank } => (bank, None, None),
        Script::Skid { rudder } => (0.0, Some(rudder), None),
        Script::Spin { direction, turns } => (0.0, None, Some((direction, turns))),
    };
    let mut c = trim;
    let mut phase = Phase::Settle;
    let mut k: u64 = 0;
    // The events' state.
    let (mut nose, mut full_aft) = (Held::default(), Held::default());
    let mut rearmed = false;
    let mut v_min = f64::INFINITY;
    let mut entry_start = 0.0;
    let mut break_alt = 0.0;
    let mut alt_min = f64::INFINITY;
    let mut spin_rec = SpinRecord::default();
    let mut turns = 0.0;
    let mut tail = Tail::new();
    let mut onset_at: Option<(f64, f64)> = None;
    let mut recovery = Recovery::default();
    let mut recovery_start = 0.0;
    let mut pull_start = 0.0;
    let mut last_turn: Vec<(f64, Sample, bool)> = vec![];
    let mut level_at = None;
    let mut eas_recovery = f64::NEG_INFINITY;
    loop {
        let t = k as f64 * PHYSICS_DT;
        let x = engine.observe(env, &c, t)?;
        if k == 0 {
            rec.trim = Some((x.eas, alpha, e_trim));
        }
        // The recorder's extrema.
        rec.alpha_max = rec.alpha_max.max(x.alpha);
        rec.p = (rec.p.0.min(x.p), rec.p.1.max(x.p));
        rec.q = (rec.q.0.min(x.q), rec.q.1.max(x.q));
        rec.r = (rec.r.0.min(x.r), rec.r.1.max(x.r));
        rec.nz_max = rec.nz_max.max(x.nz);
        rec.eas_max = rec.eas_max.max(x.eas);
        if rec.onset.is_none() && x.warning > 0.0 {
            rec.onset = Some((t, x.eas, phase.letter()));
        }
        let phi_c = match phase {
            Phase::Settle => 0.0,
            Phase::RollIn => bank * ((t - SETTLE_S) / ROLL_IN_S).min(1.0),
            Phase::Entry => bank,
            _ => 0.0,
        };
        // The break and the second break, as gate7.rs's: (a) and (c) only with the elevator in
        // effect aft of the trim's, (b) with the warning on, and after a first break only once
        // re-armed.
        let aft = c.elevator > e_trim;
        let a_fires = nose.for_at_least(aft && x.q < BREAK_Q, t, BREAK_Q_S);
        let c_fires = full_aft.for_at_least(c.elevator >= 1.0, t, BREAK_FULL_AFT_S);
        let b_fires = (x.phi - phi_c).abs() > BREAK_BANK && x.warning > 0.0;
        let kind = |b_armed: bool| {
            if a_fires {
                Some('a')
            } else if b_fires && b_armed {
                Some('b')
            } else if c_fires {
                Some('c')
            } else {
                None
            }
        };
        // A spin's break, from the entry's first tick, is recorded and drives nothing (section
        // 2, item 4). V_stall is the least EAS from the entry's start to it.
        if let Some((direction, _)) = spin
            && rec.brk.is_none()
            && matches!(phase, Phase::Entry | Phase::Ramps | Phase::ProSpin)
        {
            v_min = v_min.min(x.eas);
            if let Some(kind) = kind(true) {
                rec.brk = Some(Break { t, eas: x.eas, kind });
                rec.v_stall = Some(v_min);
                break_alt = x.altitude;
                alt_min = x.altitude;
                nose = Held::default();
                full_aft = Held::default();
                rev.break_rudder = Some(direction * c.rudder);
                rev.break_nz = Some(x.nz);
            }
        }
        if spin.is_some() && rec.brk.is_some() && phase != Phase::Level {
            alt_min = alt_min.min(x.altitude);
        }
        let mut done = false;
        match phase {
            Phase::Settle | Phase::RollIn => {}
            Phase::SkidSettle => {
                if t >= SETTLE_S + T_S - SETTLE_TAIL_S - 1e-9 {
                    tail.add(&x);
                }
            }
            Phase::Entry => {
                if spin.is_some() {
                    // The onset starts the ramps from the elevator's command in effect.
                    if x.warning > 0.0 {
                        onset_at = Some((t, c.elevator));
                        rev.ramps_from = Some((t, x.eas, c.elevator));
                        phase = Phase::Ramps;
                    } else if c.elevator >= 1.0 {
                        rev.no_onset = true;
                        done = true;
                    }
                } else {
                    v_min = v_min.min(x.eas);
                    if let Some(kind) = kind(true) {
                        rec.brk = Some(Break { t, eas: x.eas, kind });
                        rec.v_stall = Some(v_min);
                        break_alt = x.altitude;
                        alt_min = x.altitude;
                        nose = Held::default();
                        full_aft = Held::default();
                        phase = Phase::Recover;
                    }
                }
            }
            Phase::Ramps => {
                let (from, _) = onset_at.unwrap_or((t, c.elevator));
                if t - from >= T_E - 1e-9 {
                    phase = Phase::ProSpin;
                    spin_rec.start = t;
                    spin_rec.warning_held = true;
                }
            }
            Phase::Recover => {
                let tb = rec.brk.map_or(t, |b| b.t);
                if x.warning == 0.0 {
                    rearmed = true;
                }
                if rec.second.is_none()
                    && t > tb
                    && let Some(kind) = kind(rearmed)
                {
                    rec.second = Some(Break { t, eas: x.eas, kind });
                }
                if rec.recovered.is_none() {
                    alt_min = alt_min.min(x.altitude);
                    let v_stall = rec.v_stall.unwrap_or(0.0);
                    if x.warning == 0.0
                        && x.phi.abs() < RECOVERED_BANK
                        && x.eas > RECOVERED_SPEED * v_stall
                        && x.gamma >= 0.0
                    {
                        rec.recovered = Some(t);
                    }
                }
                if skid.is_some() && t <= tb + G4_WINDOW_S + 1e-9 {
                    let d = x.phi - phi_c;
                    if rec.departure.is_none_or(|v| d.abs() > v.abs()) {
                        rec.departure = Some(d);
                    }
                }
                done = t >= tb + RECOVERY_S - 1e-9;
            }
            Phase::ProSpin => {
                let (direction, target) = spin.unwrap_or((1.0, 1.0));
                spin_rec.eas_max = spin_rec.eas_max.max(x.eas);
                if t >= spin_rec.start + G5_DELAY_S - 1e-9 && x.warning <= 0.0 {
                    spin_rec.warning_held = false;
                }
                last_turn.push((turns, x, k.is_multiple_of(HISTORY_EVERY)));
                let elapsed = t - spin_rec.start;
                let min_s = if target <= 1.0 { SPIN_MIN_S } else { 0.0 };
                let capped = elapsed >= SPIN_CAP_S - 1e-9;
                if (turns >= target && elapsed >= min_s - 1e-9) || capped {
                    spin_rec.end = t;
                    spin_rec.turns = turns;
                    spin_rec.capped = capped && turns < target;
                    gate7_last_turn_stats(&mut spin_rec, &last_turn, turns);
                    phase = Phase::SpinRecover;
                    recovery_start = t;
                    eas_recovery = x.eas;
                    // The first recovery action, at this tick (section 3, step 1).
                    recovery.observe(&x);
                    rev.first = recovery.first;
                    rev.first_alpha = Some(x.alpha);
                }
                turns += direction * x.turn * PHYSICS_DT / (2.0 * std::f64::consts::PI);
            }
            Phase::SpinRecover => {
                spin_rec.eas_max = spin_rec.eas_max.max(x.eas);
                eas_recovery = eas_recovery.max(x.eas);
                if let Some(stop) = recovery.observe(&x) {
                    spin_rec.stopped = Some(stop.at);
                    spin_rec.turns_to_stop = Some(stop.turns);
                    rev.stays_stopped = Some(!stop.warning);
                    rev.rate_after_stop = Some(stop.rate);
                    phase = Phase::PullOut;
                    pull_start = t;
                } else if t - recovery_start >= SPIN_PHASE_CAP_S - 1e-9 {
                    done = true;
                }
                rev.reapplied = recovery.reapplied;
            }
            Phase::PullOut => {
                spin_rec.eas_max = spin_rec.eas_max.max(x.eas);
                eas_recovery = eas_recovery.max(x.eas);
                if x.warning > 0.0 {
                    rev.stays_stopped = Some(false);
                }
                rev.rate_after_stop = rev.rate_after_stop.map(|r| r.max(x.turn.abs()));
                if x.gamma >= 0.0 {
                    spin_rec.level = Some(t);
                    level_at = Some(t);
                    phase = Phase::Level;
                } else if t - pull_start >= SPIN_PHASE_CAP_S - 1e-9 {
                    done = true;
                }
            }
            Phase::Level => {
                done = level_at.is_some_and(|l| t >= l + LEVEL_S - 1e-9);
            }
        }
        // The phases that start on time.
        if phase == Phase::Settle && t >= SETTLE_S - 1e-9 {
            phase = if bank != 0.0 {
                Phase::RollIn
            } else if skid.is_some() {
                Phase::SkidSettle
            } else {
                Phase::Entry
            };
        }
        if phase == Phase::RollIn && t >= SETTLE_S + ROLL_IN_S - 1e-9 {
            phase = Phase::Entry;
        }
        if phase == Phase::SkidSettle && t >= SETTLE_S + T_S - 1e-9 {
            phase = Phase::Entry;
        }
        if phase == Phase::Entry && rec.entry.is_none() {
            entry_start = t;
            rec.entry = Some((t, x.eas));
        }
        // The pilot's commands for the next tick.
        let bank_hold = clamp(K_PHI * (phi_c_after(phase, bank, t) - x.phi) - K_P * x.p, -1.0, 1.0);
        let beta_hold = clamp(RUDDER_SIGN * K_BETA * x.beta, -1.0, 1.0);
        let (direction, _) = spin.unwrap_or((1.0, 1.0));
        let tb = rec.brk.map_or(t, |b| b.t);
        c = match phase {
            Phase::Settle | Phase::RollIn => {
                Controls { elevator: e_trim, aileron: bank_hold, rudder: beta_hold, ..trim }
            }
            Phase::SkidSettle => {
                Controls { elevator: e_trim, aileron: bank_hold, rudder: skid.unwrap_or(0.0), ..trim }
            }
            Phase::Entry => Controls {
                elevator: (e_trim + RAMP_PER_S * (t - entry_start)).min(1.0),
                aileron: bank_hold,
                rudder: skid.unwrap_or(beta_hold),
                throttle: 0.0,
                ..trim
            },
            Phase::Ramps => {
                let (from, e0) = onset_at.unwrap_or((t, c.elevator));
                let (elevator, rudder) = ramps(t - from, e0, direction, T_E, t_r(T_E));
                Controls { elevator, aileron: 0.0, rudder, throttle: 0.0, ..trim }
            }
            Phase::Recover => Controls {
                elevator: if t - tb < STALL_RECOVERY_HOLD_S - 1e-9 {
                    e_trim + STALL_RECOVERY_OFFSET
                } else {
                    e_trim
                },
                aileron: bank_hold,
                rudder: beta_hold,
                throttle: 1.0,
                ..trim
            },
            Phase::ProSpin => {
                Controls { elevator: 1.0, aileron: 0.0, rudder: direction, throttle: 0.0, ..trim }
            }
            Phase::SpinRecover => Controls {
                elevator: SPIN_RECOVERY_ELEVATOR,
                aileron: 0.0,
                rudder: recovery.rudder,
                throttle: 0.0,
                ..trim
            },
            Phase::PullOut => Controls {
                elevator: clamp(e_trim + PULL_GAIN * (PULL_TARGET - x.nz), -1.0, 1.0),
                aileron: 0.0,
                rudder: 0.0,
                throttle: 0.0,
                ..trim
            },
            Phase::Level => Controls { elevator: e_trim, aileron: 0.0, rudder: 0.0, throttle: 0.0, ..trim },
        };
        if k.is_multiple_of(HISTORY_EVERY) || done {
            rec.history.push(line(&x, &c, phase));
        }
        if done {
            LAST.set(Some(engine.flight.clone()));
            break;
        }
        engine.tick(env, &c)?;
        k += 1;
    }
    rec.height_lost = rec.brk.map(|_| break_alt - alt_min);
    if skid.is_some() {
        rev.tail = Some(tail);
    }
    if spin.is_some() && onset_at.is_some() {
        rec.spin = Some(spin_rec);
        if eas_recovery.is_finite() {
            rev.eas_recovery = Some(eas_recovery);
        }
    }
    Ok(())
}

/// gate7.rs's: φ_c for the commands set after this tick's phase change.
fn phi_c_after(phase: Phase, bank: f64, t: f64) -> f64 {
    match phase {
        Phase::RollIn => bank * ((t - SETTLE_S) / ROLL_IN_S).clamp(0.0, 1.0),
        Phase::Entry => bank,
        _ => 0.0,
    }
}

/// gate7.rs's `last_turn_stats`: the last turn's means, over the pro-spin's ticks from the one at
/// which the turns reached their final count less one (the whole pro-spin if it made less than a
/// turn); the strips' wings' means over the recorded (2 Hz) samples among them.
fn gate7_last_turn_stats(rec: &mut SpinRecord, ticks: &[(f64, Sample, bool)], turns: f64) {
    let from = ticks.iter().position(|(n, _, _)| *n >= turns - 1.0).unwrap_or(0);
    let last = &ticks[from..];
    if last.is_empty() {
        return;
    }
    let n = last.len() as f64;
    rec.last_rate = last.iter().map(|(_, x, _)| x.turn).sum::<f64>() / n;
    rec.last_alpha = last.iter().map(|(_, x, _)| x.alpha).sum::<f64>() / n;
    let (first, end) = (&last[0].1, &last[last.len() - 1].1);
    rec.last_descent =
        if end.t > first.t { (first.altitude - end.altitude) / (end.t - first.t) } else { 0.0 };
    let recorded: Vec<[f64; 2]> =
        last.iter().filter(|(_, _, recorded)| *recorded).filter_map(|(_, x, _)| x.wings).collect();
    if !recorded.is_empty() {
        let m = recorded.len() as f64;
        rec.last_wings = Some([
            recorded.iter().map(|w| w[0]).sum::<f64>() / m,
            recorded.iter().map(|w| w[1]).sum::<f64>() / m,
        ]);
    }
}

/// gate7.rs's history line (R5): t s, EAS kt, α β φ θ °, p q r and the turn rate °/s, n_z,
/// altitude m, the elevator, aileron, rudder, throttle and flaps commands, the warning and the
/// phase ('k' the skid settle, 'n' the spin entry's ramps).
fn line(x: &Sample, c: &Controls, phase: Phase) -> String {
    format!(
        "{:6.2} {:6.2} {:6.2} {:6.2} {:7.2} {:6.2} {:7.1} {:7.1} {:7.1} {:7.1} {:5.2} {:7.1} {:6.3} {:6.3} \
         {:6.3} {:5.3} {:5.3} {:5.3} {}",
        x.t,
        x.eas / KT,
        x.alpha / DEG,
        x.beta / DEG,
        x.phi / DEG,
        x.theta / DEG,
        x.p / DEG,
        x.q / DEG,
        x.r / DEG,
        x.turn / DEG,
        x.nz,
        x.altitude,
        c.elevator,
        c.aileron,
        c.rudder,
        c.throttle,
        c.flaps,
        x.warning,
        phase.letter(),
    )
}

/// gate7.rs's history header.
const HISTORY_HEADER: &str = "     t    EAS      α      β       φ      θ       p       q       r    turn   n_z     alt  \
                              elev   ail    rud  thr   flap  warn ph";

fn kt(v: f64) -> f64 {
    v / KT
}

/// A flight's summary: gate7.rs's (R2), then revision 1's lines (section 4's "reported").
pub(crate) fn summary(r: &Record) -> String {
    let mut s = gate7::summary(&r.base);
    let v = &r.rev;
    if let Some(tail) = v.tail {
        s += &format!(
            "  r1 skid settle, last {SETTLE_TAIL_S} s: |q| max {:.2} °/s, |r| max {:.2} °/s, β {:+.2}° to {:+.2}°\n",
            tail.q / DEG,
            tail.r / DEG,
            tail.beta.0 / DEG,
            tail.beta.1 / DEG
        );
    }
    if matches!(r.base.script, Script::Spin { .. }) {
        if v.no_onset {
            s += "  r1 entry: no onset, the slow entry reached full aft with no warning\n";
        }
        if let Some((t0, eas, e0)) = v.ramps_from {
            let end = t0 + T_E;
            s += &format!(
                "  r1 ramps: from the onset at t {t0:.2} s (EAS {:.2} kt, elevator {e0:+.4}), rudder from t {:.2} s, \
                 full at t {end:.2} s\n",
                kt(eas),
                end - t_r(T_E)
            );
            match (r.base.brk, v.break_rudder, v.break_nz) {
                (Some(b), Some(fraction), Some(nz)) => {
                    let decel = if b.t > t0 { kt(eas - b.eas) / (b.t - t0) } else { 0.0 };
                    s += &format!(
                        "  r1 break: {:+.2} s against the ramps' end, rudder {fraction:.3} of full, n_z {nz:.2}, \
                         EAS {:.2} kt; onset to break {decel:.2} kt/s\n",
                        b.t - end,
                        kt(b.eas)
                    );
                }
                _ => s += "  r1 break: none\n",
            }
        }
        if let Some((rudder, turn)) = v.first {
            s += &format!(
                "  r1 recovery: turn rate at the first action {:+.1} °/s, rudder {rudder:+}; reapplications {}\n",
                turn / DEG,
                v.reapplied
            );
        }
        match (v.stays_stopped, v.rate_after_stop) {
            (Some(stays), Some(rate)) => {
                s += &format!(
                    "  r1 after the stop: stays stopped {stays}; largest turn rate to level {:.1} °/s\n",
                    rate / DEG
                );
            }
            _ => s += "  r1 after the stop: no stop\n",
        }
        if let Some(eas) = v.eas_recovery {
            s += &format!("  r1 EAS max from the first recovery action to level flight {:.2} kt\n", kt(eas));
        }
    }
    s
}

/// The pilot's constants as flown: gate7.rs's line from these, then revision 1's.
fn pilot_constants() -> String {
    format!(
        "pilot: K_PHI {K_PHI}, K_P {K_P}, K_BETA {K_BETA}, RUDDER_SIGN {RUDDER_SIGN}, RAMP_PER_S {RAMP_PER_S}, \
         STALL_RECOVERY_OFFSET {STALL_RECOVERY_OFFSET}, STALL_RECOVERY_HOLD_S {STALL_RECOVERY_HOLD_S}, \
         SPIN_RECOVERY_ELEVATOR {SPIN_RECOVERY_ELEVATOR}, PULL_GAIN {PULL_GAIN}, PULL_TARGET {PULL_TARGET}, \
         SETTLE_S {SETTLE_S}, ROLL_IN_S {ROLL_IN_S}, SKID_RUDDER {SKID_RUDDER}"
    )
}

fn constants() -> String {
    format!("{}\nrevision 1: T_S {T_S}, T_E {T_E}, T_R {}", pilot_constants(), t_r(T_E))
}

/// Gate 7's items under revision 1 (section 4): gate7.rs's `verdicts` on the records, so G1-G5
/// read as frozen (G5's pro-spin starting at the ramps' end, G6's turns counted absolute), with
/// G6 also requiring "stays stopped".
///
/// G5 also requires the sentence Antigravity approved on 25 December (bus `7c4366cb`;
/// m7-spins-in-the-utility-category.md): as the first recovery action begins, α is at least 20° and the
/// turn rate at least 45°/s. It's judged on flights from here on. A run recorded before it keeps the
/// verdicts it printed.
pub(crate) fn verdicts(records: &[Record]) -> Vec<(String, bool, String)> {
    let bases: Vec<gate7::Record> = records.iter().map(|r| r.base.clone()).collect();
    let mut out = gate7::verdicts(&bases);
    for (item, ok, why) in &mut out {
        let rev = |id: &str| records.iter().find(|r| r.base.id == id).map(|r| &r.rev);
        if let Some(id) = item.strip_prefix("G5 ") {
            let at = rev(id).and_then(|v| Some((v.first_alpha?, v.first?.1.abs())));
            *ok = *ok && at.is_some_and(|(alpha, turn)| alpha >= G5_ALPHA && turn >= G5_TURN);
            *why += &match at {
                Some((alpha, turn)) => {
                    format!(", α {:.1}° and {:.1}°/s as the recovery begins", alpha / DEG, turn / DEG)
                }
                None => ", no recovery begun".to_owned(),
            };
        }
        if let Some(id) = item.strip_prefix("G6 ") {
            let stays = rev(id).and_then(|v| v.stays_stopped);
            *ok = *ok && stays == Some(true);
            *why += &format!(", stays stopped {stays:?}");
        }
    }
    out
}

/// Section 5's T_s rule on the legacy's W flights: met unless one's skid settle shows |q| above
/// SETTLE_Q_LIMIT or |r| above SETTLE_R_LIMIT in its last second. The lines say why.
fn t_s_rule(records: &[Record]) -> (bool, Vec<String>) {
    let mut met = true;
    let mut lines = vec![];
    for r in records.iter().filter(|r| matches!(r.base.script, Script::Skid { .. })) {
        match r.rev.tail {
            Some(tail) => {
                let quiet = tail.q <= SETTLE_Q_LIMIT && tail.r <= SETTLE_R_LIMIT;
                met &= quiet;
                lines.push(format!(
                    "{}: |q| {:.3} °/s, |r| {:.3} °/s: {}",
                    r.base.id,
                    tail.q / DEG,
                    tail.r / DEG,
                    if quiet { "quiet" } else { "not quiet" }
                ));
            }
            None => {
                met = false;
                lines.push(format!("{}: no skid settle recorded", r.base.id));
            }
        }
    }
    (met, lines)
}

/// What section 5's T_e rule says to do.
#[derive(Debug, Clone, PartialEq)]
enum TeMove {
    /// Every legacy spin's break is within the rule.
    Met,
    /// A break before the rudder's ramp: the pull is too slow, so T_e shortens, to this.
    Shorten(f64),
    /// A break over 1 s after the ramps' end: the pull is quicker than the stall, so T_e
    /// lengthens, to this.
    Lengthen(f64),
    /// No move within the rule: the shakedown stops and the finding goes to review.
    Review(String),
}

/// Section 5's T_e rule on the legacy's P flights at `t_e`: each break no earlier than the
/// rudder ramp's start and no later than BREAK_AFTER_RAMPS_S after the ramps' end. The lines say
/// where each break came.
fn t_e_rule(records: &[Record], t_e: f64) -> (TeMove, Vec<String>) {
    let (mut early, mut late, mut missing) = (vec![], vec![], vec![]);
    let mut lines = vec![];
    for r in records.iter().filter(|r| matches!(r.base.script, Script::Spin { .. })) {
        match (r.rev.ramps_from, r.base.brk) {
            (Some((t0, _, _)), Some(b)) => {
                let against_end = b.t - (t0 + t_e);
                let rudder_start = -t_r(t_e);
                let verdict = if against_end < rudder_start - 1e-9 {
                    early.push(r.base.id);
                    "before the rudder's ramp"
                } else if against_end > BREAK_AFTER_RAMPS_S + 1e-9 {
                    late.push(r.base.id);
                    "over 1 s after the ramps' end"
                } else {
                    "within the rule"
                };
                lines.push(format!(
                    "{}: break {against_end:+.2} s against the ramps' end (the rudder's ramp from {rudder_start:+.2} s): \
                     {verdict}",
                    r.base.id
                ));
            }
            (None, _) => {
                missing.push(r.base.id);
                lines.push(format!("{}: no onset, so no ramps", r.base.id));
            }
            (Some(_), None) => {
                missing.push(r.base.id);
                lines.push(format!("{}: no break", r.base.id));
            }
        }
    }
    let verdict = if !missing.is_empty() {
        TeMove::Review(format!("no ramps or no break on {missing:?}"))
    } else if !early.is_empty() && !late.is_empty() {
        TeMove::Review(format!("breaks before the rudder's ramp on {early:?} and late on {late:?}"))
    } else if !early.is_empty() {
        let to = t_e - T_E_STEP;
        if to < T_E_MIN - 1e-9 {
            TeMove::Review(format!("T_e would shorten below {T_E_MIN} s for {early:?}"))
        } else {
            TeMove::Shorten(to)
        }
    } else if !late.is_empty() {
        let to = t_e + T_E_STEP;
        if to > T_E_MAX + 1e-9 {
            TeMove::Review(format!("T_e would lengthen past {T_E_MAX} s for {late:?}"))
        } else {
            TeMove::Lengthen(to)
        }
    } else {
        TeMove::Met
    };
    (verdict, lines)
}

/// Flies every flight on `model`, printing each summary as it lands.
fn fly_all(h: &Harness, env: &EnvironmentSnapshot, model: Model) -> Vec<Record> {
    flights()
        .iter()
        .map(|spec| {
            let r = fly(h, env, model, spec);
            print!("{}", summary(&r));
            r
        })
        .collect()
}

fn print_histories(records: &[Record]) {
    for r in records {
        println!("\n== {} ==", r.base.id);
        println!("{HISTORY_HEADER}");
        for l in &r.base.history {
            println!("{l}");
        }
    }
}

/// The constants, and the pilot's signs asserted at S1's legacy trim, as gate7.rs's tests do.
fn preamble(h: &Harness, env: &EnvironmentSnapshot) {
    println!("{}", constants());
    let s1 = &flights()[0];
    let p = condition(s1.start_kt, s1.fuel, 0.0);
    let t = trim_with(&h.a, env, &p, 0.0, |s, c, e| derivatives(s, c, e, &h.a)).expect("the legacy trims");
    gate7::assert_the_pilot_s_signs(h, env, &t.state, &t.controls);
    println!("signs: asserted at S1's legacy trim\n");
}

/// Runs 47 and 47b to 47d, section 5's shakedown: revision 1's pilot on the legacy alone. Its items are reported,
/// not gated; then section 5's two rules, and what each says to do; then the other checks section
/// 5 lists, for a reader; then the histories. It moves no constant: a move is its own commit,
/// with its reason, and the shakedown runs again.
#[test]
#[ignore = "gate 7 revision 1's legacy shakedown (runs 47 and 47b to 47d): run by hand, in release, its output committed before it's read"]
fn gate_7_revision_1_shakedown_the_pilot_on_the_legacy() {
    let h = the_harness();
    let env = env();
    preamble(&h, &env);
    let records = fly_all(&h, &env, Model::Legacy);
    println!("\ngate 7 revision 1's items on the legacy (reported, not gated):");
    for (item, ok, why) in verdicts(&records) {
        println!("  {item}: {} ({why})", if ok { "pass" } else { "FAIL" });
    }
    println!("\nsection 5's rules on the legacy:");
    let (met, lines) = t_s_rule(&records);
    for l in &lines {
        println!("  T_s {l}");
    }
    if met {
        println!("  T_s: met; T_s stays {T_S} s");
    } else {
        println!("  T_s: not met; section 5 lengthens T_s to {} s", T_S + T_S_STEP);
    }
    let (verdict, lines) = t_e_rule(&records, T_E);
    for l in &lines {
        println!("  T_e {l}");
    }
    match verdict {
        TeMove::Met => println!("  T_e: met; T_e stays {T_E} s, T_r {} s", t_r(T_E)),
        TeMove::Shorten(to) => {
            println!("  T_e: not met; section 5 shortens T_e to {to} s (T_r {} s)", t_r(to))
        }
        TeMove::Lengthen(to) => {
            println!("  T_e: not met; section 5 lengthens T_e to {to} s (T_r {} s)", t_r(to))
        }
        TeMove::Review(why) => {
            println!("  T_e: no move within the rule ({why}); the shakedown stops for review")
        }
    }
    println!("\nsection 5's other checks on the legacy, for a reader:");
    for r in &records {
        match r.base.script {
            Script::Spin { direction, turns } if turns <= 1.0 => {
                let spin = r.base.spin.as_ref();
                println!(
                    "  {}: rudder's way {direction:+}; first recovery action {:?} (rudder, turn rate °/s); \
                     turns to stop {:?}",
                    r.base.id,
                    r.rev.first.map(|(rudder, turn)| (rudder, (turn / DEG * 10.0).round() / 10.0)),
                    spin.and_then(|p| p.turns_to_stop).map(|n| (n * 1000.0).round() / 1000.0)
                );
            }
            Script::Skid { .. } => {
                let warned_first = match (r.base.onset, r.base.brk) {
                    (Some((to, _, _)), Some(b)) => Some(to < b.t),
                    _ => None,
                };
                println!(
                    "  {}: break {:?}, the warning before it {warned_first:?}",
                    r.base.id,
                    r.base.brk.map(|b| (b.kind, (b.t * 100.0).round() / 100.0))
                );
            }
            _ => {}
        }
    }
    println!(
        "  (run 39 under gate7.rs's pilot: P2 stopped 0.19 and P4 0.39 turns after the first recovery action)"
    );
    print_histories(&records);
}

/// Run 48, gate 7 revision 1 on the strips (section 4), once: every flight flown, each summary,
/// the items with their verdicts, the histories, then the gate. P5 to P8 are reported only, as
/// before.
#[test]
#[ignore = "gate 7 revision 1 on the strips (run 48): run once by hand, in release, its output committed before it's read"]
fn gate_7_revision_1_the_strips() {
    the_strips_on(&the_harness());
}

/// The preamble's legacy is always the trainer's, whatever `h` is.
pub(super) fn the_strips_on(h: &Harness) {
    let env = env();
    preamble(&the_harness(), &env);
    let records = fly_all(h, &env, Model::Strips);
    let verdicts = verdicts(&records);
    println!("\ngate 7 revision 1's items on the strips (gated):");
    for (item, ok, why) in &verdicts {
        println!("  {item}: {} ({why})", if *ok { "pass" } else { "FAIL" });
    }
    print_histories(&records);
    let failed: Vec<&str> = verdicts.iter().filter(|v| !v.1).map(|v| v.0.as_str()).collect();
    assert!(failed.is_empty(), "gate 7 revision 1 fails on the strips: {failed:?}");
}

#[test]
fn the_constants_repeated_from_gate7_are_gate7_s() {
    let frozen = include_str!("gate7.rs");
    let here = include_str!("gate7r1.rs");
    for line in FROZEN_LINES {
        assert!(frozen.lines().any(|l| l == line), "gate7.rs has `{line}`");
        assert!(here.lines().any(|l| l == line), "this module has `{line}`");
    }
    // And no other constant of gate7.rs's is used here under its name with another value.
    let named = |src: &str| -> Vec<String> {
        src.lines().filter(|l| l.starts_with("const ")).map(|l| l.to_owned()).collect()
    };
    let ours = named(here);
    for theirs in named(frozen) {
        let name = theirs.split(':').next().unwrap_or_default();
        for mine in ours.iter().filter(|l| l.split(':').next() == Some(name)) {
            assert_eq!(mine, &theirs, "{name} differs from gate7.rs's");
        }
    }
}

#[test]
fn the_pilot_s_constants_print_as_gate7_s() {
    assert_eq!(pilot_constants(), gate7::constants());
}

#[test]
fn the_ramps_reach_full_together() {
    let (t_e, tr) = (T_E, t_r(T_E));
    let e0 = 0.25;
    for direction in [-1.0, 1.0] {
        assert_eq!(ramps(0.0, e0, direction, t_e, tr), (e0, 0.0), "at the onset");
        let (e, r) = ramps(t_e - tr, e0, direction, t_e, tr);
        assert!((e - (e0 + (1.0 - e0) * (t_e - tr) / t_e)).abs() < 1e-12 && r == 0.0, "the rudder's start");
        let (e, r) = ramps(t_e - 0.5 * tr, e0, direction, t_e, tr);
        assert!(e < 1.0 && (r - 0.5 * direction).abs() < 1e-12, "halfway through the rudder's ramp");
        assert_eq!(ramps(t_e, e0, direction, t_e, tr), (1.0, direction), "both full at the ramps' end");
        assert_eq!(ramps(t_e + 1.0, e0, direction, t_e, tr), (1.0, direction), "held past it");
        // Both move one way only.
        let mut last = (e0, 0.0);
        for i in 0..=400 {
            let (e, r) = ramps(f64::from(i) * t_e / 400.0, e0, direction, t_e, tr);
            assert!(e >= last.0 && r * direction >= last.1 * direction, "monotone at step {i}");
            last = (e, r);
        }
    }
    assert_eq!(t_r(3.0), 1.0);
    assert_eq!(t_r(2.0), 1.0);
    assert_eq!(t_r(1.5), 0.75);
}

/// Made-up samples at 120 Hz from t0, the turn rate from `rate(t)` in °/s, the warning from
/// `warning(t)`.
fn made_up(t0: f64, seconds: f64, rate: impl Fn(f64) -> f64, warning: impl Fn(f64) -> f64) -> Vec<Sample> {
    let n = (seconds / PHYSICS_DT).round() as u64;
    (0..n)
        .map(|i| {
            let t = t0 + i as f64 * PHYSICS_DT;
            Sample { t, turn: rate(t) * DEG, warning: warning(t), ..Sample::default() }
        })
        .collect()
}

/// Steps a recovery over `samples` from the first recovery action, returning the rudder set at
/// each tick and the stop.
fn recover(samples: &[Sample]) -> (Recovery, Vec<f64>, Option<Stop>) {
    let mut r = Recovery::default();
    let mut rudders = vec![];
    for x in samples {
        let stop = r.observe(x);
        rudders.push(r.rudder);
        if stop.is_some() {
            return (r, rudders, stop);
        }
    }
    (r, rudders, None)
}

#[test]
fn the_recovery_rudder_opposes_the_measured_rotation_and_goes_neutral_as_it_stops() {
    // Rotating left (−40 °/s) for 1.5 s, then stopped: the rudder goes right, then neutral.
    let samples = made_up(10.0, 4.0, |t| if t < 11.5 - 1e-9 { -40.0 } else { 0.0 }, |_| 0.0);
    let (r, rudders, stop) = recover(&samples);
    assert_eq!(r.first, Some((1.0, -40.0 * DEG)), "full right rudder against a left rotation");
    let below = samples.iter().position(|x| x.turn.abs() < STOPPED_RATE).expect("it stops");
    assert!(rudders[..below].iter().all(|&u| u == 1.0), "held until the rate drops");
    assert!(rudders[below..].iter().all(|&u| u == 0.0), "neutral from the first tick below");
    let stop = stop.expect("the window completes");
    assert_eq!(stop.at, samples[below].t, "the stop is the window's first tick");
    let expected = below as f64 * 40.0 * DEG * PHYSICS_DT / (2.0 * std::f64::consts::PI);
    assert!((stop.turns - expected).abs() < 1e-12, "turns {} against {expected}", stop.turns);
    assert_eq!((r.reapplied, stop.warning), (0, false));
    // And the other way: rotating right, left rudder.
    let samples = made_up(0.0, 3.0, |t| if t < 0.5 { 60.0 } else { 0.0 }, |_| 0.0);
    assert_eq!(recover(&samples).0.first, Some((-1.0, 60.0 * DEG)));
}

#[test]
fn a_rotation_already_stopped_leaves_the_rudder_neutral_from_the_start() {
    let samples = made_up(5.0, 2.0, |_| 10.0, |_| 0.0);
    let (r, rudders, stop) = recover(&samples);
    assert_eq!(r.first, Some((0.0, 10.0 * DEG)));
    assert!(rudders.iter().all(|&u| u == 0.0));
    let stop = stop.expect("the window completes");
    assert_eq!((stop.at, stop.turns), (5.0, 0.0), "the window starts at the first recovery action");
}

#[test]
fn a_rotation_that_resumes_gets_the_rudder_back_against_it_and_a_new_window() {
    // Right at 50 °/s to 1.0 s, quiet to 1.5 s, then left at 30 °/s to 2.5 s, then quiet.
    let rate = |t: f64| {
        if t < 1.0 - 1e-9 {
            50.0
        } else if t < 1.5 - 1e-9 {
            5.0
        } else if t < 2.5 - 1e-9 {
            -30.0
        } else {
            0.0
        }
    };
    let samples = made_up(0.0, 5.0, rate, |_| 0.0);
    let (r, rudders, stop) = recover(&samples);
    let at = |t: f64| ((t / PHYSICS_DT).round()) as usize;
    assert_eq!(rudders[at(0.5)], -1.0, "against the right rotation");
    assert_eq!(rudders[at(1.2)], 0.0, "neutral in the first window");
    assert_eq!(rudders[at(2.0)], 1.0, "back in, against the left rotation");
    assert_eq!(rudders[at(3.0)], 0.0, "neutral again");
    assert_eq!(r.reapplied, 1);
    let stop = stop.expect("the second window completes");
    assert!((stop.at - samples[at(2.5)].t).abs() < 1e-9, "the stop is the second window's first tick");
    // Turns are absolute: 50 °/s for 1 s, 5 °/s for 0.5 s, 30 °/s for 1 s.
    let expected = (50.0 + 5.0 * 0.5 + 30.0) / 360.0;
    assert!((stop.turns - expected).abs() < 2e-3, "turns {} against {expected}", stop.turns);
}

#[test]
fn a_reversal_doesnt_cancel_turns() {
    // −20 °/s for 1 s, then +20 °/s for 1 s, never below the stop rate: 40° of turning, not 0.
    let samples = made_up(
        0.0,
        3.5,
        |t| {
            if t < 1.0 - 1e-9 {
                -20.0
            } else if t < 2.0 - 1e-9 {
                20.0
            } else {
                0.0
            }
        },
        |_| 0.0,
    );
    let (r, _, stop) = recover(&samples);
    let stop = stop.expect("it stops");
    assert!((stop.turns - 40.0 / 360.0).abs() < 1e-9, "turns {}", stop.turns);
    assert_eq!(r.reapplied, 0, "the rudder stays in until a window opens");
}

#[test]
fn the_warning_inside_the_window_is_kept_for_stays_stopped() {
    let samples = made_up(
        0.0,
        3.0,
        |t| if t < 0.5 { 30.0 } else { 0.0 },
        |t| if (0.8..0.9).contains(&t) { 0.5 } else { 0.0 },
    );
    let stop = recover(&samples).2.expect("it stops");
    assert!(stop.warning);
    let samples =
        made_up(0.0, 3.0, |t| if t < 0.5 { 30.0 } else { 0.0 }, |t| if t < 0.4 { 0.5 } else { 0.0 });
    assert!(!recover(&samples).2.expect("it stops").warning, "a warning before the window doesn't count");
}

/// A made-up record of `id`'s script, for the rules' tests.
fn made_up_record(id: &'static str) -> Record {
    let spec = *flights().iter().find(|s| s.id == id).expect("a flight");
    Record { base: base(&spec, Model::Legacy), rev: Revision::default() }
}

#[test]
fn section_5_s_t_s_rule() {
    let tail = |q: f64, r: f64| Tail { q: q * DEG, r: r * DEG, beta: (0.0, 0.0) };
    let records = |q: f64, r: f64| -> Vec<Record> {
        ["W1", "W2", "W3", "W4", "S1"]
            .into_iter()
            .map(|id| {
                let mut x = made_up_record(id);
                if id.starts_with('W') {
                    x.rev.tail =
                        Some(tail(if id == "W3" { q } else { 0.1 }, if id == "W3" { r } else { 0.5 }));
                }
                x
            })
            .collect()
    };
    assert!(t_s_rule(&records(0.5, 2.0)).0, "at the limits, met");
    assert!(!t_s_rule(&records(0.51, 0.0)).0, "|q| above 0.5 °/s");
    assert!(!t_s_rule(&records(0.0, 2.01)).0, "|r| above 2 °/s");
    let mut missing = records(0.0, 0.0);
    missing[0].rev.tail = None;
    assert!(!t_s_rule(&missing).0, "a W flight without a skid settle");
    assert_eq!(t_s_rule(&records(0.0, 0.0)).1.len(), 4, "one line a W flight");
}

#[test]
fn section_5_s_t_e_rule() {
    let spins = ["P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8"];
    // Every onset at 20 s, so the ramps end at 23 s and the rudder's ramp starts at 22 s.
    let records = |breaks: &[(usize, f64)]| -> Vec<Record> {
        spins
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let mut x = made_up_record(id);
                x.rev.ramps_from = Some((20.0, 30.0, 0.3));
                let t = breaks.iter().find(|(j, _)| *j == i).map_or(22.5, |(_, t)| *t);
                x.base.brk = Some(Break { t, eas: 28.0, kind: 'b' });
                x
            })
            .collect()
    };
    assert_eq!(t_e_rule(&records(&[]), T_E).0, TeMove::Met);
    assert_eq!(t_e_rule(&records(&[(0, 22.0), (1, 24.0)]), T_E).0, TeMove::Met, "the rule's two ends");
    assert_eq!(t_e_rule(&records(&[(2, 21.9)]), T_E).0, TeMove::Shorten(2.5), "a break before the rudder");
    assert_eq!(t_e_rule(&records(&[(3, 24.1)]), T_E).0, TeMove::Lengthen(3.5), "a break late");
    assert!(matches!(t_e_rule(&records(&[(0, 21.0), (1, 25.0)]), T_E).0, TeMove::Review(_)), "both ways");
    assert!(matches!(t_e_rule(&records(&[(0, 18.0)]), 1.5).0, TeMove::Review(_)), "below the range");
    let mut none = records(&[]);
    none[4].base.brk = None;
    assert!(matches!(t_e_rule(&none, T_E).0, TeMove::Review(_)), "a spin with no break");
    let mut no_onset = records(&[]);
    no_onset[5].rev.ramps_from = None;
    assert!(matches!(t_e_rule(&no_onset, T_E).0, TeMove::Review(_)), "a spin with no onset");
}

/// The 15 flights whose script revision 1 doesn't change, S1 to S3 and B1 to B12, flown on the
/// legacy through gate7.rs and through this module: the same records, history line for line.
#[test]
fn the_s_and_b_flights_fly_as_gate7_s_on_the_legacy() {
    let h = the_harness();
    let env = env();
    let mut n = 0;
    for spec in flights().iter().filter(|s| matches!(s.script, Script::Stall { .. })) {
        let frozen = gate7::fly(&h, &env, Model::Legacy, spec);
        let ours = fly(&h, &env, Model::Legacy, spec);
        assert_eq!(ours.base.history, frozen.history, "{}'s history", spec.id);
        assert_eq!(gate7::summary(&ours.base), gate7::summary(&frozen), "{}'s summary", spec.id);
        assert!(!frozen.history.is_empty(), "{} flew", spec.id);
        n += 1;
    }
    assert_eq!(n, 15);
}

#[test]
fn g6_also_requires_the_rotation_to_stay_stopped() {
    let passing = SpinRecord {
        start: 20.0,
        end: 26.0,
        turns: 1.2,
        warning_held: true,
        stopped: Some(27.0),
        turns_to_stop: Some(0.4),
        level: Some(30.0),
        eas_max: 50.0,
        ..SpinRecord::default()
    };
    let g = |stays: Option<bool>| {
        let mut r = made_up_record("P1");
        r.base.spin = Some(passing.clone());
        r.rev.stays_stopped = stays;
        (r.rev.first, r.rev.first_alpha) = (Some((1.0, -150.0 * DEG)), Some(40.0 * DEG));
        let v = verdicts(&[r]);
        let item = |name: &str| v.iter().find(|(i, _, _)| i == name).map(|(_, ok, _)| *ok);
        (item("G5 P1"), item("G6 P1"))
    };
    assert_eq!(g(Some(true)), (Some(true), Some(true)), "gate7.rs's G5 and G6 pass, and it stays stopped");
    assert_eq!(g(Some(false)), (Some(true), Some(false)), "the warning back after the stop");
    assert_eq!(g(None), (Some(true), Some(false)), "no stop recorded");
}

/// G5's added sentence: both thresholds pass at their own value and fail just under it, in either
/// direction of turn, and G6 doesn't read them.
#[test]
fn g5_also_requires_a_stalled_turn_as_the_recovery_begins() {
    let passing = SpinRecord {
        turns: 1.2,
        warning_held: true,
        stopped: Some(27.0),
        turns_to_stop: Some(0.4),
        level: Some(30.0),
        eas_max: 50.0,
        ..SpinRecord::default()
    };
    let g = |at: Option<(f64, f64)>| {
        let mut r = made_up_record("P1");
        r.base.spin = Some(passing.clone());
        r.rev.stays_stopped = Some(true);
        r.rev.first = at.map(|(_, turn)| (-turn.signum(), turn * DEG));
        r.rev.first_alpha = at.map(|(alpha, _)| alpha * DEG);
        let v = verdicts(&[r]);
        let item = |name: &str| v.iter().find(|(i, _, _)| i == name).map(|(_, ok, _)| *ok);
        (item("G5 P1"), item("G6 P1"))
    };
    let (pass, fail) = ((Some(true), Some(true)), (Some(false), Some(true)));
    assert_eq!(g(Some((20.0, -45.0))), pass, "both at their thresholds, a left turn");
    assert_eq!(g(Some((20.0, 45.0))), pass, "and a right one");
    assert_eq!(g(Some((19.999, -45.0))), fail, "α under 20°");
    assert_eq!(g(Some((20.0, -44.999))), fail, "the turn under 45°/s");
    assert_eq!(g(None), fail, "no recovery begun");
}
