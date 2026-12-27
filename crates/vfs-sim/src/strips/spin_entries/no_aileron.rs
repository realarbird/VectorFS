//! Spin entries that don't use the aileron, at the utility category's loading
//! (docs/design/m7-spins-in-the-utility-category.md, "The third set"). Reported only.
use super::super::gate_h::{FULL_FUEL, LIGHT_FUEL};
use super::super::gate7::{Script, Spec};
use super::super::gate7r1;
use super::utility::{TWO_ABOARD_FUEL, it_spins, loaded};
use super::*;

/// Spin 10's elevator before the stick goes back, ° up over where it began, every half second
/// (NASA CR-168438, figure 7.6; `spins-cr168438.tsv`). The last step's rate goes on after it.
const RECORDED: [f64; 15] = [0.0, 0.5, 0.9, 1.7, 2.4, 2.8, 3.2, 3.5, 4.4, 5.3, 6.3, 7.2, 8.2, 9.7, 11.2];
const RECORDED_STEP_S: f64 = 0.5;

/// The recorded pull at `t` s, °.
fn recorded(t: f64) -> f64 {
    let last = RECORDED.len() - 1;
    let i = ((t / RECORDED_STEP_S) as usize).min(last - 1);
    RECORDED[i] + (RECORDED[i + 1] - RECORDED[i]) * (t / RECORDED_STEP_S - i as f64)
}

/// The stick's way back to the warning.
#[derive(Clone, Copy, Debug)]
enum Slowdown {
    /// Of its travel, a second.
    Steady(f64),
    Recorded,
}

/// One of the note's entries that this file flies: H, R, RI and HA. G is gate 7's own.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    pub(super) name: &'static str,
    start_kt: f64,
    slowdown: Slowdown,
    power: bool,
    /// From the warning to the stick's and the rudder's stops, s.
    to_full_s: f64,
    aileron: bool,
    pub(super) turns: &'static [f64],
}

pub(super) const ENTRIES: [Entry; 4] = [
    Entry {
        name: "H, the handbook's without the aileron",
        start_kt: 70.0,
        slowdown: Slowdown::Steady(0.03),
        power: true,
        to_full_s: 2.0,
        aileron: false,
        turns: &[1.0, 2.0],
    },
    Entry {
        name: "R, the recorded one",
        start_kt: 78.0,
        slowdown: Slowdown::Recorded,
        power: true,
        to_full_s: 0.75,
        aileron: false,
        turns: &[1.0, 2.0],
    },
    Entry {
        name: "RI, the recorded one at idle",
        start_kt: 78.0,
        slowdown: Slowdown::Recorded,
        power: false,
        to_full_s: 0.75,
        aileron: false,
        turns: &[1.0, 2.0],
    },
    Entry {
        name: "HA, H with the aileron into the spin",
        start_kt: 70.0,
        slowdown: Slowdown::Steady(0.03),
        power: true,
        to_full_s: 2.0,
        aileron: true,
        turns: &[1.0],
    },
];

/// What the 12 flights of H came to on the profile as it was on 27 December 2026. Every later change to the
/// spins is read beside them. H, its flights and this text don't change (the note's "A test case").
pub(super) const RUN_280: &str =
    include_str!("../../../../../docs/design/m7-strip-runs/280-spins-without-the-aileron.txt");

/// The longest that full stick and rudder are held, s.
const HELD_AT_MOST_S: f64 = 15.0;

#[derive(Clone, Copy, PartialEq)]
enum At {
    Settle,
    Slow,
    In,
    Out,
    Pull,
}

/// What a flight came to: whether it spins as the recovery starts, its line, the state at the end of
/// each turn and the rows.
pub(super) struct Flown {
    pub(super) spins: bool,
    stop: Option<f64>,
    text: String,
    pub(super) rows: Vec<String>,
    /// The most wind from outside the turn while full controls are held, °: the least β its way.
    pub(super) skid: f64,
}

