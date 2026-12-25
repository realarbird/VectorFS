//! Gate 7's flights (docs/design/m7-strip-step4b.md): a scripted pilot and a recorder, flying the
//! strips through step 4's harness (`Harness::tick` from `trim_strips`) and the legacy through
//! `dynamics::advance` from `trim_with` on its own derivatives, the same scripts on both.
//! Test-only; its tests are ignored and run once by hand, in release.
//!
//! - Sea level ISA, still air, the analytic terrain 10 km below (gate H's environment), heading
//!   north, at 120 Hz. EAS stands in for the handbook's KCAS.
//! - Each tick: the state is observed (a separate evaluation, with its own scratch, at the
//!   state and memory as they are), the events are read, the pilot sets the commands, and the
//!   model ticks. The commands an event reads are the ones in effect over the tick just flown.
//! - The pilot's constants are section 4's. The legacy shakedown may move only those marked
//!   "shakedown" (the lead's answer 2); every other constant, the events and the gates are frozen.
//!   The shakedown (run 39) moved none.
//!
//! The tests, each ignored and run once by hand, in release, its output committed before it's read:
//! - `gate_7_the_strips`: gate 7 (section 5), with R2, R3 and the strips' R5;
//! - `gate_7_shakedown_the_pilot_on_the_legacy`: the shakedown's test, and R4 with the legacy's R5;
//! - `report_7_r1_the_drag_gap`: R1, by trims alone.
use vfs_core::flight_model::StripAerodynamicsState;
use vfs_core::geodesy::{EARTH_RATE, from_ecef, ned_basis, ned_quaternion};
use vfs_core::math::{DEG, add, clamp, dot, euler, norm, qconj, qmul, qnormalize, rotate, sub, unrotate};
use vfs_core::types::{Controls, EnvironmentSnapshot, SimulationState};

use super::evaluate::{Downwash, Scratch};
use super::flight::{Flight, FlightError, Harness, trim_strips, trim_with};
use super::gate_h::{FULL_FUEL, KT, LIGHT_FUEL, condition, env, the_harness};
use super::geometry::WING;
use crate::aerodynamics::evaluate_forces_legacy_view;
use crate::dynamics::{PHYSICS_DT, advance, derivatives};
use crate::trim::InitialCondition;

// The pilot (section 4). "Shakedown": the legacy shakedown may move it (answer 2).

/// The bank hold, a = clamp(K_PHI (φ_c − φ) − K_P p, −1, 1), φ in rad and p in rad/s. Shakedown.
const K_PHI: f64 = 1.5;
const K_P: f64 = 0.3;
/// The β hold, rudder = clamp(RUDDER_SIGN K_BETA β, −1, 1), β in rad. Shakedown (the gain).
const K_BETA: f64 = 3.0;
/// The rudder's sign that makes the fin's force reduce β, asserted on the legacy's derivatives.
const RUDDER_SIGN: f64 = 1.0;
/// The entry's ramp aft from the trim's elevator, a second. Shakedown.
const RAMP_PER_S: f64 = 0.015;
/// A stall's recovery: the trim's elevator plus this for STALL_RECOVERY_HOLD_S, then the trim's.
/// Shakedown (the offset).
const STALL_RECOVERY_OFFSET: f64 = -0.2;
const STALL_RECOVERY_HOLD_S: f64 = 1.0;
/// A spin's recovery elevator, from neutral. Shakedown.
const SPIN_RECOVERY_ELEVATOR: f64 = -0.2;
/// The pull-out, e = clamp(e_trim + PULL_GAIN (PULL_TARGET − n_z), −1, 1). Shakedown.
const PULL_GAIN: f64 = 0.1;
const PULL_TARGET: f64 = 2.5;
/// The settle, at the trim's commands, and the banked flights' roll-in, s.
const SETTLE_S: f64 = 2.0;
const ROLL_IN_S: f64 = 6.0;
/// The skidded stalls' held rudder.
const SKID_RUDDER: f64 = 0.5;

// The events and the gates (sections 4 and 5), frozen.

/// The break: (a) q below BREAK_Q for BREAK_Q_S with the elevator aft of the trim's; (b) |φ − φ_c|
/// above BREAK_BANK with the warning on; (c) the elevator at full aft for BREAK_FULL_AFT_S.
const BREAK_Q: f64 = -2.0 * DEG;
const BREAK_Q_S: f64 = 0.25;
const BREAK_BANK: f64 = 15.0 * DEG;
const BREAK_FULL_AFT_S: f64 = 3.0;
/// Recovered: the warning at 0, |φ| below RECOVERED_BANK, EAS above RECOVERED_SPEED V_stall, γ ≥ 0.
const RECOVERED_BANK: f64 = 10.0 * DEG;
const RECOVERED_SPEED: f64 = 1.2;
/// G3: recovered within this of the break, s. A stall's flight ends this long after its break.
const RECOVERY_S: f64 = 15.0;
/// A spin's pro-spin: one turn or SPIN_MIN_S, whichever is longer (P1 to P4), or three turns
/// (P5 to P8), and at most SPIN_CAP_S.
const SPIN_MIN_S: f64 = 3.0;
const SPIN_CAP_S: f64 = 15.0;
/// The rotation has stopped at the first tick of a STOPPED_S window below STOPPED_RATE.
const STOPPED_RATE: f64 = 15.0 * DEG;
const STOPPED_S: f64 = 1.0;
/// G4: the bank's departure from φ_c in the G4_WINDOW_S after the break, at least G4_DEPARTURE.
const G4_WINDOW_S: f64 = 2.0;
const G4_DEPARTURE: f64 = 10.0 * DEG;
/// G5: the warning on from this after the pro-spin's start to its end, s.
const G5_DELAY_S: f64 = 1.0;
/// G6: the rotation stops within this many turns of the first recovery action.
const G6_TURNS: f64 = 1.0;
/// How long a spin's recovery and pull-out may run before the flight ends unfinished, s, and how
/// long level flight is held after the pull-out.
const SPIN_PHASE_CAP_S: f64 = 20.0;
const LEVEL_S: f64 = 2.0;
/// The history's rate: every 60th tick, 2 Hz.
const HISTORY_EVERY: u64 = 60;
/// Sea level ISA density, kg/m³, for EAS, and standard gravity for n_z.
const RHO0: f64 = 1.225;
const G0: f64 = 9.80665;

/// A flight's script.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Script {
    /// A power-off stall at a bank, rad, right positive (B), or wings level (S).
    Stall { bank: f64 },
    /// A skidded stall, the rudder held through the entry (W).
    Skid { rudder: f64 },
    /// A spin from S1's entry, +1 right and −1 left, for `turns` turns (P).
    Spin { direction: f64, turns: f64 },
}

/// One flight of section 3's list.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spec {
    pub(crate) id: &'static str,
    pub(crate) script: Script,
    pub(crate) flaps_deg: f64,
    pub(crate) fuel: f64,
    pub(crate) start_kt: f64,
}

/// Section 3's start speeds, kt: 1.3 times Figure 5-3's stall speed, rounded up to 5 kt.
fn start_kt(flaps_deg: f64, bank_deg: f64) -> f64 {
    let row = match flaps_deg as i32 {
        0 => [70.0, 75.0, 85.0],
        10 => [65.0, 75.0, 80.0],
        _ => [65.0, 70.0, 75.0],
    };
    match bank_deg.abs() as i32 {
        0 => row[0],
        30 => row[1],
        _ => row[2],
    }
}

/// Section 3's list, in its order: S1 to S3, B1 to B12 (by flaps, then 30° and 45°, left then
/// right), W1 to W4 (flaps 0, then 30; +0.5, then −0.5), P1 to P8 (one turn, then three; full,
/// then light; left, then right).
pub(crate) fn flights() -> Vec<Spec> {
    const S: [&str; 3] = ["S1", "S2", "S3"];
    const B: [&str; 12] = ["B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8", "B9", "B10", "B11", "B12"];
    const W: [&str; 4] = ["W1", "W2", "W3", "W4"];
    const P: [&str; 8] = ["P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8"];
    let mut v = vec![];
    for (i, flaps) in [0.0, 10.0, 30.0].into_iter().enumerate() {
        let script = Script::Stall { bank: 0.0 };
        v.push(Spec { id: S[i], script, flaps_deg: flaps, fuel: FULL_FUEL, start_kt: start_kt(flaps, 0.0) });
    }
    let mut k = 0;
    for flaps in [0.0, 10.0, 30.0] {
        for bank in [30.0, 45.0] {
            for side in [-1.0, 1.0] {
                let script = Script::Stall { bank: side * bank * DEG };
                let start_kt = start_kt(flaps, bank);
                v.push(Spec { id: B[k], script, flaps_deg: flaps, fuel: FULL_FUEL, start_kt });
                k += 1;
            }
        }
    }
    k = 0;
    for flaps in [0.0, 30.0] {
        for rudder in [SKID_RUDDER, -SKID_RUDDER] {
            let script = Script::Skid { rudder };
            v.push(Spec {
                id: W[k],
                script,
                flaps_deg: flaps,
                fuel: FULL_FUEL,
                start_kt: start_kt(flaps, 0.0),
            });
            k += 1;
        }
    }
    k = 0;
    for turns in [1.0, 3.0] {
        for fuel in [FULL_FUEL, LIGHT_FUEL] {
            for direction in [-1.0, 1.0] {
                let script = Script::Spin { direction, turns };
                v.push(Spec { id: P[k], script, flaps_deg: 0.0, fuel, start_kt: start_kt(0.0, 0.0) });
                k += 1;
            }
        }
    }
    v
}