impl Flown {
    pub(super) fn said(&self) -> String {
        let stop = self.stop.map_or("never".to_owned(), |t| format!("{t:.2}"));
        format!("{}; stops in {stop}; {}", if self.spins { "SPINS" } else { "doesn't spin" }, self.text)
    }
}

fn state(x: &Sample, side: f64) -> String {
    format!(
        "{:.1} kt, α {:.1}°, β {:+.1}°, p q r {:+.0} {:+.0} {:+.0}, {:+.0}°/s its way, n_z {:.2}",
        x.eas / KT,
        x.alpha / DEG,
        side * x.beta / DEG,
        side * x.p / DEG,
        x.q / DEG,
        side * x.r / DEG,
        side * x.turn / DEG,
        x.nz
    )
}

/// One entry on `h`, to the side of `side`, held for `turns`.
fn enter(
    h: &Harness,
    env: &EnvironmentSnapshot,
    entry: &Entry,
    fuel: f64,
    side: f64,
    turns: f64,
) -> Result<Flown, FlightError> {
    enter_seen(h, env, entry, (fuel, side, turns), &mut |_, _, _, _| {}, &mut |_, _, _, _| {})
}

/// [`enter`], with `look` on every tick while full stick and rudder are held and the s since they began.
pub(super) fn enter_looked(
    h: &Harness,
    env: &EnvironmentSnapshot,
    entry: &Entry,
    flown: (f64, f64, f64),
    look: &mut dyn FnMut(&Flight, &Controls, &Sample, f64),
) -> Result<Flown, FlightError> {
    enter_seen(h, env, entry, flown, &mut |_, _, _, _| {}, look)
}

/// H held for two turns, with `see` at the end of each and then at the flight's end (its turns infinite).
pub(super) fn h_seen(
    h: &Harness,
    env: &EnvironmentSnapshot,
    (fuel, side): (f64, f64),
    see: &mut dyn FnMut(&Flight, &Controls, &Sample, f64),
) -> Result<Flown, FlightError> {
    enter_seen(h, env, &ENTRIES[0], (fuel, side, 2.0), see, &mut |_, _, _, _| {})
}