/// The two models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Model {
    Strips,
    Legacy,
}

/// What the recorder reads at a state: angles in rad, rates in rad/s, EAS in m/s.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Sample {
    pub(crate) t: f64,
    pub(crate) eas: f64,
    pub(crate) alpha: f64,
    pub(crate) beta: f64,
    pub(crate) phi: f64,
    pub(crate) theta: f64,
    pub(crate) p: f64,
    pub(crate) q: f64,
    pub(crate) r: f64,
    /// The turn rate about the local vertical, right positive.
    pub(crate) turn: f64,
    pub(crate) nz: f64,
    pub(crate) altitude: f64,
    pub(crate) gamma: f64,
    pub(crate) warning: f64,
    /// The strips' mean α_e over each wing's strips, left then right; the legacy has none.
    pub(crate) wings: Option<[f64; 2]>,
}

/// A model in flight: the state (and the strips' memory), the tick's scratch and the observer's.
struct Engine<'h> {
    h: &'h Harness,
    model: Model,
    flight: Flight,
    tick: Scratch,
    look: Scratch,
}

impl Engine<'_> {
    fn tick(&mut self, env: &EnvironmentSnapshot, c: &Controls) -> Result<(), FlightError> {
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
    fn observe(&mut self, env: &EnvironmentSnapshot, c: &Controls, t: f64) -> Result<Sample, FlightError> {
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

/// The plain mean of α_e over each wing's strips, left (y < 0) then right, from the last
/// evaluation in `sc`.
fn wing_means(h: &Harness, sc: &Scratch) -> [f64; 2] {
    let (mut sum, mut n) = ([0.0; 2], [0.0; 2]);
    for (i, strip) in h.p.systems[WING].strips.iter().enumerate() {
        let side = usize::from(strip.reference[1] > 0.0);
        sum[side] += sc.work[WING].records[i].alpha_e;
        n[side] += 1.0;
    }
    [sum[0] / n[0], sum[1] / n[1]]
}

/// The pilot's phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Settle,
    RollIn,
    Entry,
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
            Phase::Entry => 'e',
            Phase::Recover => 'r',
            Phase::ProSpin => 'P',
            Phase::SpinRecover => 'R',
            Phase::PullOut => 'O',
            Phase::Level => 'L',
        }
    }
}

/// A break: when, at what EAS, and which kind, 'a', 'b' or 'c'.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Break {
    pub(crate) t: f64,
    pub(crate) eas: f64,
    pub(crate) kind: char,
}

/// A spin's records (R2, R3).
#[derive(Debug, Clone, Default)]
pub(crate) struct SpinRecord {
    pub(crate) start: f64,
    pub(crate) end: f64,
    /// Turns in the rudder's direction at the pro-spin's end, and whether the cap ended it.
    pub(crate) turns: f64,
    pub(crate) capped: bool,
    /// G5: the warning on at every tick from G5_DELAY_S after the start to the end.
    pub(crate) warning_held: bool,
    /// The last turn's mean turn rate, α and descent rate, and the strips' wings' mean α over
    /// its recorded samples.
    pub(crate) last_rate: f64,
    pub(crate) last_alpha: f64,
    pub(crate) last_descent: f64,
    pub(crate) last_wings: Option<[f64; 2]>,
    /// The first recovery action; the stop's tick and the turns to it; the pull-out's end at
    /// γ ≥ 0.
    pub(crate) stopped: Option<f64>,
    pub(crate) turns_to_stop: Option<f64>,
    pub(crate) level: Option<f64>,
    /// The largest EAS from the pro-spin's start to level flight.
    pub(crate) eas_max: f64,
}