fn enter_seen(
    h: &Harness,
    env: &EnvironmentSnapshot,
    entry: &Entry,
    (fuel, side, turns): (f64, f64, f64),
    see: &mut dyn FnMut(&Flight, &Controls, &Sample, f64),
    look: &mut dyn FnMut(&Flight, &Controls, &Sample, f64),
) -> Result<Flown, FlightError> {
    let one_turn = 2.0 * std::f64::consts::PI;
    let mut tick = h.scratch();
    let (flight, trim, _) = trim_strips(h, env, &condition(entry.start_kt, fuel, 0.0), 0.0, &mut tick)?;
    let mut engine = Engine { h, model: Model::Strips, flight, tick, look: h.scratch() };
    let (mut c, mut at, mut since) = (trim, At::Settle, 0.0);
    let (mut from, mut started, mut held) = (0.0, None, 0.0);
    let mut recovery = Recovery::default();
    // The turns since the first recovery action, a tick each.
    let mut out_turns: Vec<f64> = vec![0.0];
    let (mut spins, mut before, mut stop) = (false, String::new(), None);
    let (mut ends, mut rows, mut skid) = (String::new(), vec![], f64::INFINITY);
    let mut k: u64 = 0;
    loop {
        let t = k as f64 * PHYSICS_DT;
        let x = engine.observe(env, &c, t)?;
        if k.is_multiple_of(60) {
            rows.push(format!(
                "{t:6.1} | {} | {:.2} | {:6.3} {:6.3} {:6.3} {:5.3} {}",
                state(&x, side),
                x.warning,
                c.elevator,
                c.aileron,
                c.rudder,
                c.throttle,
                ["settle", "slow", "in", "out", "pull"][at as usize]
            ));
        }
        let mut done = false;
        match at {
            At::Settle if t >= SETTLE_S - 1e-9 => (at, since) = (At::Slow, t),
            At::Slow if x.warning > 0.0 || c.elevator >= 1.0 => {
                before = format!("the warning at {:.1} kt after {:.1} s; ", x.eas / KT, t - since);
                (at, since, from) = (At::In, t, c.elevator);
            }
            At::In => {
                let full = t - since - entry.to_full_s;
                if started.is_none() && side * x.turn > 0.0 && it_spins(x.alpha / DEG, x.turn / DEG) {
                    started = Some(full);
                }
                if full >= -1e-9 {
                    look(&engine.flight, &c, &x, full);
                    skid = skid.min(side * x.beta / DEG);
                    let was = held;
                    held += side * x.turn * PHYSICS_DT / one_turn;
                    if held.floor() > was.floor() && held >= 1.0 {
                        ends += &format!("\n      after {:.0} turn(s): {}", held.floor(), state(&x, side));
                        see(&engine.flight, &c, &x, held.floor());
                    }
                }
                if held >= turns || full >= HELD_AT_MOST_S - 1e-9 {
                    spins = side * x.turn > 0.0 && it_spins(x.alpha / DEG, x.turn / DEG);
                    before += &format!(
                        "{}; {held:.2} turns held in {full:.1} s; as the recovery starts {}",
                        started.map_or("never a spin".to_owned(), |s| format!("a spin {s:+.1} s from full")),
                        state(&x, side)
                    );
                    (at, since) = (At::Out, t);
                    recovery.observe(&x);
                }
            }
            At::Out => {
                out_turns.push(out_turns[out_turns.len() - 1] + x.turn.abs() * PHYSICS_DT / one_turn);
                if recovery.observe(&x).is_some() {
                    // The window that shows the stop is a second long.
                    stop = Some(out_turns[out_turns.len().saturating_sub(1 + (1.0 / PHYSICS_DT) as usize)]);
                    (at, since) = (At::Pull, t);
                } else {
                    done = t - since >= SPIN_PHASE_CAP_S - 1e-9;
                }
            }
            At::Pull => done = x.gamma >= 0.0 || t - since >= SPIN_PHASE_CAP_S - 1e-9,
            _ => {}
        }
        if done {
            see(&engine.flight, &c, &x, f64::INFINITY);
            let text = format!("{before}; at the end {}{ends}", state(&x, side));
            return Ok(Flown { spins, stop, text, rows, skid });
        }
        let bank_hold = (-K_PHI * x.phi - K_P * x.p).clamp(-1.0, 1.0);
        let beta_hold = (K_BETA * x.beta).clamp(-1.0, 1.0);
        let idle = !entry.power || started.is_some();
        c = match at {
            At::Settle => Controls { aileron: bank_hold, rudder: beta_hold, ..trim },
            At::Slow => {
                let pulled = match entry.slowdown {
                    Slowdown::Steady(rate) => rate * (t - since),
                    Slowdown::Recorded => recorded(t - since) * DEG / h.a.limits.elevator,
                };
                Controls {
                    elevator: (trim.elevator + pulled).min(1.0),
                    aileron: bank_hold,
                    rudder: beta_hold,
                    throttle: if entry.power { trim.throttle } else { 0.0 },
                    ..trim
                }
            }
            At::In => {
                let w = ((t - since) / entry.to_full_s).min(1.0);
                Controls {
                    elevator: from + w * (1.0 - from),
                    aileron: if entry.aileron && started.is_none() { w * side } else { 0.0 },
                    rudder: beta_hold + w * (side - beta_hold),
                    throttle: if idle { 0.0 } else { trim.throttle },
                    ..trim
                }
            }
            At::Out => Controls {
                elevator: SPIN_RECOVERY_ELEVATOR,
                aileron: 0.0,
                rudder: recovery.rudder,
                throttle: 0.0,
                ..trim
            },
            At::Pull => Controls {
                elevator: (trim.elevator + PULL_GAIN * (PULL_TARGET - x.nz)).clamp(-1.0, 1.0),
                aileron: 0.0,
                rudder: 0.0,
                throttle: 0.0,
                ..trim
            },
        };
        engine.tick(env, &c)?;
        k += 1;
    }
}

/// G, gate 7's own pilot: what it says of the spin, by the note's rule on its record's last row before
/// the recovery.
fn gate_7_s(h: &Harness, env: &EnvironmentSnapshot, fuel: f64, side: f64, turns: f64) -> Flown {
    let script = Script::Spin { direction: side, turns };
    let spec = Spec { id: "G", script, flaps_deg: 0.0, fuel, start_kt: 70.0 };
    let r = gate7r1::fly(h, env, Model::Strips, &spec);
    let rows: Vec<String> = r
        .base
        .history
        .into_iter()
        .filter(|l| l.trim_start().starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    let words = |l: &String| l.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let held = rows.iter().map(words).rfind(|w| w[18].starts_with('P'));
    let at = |w: &[String], i: usize| w[i].parse::<f64>().expect("a number");
    let spins = held.as_ref().is_some_and(|w| side * at(w, 9) > 0.0 && it_spins(at(w, 2), at(w, 9)));
    let last = held.map_or("no pro-spin row".to_owned(), |w| {
        format!(
            "in its last row before the recovery {:.1} kt, α {:.1}°, β {:+.1}°, p q r {:+.0} {:+.0} {:+.0}, \
             {:+.0}°/s its way, n_z {:.2}",
            at(&w, 1),
            at(&w, 2),
            side * at(&w, 3),
            side * at(&w, 6),
            at(&w, 7),
            side * at(&w, 8),
            side * at(&w, 9),
            at(&w, 10)
        )
    });
    let held = r.base.spin.as_ref().map_or(f64::NAN, |s| s.turns);
    let error = r.base.error.map_or(String::new(), |e| format!("; {e}"));
    let stop = r.base.spin.as_ref().and_then(|s| s.turns_to_stop);
    Flown { spins, stop, text: format!("{held:.2} turns held; {last}{error}"), rows, skid: f64::NAN }
}

#[test]
fn the_recorded_pull_is_the_note_s() {
    assert_eq!(recorded(0.0), 0.0);
    assert!((recorded(0.25) - 0.25).abs() < 1e-12 && (recorded(7.0) - 11.2).abs() < 1e-12);
    // Past the record it goes on at 3° a second.
    assert!((recorded(8.0) - 14.2).abs() < 1e-12);
}

/// The third set: the five entries, three fuels, left and right. Reported only.
#[test]
#[ignore = "the spin entries without the aileron at 25% of the chord, reported only: by hand, in release, once"]
fn the_entries_without_the_aileron() {
    const G: &str = "G, gate 7's own";
    let (base, env) = (the_harness(), env());
    let (base, env) = (&base, &env);
    let fly_all = |entry: Option<&Entry>| -> Vec<(String, Result<Flown, FlightError>)> {
        let mut all = vec![];
        for &turns in entry.map_or(&[1.0, 2.0][..], |e| e.turns) {
            for fuel in [LIGHT_FUEL, TWO_ABOARD_FUEL, FULL_FUEL] {
                let h = loaded(base, fuel);
                for (name, side) in [("left", -1.0), ("right", 1.0)] {
                    let flown = match entry {
                        Some(e) => enter(&h, env, e, fuel, side, turns),
                        None => Ok(gate_7_s(&h, env, fuel, side, turns)),
                    };
                    all.push((format!("{turns:.0} turn(s), {fuel:.0} kg, {name}"), flown));
                }
            }
        }
        all
    };
    let fly_all = &fly_all;
    let all: Vec<(&str, _)> = std::thread::scope(|scope| {
        let runs: Vec<_> = std::iter::once(None)
            .chain(ENTRIES.iter().map(Some))
            .map(|e| (e.map_or(G, |e| e.name), scope.spawn(move || fly_all(e))))
            .collect();
        runs.into_iter().map(|(name, t)| (name, t.join().expect("an entry"))).collect()
    });
    println!(
        "Rates, the sideslip and the turn are positive its way. β under 0 is wind from outside the turn."
    );
    for (name, flown) in &all {
        let good = flown.iter().filter(|(_, f)| f.as_ref().is_ok_and(|f| f.spins)).count();
        println!("\n==== {name}: {good} of {} spin", flown.len());
        for (id, f) in flown {
            match f {
                Ok(f) => println!("  {id}: {}", f.said()),
                Err(e) => println!("  {id}: no result: {e}"),
            }
        }
    }
    println!(
        "\n  t | the state | warning | elevator, aileron, rudder, throttle, phase; G's rows are gate 7's own"
    );
    for (name, flown) in &all {
        for (id, f) in flown {
            println!("\n== {id}, {name} ==");
            if let Ok(f) = f {
                f.rows.iter().for_each(|l| println!("{l}"));
            }
        }
    }
}

/// Run 280's words on the flight `id` of H.
fn run_280_s(id: &str) -> &'static str {
    let (_, h) = RUN_280.split_once(&format!("\n==== {}", ENTRIES[0].name)).expect("H's part");
    let h = h.split_once("\n==== ").expect("its end").0;
    let (_, own) = h.split_once(&format!("\n  {id}: ")).expect("its flight");
    let end = own.find("\n  1 turn(s)").into_iter().chain(own.find("\n  2 turn(s)")).min();
    own[..end.unwrap_or(own.len())].trim_end()
}