/// A flight's record (R2).
#[derive(Debug, Clone)]
pub(crate) struct Record {
    pub(crate) id: &'static str,
    pub(crate) model: Model,
    pub(crate) script: Script,
    pub(crate) error: Option<String>,
    pub(crate) trim: Option<(f64, f64, f64)>,
    pub(crate) entry: Option<(f64, f64)>,
    pub(crate) onset: Option<(f64, f64, char)>,
    pub(crate) brk: Option<Break>,
    pub(crate) v_stall: Option<f64>,
    pub(crate) second: Option<Break>,
    pub(crate) recovered: Option<f64>,
    /// The bank's largest departure from φ_c in G4_WINDOW_S after the break, signed.
    pub(crate) departure: Option<f64>,
    pub(crate) alpha_max: f64,
    pub(crate) p: (f64, f64),
    pub(crate) q: (f64, f64),
    pub(crate) r: (f64, f64),
    pub(crate) nz_max: f64,
    pub(crate) eas_max: f64,
    pub(crate) height_lost: Option<f64>,
    pub(crate) spin: Option<SpinRecord>,
    pub(crate) history: Vec<String>,
}

impl Record {
    fn new(spec: &Spec, model: Model) -> Self {
        Record {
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
}

/// A condition's start, for "held for a time".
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

/// Trims `spec`'s start on `model`: the engine, the trim's commands and its α.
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

/// Flies `spec` on `model` by section 4's script, recording as it goes. A harness error ends
/// the flight with its record so far and the error.
pub(crate) fn fly(h: &Harness, env: &EnvironmentSnapshot, model: Model, spec: &Spec) -> Record {
    let mut record = Record::new(spec, model);
    if let Err(e) = fly_into(h, env, model, spec, &mut record) {
        record.error = Some(e.to_string());
    }
    record
}

fn fly_into(
    h: &Harness,
    env: &EnvironmentSnapshot,
    model: Model,
    spec: &Spec,
    rec: &mut Record,
) -> Result<(), FlightError> {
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
    let (mut nose, mut full_aft, mut quiet) = (Held::default(), Held::default(), Held::default());
    let mut rearmed = false;
    let mut v_min = f64::INFINITY;
    let mut entry_start = 0.0;
    let mut break_alt = 0.0;
    let mut alt_min = f64::INFINITY;
    let mut spin_rec = SpinRecord::default();
    let mut turns = 0.0;
    let mut recovery_turns = 0.0;
    let mut window_turns = 0.0;
    let mut recovery_start = 0.0;
    let mut pull_start = 0.0;
    let mut last_turn: Vec<(f64, Sample, bool)> = vec![];
    let mut level_at = None;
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
        // The break and the second break: (a) and (c) only with the elevator in effect aft of the
        // trim's, (b) with the warning on, and after a first break only once re-armed.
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
        let mut done = false;
        match phase {
            Phase::Settle | Phase::RollIn => {}
            Phase::Entry => {
                v_min = v_min.min(x.eas);
                if let Some(kind) = kind(true) {
                    rec.brk = Some(Break { t, eas: x.eas, kind });
                    rec.v_stall = Some(v_min);
                    break_alt = x.altitude;
                    alt_min = x.altitude;
                    nose = Held::default();
                    full_aft = Held::default();
                    if spin.is_some() {
                        phase = Phase::ProSpin;
                        spin_rec.start = t;
                        spin_rec.warning_held = true;
                    } else {
                        phase = Phase::Recover;
                    }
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
                alt_min = alt_min.min(x.altitude);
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
                    last_turn_stats(&mut spin_rec, &last_turn, turns);
                    phase = Phase::SpinRecover;
                    recovery_start = t;
                    recovery_turns = turns;
                }
                turns += direction * x.turn * PHYSICS_DT / (2.0 * std::f64::consts::PI);
            }
            Phase::SpinRecover => {
                let (direction, _) = spin.unwrap_or((1.0, 1.0));
                alt_min = alt_min.min(x.altitude);
                spin_rec.eas_max = spin_rec.eas_max.max(x.eas);
                // The stop is the window's first tick, and the turns count to it (fix c).
                let was_quiet = quiet.0.is_some();
                let stopped = quiet.for_at_least(x.turn.abs() < STOPPED_RATE, t, STOPPED_S);
                if !was_quiet && quiet.0.is_some() {
                    window_turns = turns;
                }
                if stopped {
                    spin_rec.stopped = quiet.0;
                    spin_rec.turns_to_stop = Some(window_turns - recovery_turns);
                    phase = Phase::PullOut;
                    pull_start = t;
                } else if t - recovery_start >= SPIN_PHASE_CAP_S - 1e-9 {
                    done = true;
                }
                turns += direction * x.turn * PHYSICS_DT / (2.0 * std::f64::consts::PI);
            }
            Phase::PullOut => {
                alt_min = alt_min.min(x.altitude);
                spin_rec.eas_max = spin_rec.eas_max.max(x.eas);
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
            phase = if bank != 0.0 { Phase::RollIn } else { Phase::Entry };
        }
        if phase == Phase::RollIn && t >= SETTLE_S + ROLL_IN_S - 1e-9 {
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
            Phase::Entry => Controls {
                elevator: (e_trim + RAMP_PER_S * (t - entry_start)).min(1.0),
                aileron: bank_hold,
                rudder: skid.unwrap_or(beta_hold),
                throttle: 0.0,
                ..trim
            },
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
                rudder: -direction,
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
            break;
        }
        engine.tick(env, &c)?;
        k += 1;
    }
    rec.height_lost = rec.brk.map(|_| break_alt - alt_min);
    if spin.is_some() {
        rec.spin = Some(spin_rec);
    }
    Ok(())
}

/// φ_c for the commands set after this tick's phase change.
fn phi_c_after(phase: Phase, bank: f64, t: f64) -> f64 {
    match phase {
        Phase::RollIn => bank * ((t - SETTLE_S) / ROLL_IN_S).clamp(0.0, 1.0),
        Phase::Entry => bank,
        _ => 0.0,
    }
}

/// The last turn's means, over the pro-spin's ticks from the one at which the turns reached
/// their final count less one (the whole pro-spin if it made less than a turn); the strips'
/// wings' means over the recorded (2 Hz) samples among them.
fn last_turn_stats(rec: &mut SpinRecord, ticks: &[(f64, Sample, bool)], turns: f64) {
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

/// One history line (R5), fixed width: t s, EAS kt, α β φ θ °, p q r and the turn rate °/s, n_z,
/// altitude m, the elevator, aileron, rudder, throttle and flaps commands, the warning and the
/// phase.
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

/// The history's header.
const HISTORY_HEADER: &str = "     t    EAS      α      β       φ      θ       p       q       r    turn   n_z     alt  \
                              elev   ail    rud  thr   flap  warn ph";

fn kt(v: f64) -> f64 {
    v / KT
}

/// A flight's summary (R2), a few fixed lines.
pub(crate) fn summary(r: &Record) -> String {
    let mut s = String::new();
    let model = match r.model {
        Model::Strips => "strips",
        Model::Legacy => "legacy",
    };
    s += &format!("{} ({model}) {:?}\n", r.id, r.script);
    if let Some((eas, alpha, e)) = r.trim {
        s += &format!("  trim: EAS {:.2} kt, α {:.2}°, elevator {:+.4}\n", kt(eas), alpha / DEG, e);
    }
    if let Some(e) = &r.error {
        s += &format!("  ERROR: {e}\n");
    }
    if let Some((t, eas, ph)) = r.onset {
        s += &format!("  warning onset: t {t:.2} s, EAS {:.2} kt, phase {ph}\n", kt(eas));
    } else {
        s += "  warning onset: none\n";
    }
    match (r.brk, r.v_stall, r.entry) {
        (Some(b), Some(vs), Some((te, ve))) => {
            let decel = if b.t > te { kt(ve - b.eas) / (b.t - te) } else { 0.0 };
            s += &format!(
                "  break: ({}) t {:.2} s, EAS {:.2} kt; V_stall {:.2} kt; entry {:.2} kt/s\n",
                b.kind,
                b.t,
                kt(b.eas),
                kt(vs),
                decel
            );
            if let Some((_, vw, _)) = r.onset {
                s += &format!("  V_warning − V_stall: {:+.2} kt\n", kt(vw - vs));
            }
        }
        _ => s += "  break: none\n",
    }
    if let Some(b) = r.second {
        s += &format!("  second break: ({}) t {:.2} s, EAS {:.2} kt\n", b.kind, b.t, kt(b.eas));
    }
    match (r.recovered, r.brk) {
        (Some(t), Some(b)) => s += &format!("  recovered: t {t:.2} s, {:.2} s after the break\n", t - b.t),
        _ => {
            if r.spin.is_none() {
                s += "  recovered: no\n";
            }
        }
    }
    if let Some(d) = r.departure {
        s += &format!(
            "  bank's largest departure from φ_c in {G4_WINDOW_S} s after the break: {:+.2}°\n",
            d / DEG
        );
    }
    s += &format!(
        "  α max {:.2}°; p {:+.1}/{:+.1}, q {:+.1}/{:+.1}, r {:+.1}/{:+.1} °/s; n_z max {:.2}; EAS max {:.2} kt",
        r.alpha_max / DEG,
        r.p.0 / DEG,
        r.p.1 / DEG,
        r.q.0 / DEG,
        r.q.1 / DEG,
        r.r.0 / DEG,
        r.r.1 / DEG,
        r.nz_max,
        kt(r.eas_max)
    );
    if let Some(h) = r.height_lost {
        s += &format!("; height lost {h:.1} m");
    }
    s += "\n";
    if let Some(p) = &r.spin {
        s += &format!(
            "  spin: pro-spin {:.2}-{:.2} s, {:.3} turns{}; warning held from +{G5_DELAY_S} s: {}\n",
            p.start,
            p.end,
            p.turns,
            if p.capped { " (capped)" } else { "" },
            p.warning_held
        );
        s += &format!(
            "  last turn: rate {:+.1} °/s, α {:.2}°, descent {:.1} m/s",
            p.last_rate / DEG,
            p.last_alpha / DEG,
            p.last_descent
        );
        if let Some(w) = p.last_wings {
            s += &format!("; wings' mean α left {:.2}°, right {:.2}°", w[0] / DEG, w[1] / DEG);
        }
        s += "\n";
        match (p.stopped, p.turns_to_stop) {
            (Some(at), Some(n)) => {
                s += &format!("  stopped: t {at:.2} s, {n:.3} turns after the first recovery action\n");
            }
            _ => s += "  stopped: no\n",
        }
        match p.level {
            Some(t) => s += &format!("  level: t {t:.2} s; EAS max to level {:.2} kt\n", kt(p.eas_max)),
            None => s += &format!("  level: no; EAS max {:.2} kt\n", kt(p.eas_max)),
        }
    }
    s
}

/// The rudder's sign (section 4), and the aileron's and elevator's, on the legacy's derivatives
/// at `s`: aft elevator (+) pitches the nose up, right aileron (+) rolls right, a sideslip from
/// the right (β > 0) yaws the nose right (the fin restores), and RUDDER_SIGN β of rudder yaws the
/// same way, so the fin's force reduces β.
pub(crate) fn assert_the_pilot_s_signs(
    h: &Harness,
    env: &EnvironmentSnapshot,
    s: &SimulationState,
    c: &Controls,
) {
    let d = |x: &SimulationState| derivatives(x, c, env, &h.a).expect("the legacy's derivatives");
    let base = d(s);
    let surface = |i: usize, by: f64| {
        let mut x = s.clone();
        x.surfaces[i] += by;
        d(&x)
    };
    assert!(surface(0, 0.01)[11] > base[11], "aft elevator pitches the nose up");
    assert!(surface(1, 0.01)[10] > base[10], "right aileron rolls right");
    let slip =
        SimulationState { velocity: add(s.velocity, rotate(s.attitude, [0.0, 1.0, 0.0])), ..s.clone() };
    let by_beta = d(&slip)[12] - base[12];
    assert!(by_beta > 0.0, "a sideslip from the right yaws the nose right");
    let by_rudder = surface(2, RUDDER_SIGN * 0.01)[12] - base[12];
    assert!(by_rudder * by_beta > 0.0, "RUDDER_SIGN β of rudder yaws the fin's restoring way");
}

/// The pilot's constants as flown, for a run's record.
pub(crate) fn constants() -> String {
    format!(
        "pilot: K_PHI {K_PHI}, K_P {K_P}, K_BETA {K_BETA}, RUDDER_SIGN {RUDDER_SIGN}, RAMP_PER_S {RAMP_PER_S}, \
         STALL_RECOVERY_OFFSET {STALL_RECOVERY_OFFSET}, STALL_RECOVERY_HOLD_S {STALL_RECOVERY_HOLD_S}, \
         SPIN_RECOVERY_ELEVATOR {SPIN_RECOVERY_ELEVATOR}, PULL_GAIN {PULL_GAIN}, PULL_TARGET {PULL_TARGET}, \
         SETTLE_S {SETTLE_S}, ROLL_IN_S {ROLL_IN_S}, SKID_RUDDER {SKID_RUDDER}"
    )
}

/// Gate 7's items on one model's records (section 5), each with its verdict and why: on the
/// strips, gated; on the legacy, reported.
pub(crate) fn verdicts(records: &[Record]) -> Vec<(String, bool, String)> {
    let gated = |r: &&Record| !matches!(r.script, Script::Spin { turns, .. } if turns > 1.0);
    let stalls = |r: &&Record| !matches!(r.script, Script::Spin { .. });
    let mut out = vec![];
    for r in records.iter().filter(gated) {
        out.push((format!("G1 {}", r.id), r.error.is_none(), r.error.clone().unwrap_or_default()));
    }
    for r in records.iter().filter(stalls) {
        let (ok, why) = match (r.brk, r.onset, r.v_stall) {
            (Some(b), Some((to, vw, _)), Some(vs)) => (
                to < b.t && vw > vs,
                format!("onset {to:.2} s at {:.2} kt; break {:.2} s, V_stall {:.2} kt", kt(vw), b.t, kt(vs)),
            ),
            _ => (false, "no break, or no warning".to_owned()),
        };
        out.push((format!("G2 {}", r.id), ok, why));
        let (ok, why) = match (r.brk, r.recovered) {
            (Some(b), Some(t)) => {
                let second = r.second.filter(|s| s.t < t);
                (
                    t - b.t <= RECOVERY_S + 1e-9 && second.is_none(),
                    format!(
                        "recovered {:.2} s after the break; second break before it: {:?}",
                        t - b.t,
                        second.map(|s| s.kind)
                    ),
                )
            }
            _ => (false, "not recovered".to_owned()),
        };
        out.push((format!("G3 {}", r.id), ok, why));
    }
    for r in records.iter().filter(|r| matches!(r.id, "W1" | "W2")) {
        let rudder = match r.script {
            Script::Skid { rudder } => rudder,
            _ => 0.0,
        };
        let (ok, why) = match r.departure {
            Some(d) => (
                d * rudder > 0.0 && d.abs() >= G4_DEPARTURE,
                format!("departure {:+.2}°, rudder {rudder:+}", d / DEG),
            ),
            None => (false, "no departure recorded".to_owned()),
        };
        out.push((format!("G4 {}", r.id), ok, why));
    }
    for r in records.iter().filter(|r| matches!(r.id, "P1" | "P2" | "P3" | "P4")) {
        let (ok5, why5, ok6, why6) = match &r.spin {
            Some(p) => (
                p.turns >= 1.0 && !p.capped && p.warning_held,
                format!(
                    "{:.3} turns the rudder's way, capped {}, warning held {}",
                    p.turns, p.capped, p.warning_held
                ),
                p.turns_to_stop.is_some_and(|n| n <= G6_TURNS)
                    && p.stopped.is_some()
                    && p.level.is_some()
                    && p.eas_max < never_exceed(),
                format!(
                    "turns to stop {:?}, level {:?}, EAS max {:.2} kt",
                    p.turns_to_stop.map(|n| (n * 1000.0).round() / 1000.0),
                    p.level,
                    kt(p.eas_max)
                ),
            ),
            None => (false, "no spin".to_owned(), false, "no spin".to_owned()),
        };
        out.push((format!("G5 {}", r.id), ok5, why5));
        out.push((format!("G6 {}", r.id), ok6, why6));
    }
    out
}

/// The trainer's never-exceed speed, m/s.
fn never_exceed() -> f64 {
    crate::aircraft::trainer().v_speeds.never_exceed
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
        println!("\n== {} ==", r.id);
        println!("{HISTORY_HEADER}");
        for l in &r.history {
            println!("{l}");
        }
    }
}

/// Gate 7 on the strips (section 5): every flight flown, each summary, the items with their
/// verdicts, the histories, then the gate. P5 to P8 are reported only (R3).
#[test]
#[ignore = "gate 7 on the strips: run once by hand, in release, its output committed before it's read"]
fn gate_7_the_strips() {
    let h = the_harness();
    let env = env();
    println!("{}", constants());
    let s1 = &flights()[0];
    let p = condition(s1.start_kt, s1.fuel, 0.0);
    let t = trim_with(&h.a, &env, &p, 0.0, |s, c, e| derivatives(s, c, e, &h.a)).expect("the legacy trims");
    assert_the_pilot_s_signs(&h, &env, &t.state, &t.controls);
    println!("signs: asserted at S1's legacy trim\n");
    let records = fly_all(&h, &env, Model::Strips);
    let verdicts = verdicts(&records);
    println!("\ngate 7's items on the strips (gated):");
    for (item, ok, why) in &verdicts {
        println!("  {item}: {} ({why})", if *ok { "pass" } else { "FAIL" });
    }
    print_histories(&records);
    let failed: Vec<&str> = verdicts.iter().filter(|v| !v.1).map(|v| v.0.as_str()).collect();
    assert!(failed.is_empty(), "gate 7 fails on the strips: {failed:?}");
}

/// The shakedown's test (run 39), and R4: the legacy's same flights, its items reported.
#[test]
#[ignore = "step 4b's shakedown and R4: the pilot on the legacy alone; run by hand, in release"]
fn gate_7_shakedown_the_pilot_on_the_legacy() {
    let h = the_harness();
    let env = env();
    println!("{}", constants());
    let s1 = &flights()[0];
    let p = condition(s1.start_kt, s1.fuel, 0.0);
    let t = trim_with(&h.a, &env, &p, 0.0, |s, c, e| derivatives(s, c, e, &h.a)).expect("the legacy trims");
    assert_the_pilot_s_signs(&h, &env, &t.state, &t.controls);
    println!("signs: asserted at S1's legacy trim\n");
    let records = fly_all(&h, &env, Model::Legacy);
    println!("\ngate 7's items on the legacy (reported, not gated):");
    for (item, ok, why) in verdicts(&records) {
        println!("  {item}: {} ({why})", if ok { "pass" } else { "FAIL" });
    }
    print_histories(&records);
}

/// R1's trim on `model` at `p`, flaps 0: the throttle, the RPM and the true airspeed, m/s; None
/// where the trim fails.
pub(super) fn throttle_at(
    h: &Harness,
    env: &EnvironmentSnapshot,
    model: Model,
    p: &InitialCondition,
) -> Option<(f64, f64, f64)> {
    let t = match model {
        Model::Strips => trim_strips(h, env, p, 0.0, &mut h.scratch()).ok()?.2,
        Model::Legacy => trim_with(&h.a, env, p, 0.0, |s, c, e| derivatives(s, c, e, &h.a)).ok()?,
    };
    Some((t.controls.throttle, t.x[6], norm(t.state.velocity)))
}

/// R1's bisection: the largest `x` in [lo, hi] to `tol` at which the trim holds with the
/// throttle below 1, and the trim there. None unless lo holds and hi doesn't.
pub(super) fn full_throttle(
    mut lo: f64,
    mut hi: f64,
    tol: f64,
    mut at: impl FnMut(f64) -> Option<(f64, f64, f64)>,
) -> Option<(f64, (f64, f64, f64))> {
    let holds = |v: Option<(f64, f64, f64)>| v.filter(|t| t.0 < 1.0 - 1e-6);
    let mut best = holds(at(lo))?;
    if holds(at(hi)).is_some() {
        return None;
    }
    while hi - lo > tol {
        let mid = 0.5 * (lo + hi);
        match holds(at(mid)) {
            Some(t) => {
                lo = mid;
                best = t;
            }
            None => hi = mid,
        }
    }
    Some((lo, best))
}

/// R1, the drag gap (section 6), by trims alone, on both models, full fuel (the handbook's 2,550
/// lb), flaps 0, in still ISA air:
/// - the climb at 74 kt (the trim's calibrated airspeed) at sea level: the path angle at which
///   the trim's throttle reaches 1, to 0.01°, and V sin γ against 730 fpm;
/// - the top speed at 8,000 ft, level: the calibrated airspeed at which the trim's throttle
///   reaches 1, to 0.1 kt, its true airspeed and RPM against 124 KTAS at 2,700 RPM.
#[test]
#[ignore = "step 4b's R1: run once by hand, in release, its output committed before it's read"]
fn report_7_r1_the_drag_gap() {
    let h = the_harness();
    let env = env();
    for (model, name) in [(Model::Strips, "strips"), (Model::Legacy, "legacy")] {
        let climb = full_throttle(0.0, 15.0, 0.01, |deg| {
            throttle_at(&h, &env, model, &condition(74.0, FULL_FUEL, deg))
        });
        match climb {
            Some((deg, (throttle, rpm, tas))) => println!(
                "{name}: climb at 74 KCAS, sea level: γ {deg:.2}° (throttle {throttle:.5}, {rpm:.0} RPM), \
                 TAS {:.2} kt, {:.0} fpm, against 730 fpm",
                tas / KT,
                tas * (deg * DEG).sin() * 60.0 / 0.3048
            ),
            None => println!("{name}: climb at 74 KCAS, sea level: not bracketed in 0° to 15°"),
        }
        let high =
            |kt: f64| InitialCondition { altitude_msl: 8000.0 * 0.3048, ..condition(kt, FULL_FUEL, 0.0) };
        let top = full_throttle(60.0, 160.0, 0.1, |kt| throttle_at(&h, &env, model, &high(kt)));
        match top {
            Some((kt, (throttle, rpm, tas))) => println!(
                "{name}: top speed at 8,000 ft: {kt:.1} KCAS, {:.1} KTAS at {rpm:.0} RPM (throttle {throttle:.5}), \
                 against 124 KTAS at 2,700 RPM",
                tas / KT
            ),
            None => println!("{name}: top speed at 8,000 ft: not bracketed in 60 to 160 KCAS"),
        }
    }
}