/// The test case: H's 12 flights beside run 280's. Reported only, and not a gate.
#[test]
#[ignore = "entry H's 12 flights beside run 280's, reported only: by hand, in release"]
fn entry_h_beside_run_280() {
    let (base, env) = (the_harness(), env());
    let short = |said: &str| said.split("; ").take(2).collect::<Vec<_>>().join("; ");
    let (mut same, mut spin, mut stop, mut quarter) = (0, [0; 2], [0; 2], [0; 2]);
    for &turns in ENTRIES[0].turns {
        for fuel in [LIGHT_FUEL, TWO_ABOARD_FUEL, FULL_FUEL] {
            let h = loaded(&base, fuel);
            for (name, side) in [("left", -1.0), ("right", 1.0)] {
                let id = format!("{turns:.0} turn(s), {fuel:.0} kg, {name}");
                let was = run_280_s(&id);
                let now = match enter(&h, &env, &ENTRIES[0], fuel, side, turns) {
                    Ok(f) => f.said(),
                    Err(e) => format!("no result; stops in never; {e}"),
                };
                same += usize::from(now == was);
                for (i, said) in [was, now.as_str()].into_iter().enumerate() {
                    let turns_to_stop = said.split("; stops in ").nth(1).and_then(|s| s.split(';').next());
                    let turns_to_stop = turns_to_stop.and_then(|s| s.parse::<f64>().ok());
                    let spins = said.starts_with("SPINS");
                    spin[i] += usize::from(spins);
                    stop[i] += usize::from(spins && turns_to_stop.is_some());
                    quarter[i] += usize::from(spins && turns_to_stop.is_some_and(|t| t <= 0.25));
                }
                println!("{id}: run 280 {} | now {}", short(was), short(&now));
                if now != was {
                    println!("    then: {was}\n    now:  {now}");
                }
            }
        }
    }
    println!(
        "of 12, run 280 and now: spin {spin:?}, stop {stop:?}, within a quarter turn {quarter:?}; {same} the same to the letter"
    );
}

#[test]
fn run_280_s_words_on_h_are_found() {
    let said = run_280_s("2 turn(s), 144 kg, right");
    assert!(said.starts_with("SPINS; stops in 0.50; the warning at 59.9 kt"), "{said}");
    assert!(said.ends_with("n_z 2.00"), "{said}");
    let said = run_280_s("1 turn(s), 5 kg, left");
    assert!(said.starts_with("SPINS; stops in never;") && said.ends_with("n_z 1.36"), "{said}");
}
