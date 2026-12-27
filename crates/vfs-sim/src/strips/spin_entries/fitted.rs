//! Entry H and its neighbours on the fitted air (docs/design/m7-entry-h-on-the-fitted-air.md), beside the
//! estimates' in the same program. Reported only: no gate, and nothing is moved for it.
use vfs_core::math::sub;

use super::super::calibrated::{AIR, pinned};
use super::super::evaluate::Downwash;
use super::super::gate_h::{FULL_FUEL, LIGHT_FUEL};
use super::no_aileron::{ENTRIES, Entry, Flown, RUN_280, enter_looked};
use super::skid::rates;
use super::utility::{TWO_ABOARD_FUEL, loaded};
use super::why_it_skids::{Air, PARTS};
use super::*;

/// What makes the swing is read each half second between these, s after full controls.
const READ_S: [f64; 2] = [1.0, 4.0];
/// Half a second, in ticks.
const EVERY: i64 = 60;

/// One flight of the plan: the entry, the fuel, the side and the turns.
#[derive(Clone, Copy)]
struct Planned {
    entry: &'static Entry,
    fuel: f64,
    side: f64,
    turns: f64,
}

impl Planned {
    /// Its name as run 280 gives it.
    fn id(&self) -> String {
        let side = if self.side < 0.0 { "left" } else { "right" };
        format!("{:.0} turn(s), {:.0} kg, {side}", self.turns, self.fuel)
    }

    /// Whether what makes its swing is read: H for two turns with 82 kg, to either side.
    fn is_read(&self) -> bool {
        self.entry.name == ENTRIES[0].name && self.turns == 2.0 && self.fuel == TWO_ABOARD_FUEL
    }
}

/// Run 285's flights, H held for two turns, or run 286's: every other one of H, R, RI and HA.
fn planned(two_of_h: bool) -> Vec<Planned> {
    let mut all = vec![];
    for (i, entry) in ENTRIES.iter().enumerate() {
        for &turns in entry.turns {
            if (i == 0 && turns == 2.0) != two_of_h {
                continue;
            }
            for fuel in [LIGHT_FUEL, TWO_ABOARD_FUEL, FULL_FUEL] {
                all.extend([-1.0, 1.0].map(|side| Planned { entry, fuel, side, turns }));
            }
        }
    }
    all
}

/// A flight and, where it's read, what makes its swing.
struct OneFlight {
    said: String,
    rows: Vec<String>,
    swing: Vec<String>,
}

/// C_l, C_m and C_n by part, all of them, what the turn asks for and the accelerations left over.
fn by_part(
    h: &Harness,
    env: &EnvironmentSnapshot,
    f: &Flight,
    c: &Controls,
    x: &Sample,
    side: f64,
) -> String {
    let air = Air::at(h, env, &f.state, c, Downwash::Lagged(&f.memory));
    let asked = air.asked(rates(&f.state));
    let moment = Air::whole(&air.moment);
    let three = |v: [f64; 4]| format!("{:+.4} {:+.3} {:+.4}", v[1], v[2], v[3]);
    let mut out = format!(
        "{:.1} kt, α {:.1}°, β {:+.1}°, {:+.0}°/s its way\n",
        x.eas / KT,
        x.alpha / DEG,
        side * x.beta / DEG,
        side * x.turn / DEG
    );
    for (i, part) in PARTS.iter().enumerate() {
        writeln!(out, "    {part:<16} {}", three(air.by_part(i, side))).expect("writes");
    }
    let of = |m| three(air.coefficients([0.0; 3], m, side));
    writeln!(out, "    {:<16} {}", "all of it", of(moment)).expect("writes");
    writeln!(out, "    {:<16} {}", "the turn asks for", of(asked)).expect("writes");
    write!(out, "    {:<16} {}", "left over", of(sub(moment, asked))).expect("writes");
    out
}

fn fly(base: &Harness, env: &EnvironmentSnapshot, plan: &Planned) -> OneFlight {
    let h = loaded(base, plan.fuel);
    let mut swing = vec![];
    let flown =
        enter_looked(&h, env, plan.entry, (plan.fuel, plan.side, plan.turns), &mut |f, c, x, full| {
            let k = (full / PHYSICS_DT).round() as i64;
            if plan.is_read() && k % EVERY == 0 && (READ_S[0]..=READ_S[1]).contains(&(k as f64 * PHYSICS_DT))
            {
                let at = k as f64 * PHYSICS_DT;
                swing.push(format!("  {at:.1} s: {}", by_part(&h, env, f, c, x, plan.side)));
            }
        });
    match flown {
        Ok(f) => {
            let said = f.said();
            let Flown { rows, .. } = f;
            OneFlight { said, rows, swing }
        }
        Err(e) => OneFlight { said: format!("no result: {e}"), rows: vec![], swing },
    }
}

/// The flights on one air, on as many threads as there are cores.
fn fly_all(base: &Harness, env: &EnvironmentSnapshot, plans: &[Planned]) -> Vec<OneFlight> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: Vec<_> = plans.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(plan) = plans.get(i) else { break };
                    *out[i].lock().expect("a flight") = Some(fly(base, env, plan));
                }
            });
        }
    });
    out.into_iter().map(|f| f.into_inner().expect("a flight").expect("flown")).collect()
}

/// Run 280's words and rows on a flight.
fn run_280_s(plan: &Planned) -> (&'static str, Vec<&'static str>) {
    let (words, rows) = RUN_280.split_once("\n  t | the state").expect("the rows");
    let (_, own) = words.split_once(&format!("\n==== {}: ", plan.entry.name)).expect("the entry");
    let own = own.split("\n==== ").next().expect("its flights");
    let (_, said) = own.split_once(&format!("\n  {}: ", plan.id())).expect("its flight");
    let end = said.find("\n  1 turn(s)").into_iter().chain(said.find("\n  2 turn(s)")).min();
    let title = format!("\n== {}, {} ==\n", plan.id(), plan.entry.name);
    let (_, own) = rows.split_once(&title).expect("its rows");
    let own = own.lines().take_while(|l| l.contains(" | ")).collect();
    (said[..end.unwrap_or(said.len())].trim_end(), own)
}

fn print(air: &str, plans: &[Planned], flown: &[OneFlight]) {
    for entry in &ENTRIES {
        let of: Vec<_> = plans.iter().zip(flown).filter(|(p, _)| p.entry.name == entry.name).collect();
        if of.is_empty() {
            continue;
        }
        let spin = of.iter().filter(|(_, f)| f.said.starts_with("SPINS")).count();
        println!("\n==== {air}, {}: {spin} of {} spin", entry.name, of.len());
        of.iter().for_each(|(p, f)| println!("  {}: {}", p.id(), f.said));
    }
    for (p, f) in plans.iter().zip(flown).filter(|(p, _)| p.is_read()) {
        println!(
            "\n==== {air}, what makes the swing of {}: C_l C_m C_n, + its way, by the s from full controls",
            p.id()
        );
        f.swing.iter().for_each(|l| println!("{l}"));
    }
    for (p, f) in plans.iter().zip(flown) {
        println!("\n== {air}, {}, {} ==", p.id(), p.entry.name);
        f.rows.iter().for_each(|l| println!("{l}"));
    }
}

fn on_both_airs(two_of_h: bool) {
    let frozen = pinned(AIR).expect("the fitted air");
    let (estimates, env) = (the_harness(), env());
    let plans = planned(two_of_h);
    println!(
        "Rates, the sideslip and the turn are positive its way. β under 0 is wind from outside the turn."
    );
    let ours = fly_all(&estimates, &env, &plans);
    print("the estimates", &plans, &ours);
    let same = |(p, f): &(&Planned, &OneFlight)| {
        let (said, rows) = run_280_s(p);
        f.said == said && f.rows == rows
    };
    let matching = plans.iter().zip(&ours).filter(same).count();
    println!("\nthe estimates beside run 280: {matching} of {} the same to the letter", plans.len());
    assert_eq!(matching, plans.len(), "the estimates don't fly run 280, so the fitted air doesn't fly");
    println!("\n{}, from {}", frozen.record, AIR.expect("it's pinned").0);
    let theirs = fly_all(&frozen.harness, &env, &plans);
    print("the fitted air", &plans, &theirs);
}

#[test]
#[ignore = "entry H for two turns on the estimates and the fitted air, reported only: by hand, in release, once"]
fn h_for_two_turns() {
    on_both_airs(true);
}

#[test]
#[ignore = "H for one turn, R, RI and HA on both airs, reported only: by hand, in release, once"]
fn the_other_entries() {
    on_both_airs(false);
}

/// The 42 flights are run 280's without gate 7's own, each once, and each is found there with its rows.
#[test]
fn the_flights_are_run_280_s() {
    let (h, others) = (planned(true), planned(false));
    assert_eq!((h.len(), others.len()), (6, 36));
    let mut ids: Vec<String> =
        h.iter().chain(&others).map(|p| format!("{}, {}", p.id(), p.entry.name)).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 42);
    for p in h.iter().chain(&others) {
        let (said, rows) = run_280_s(p);
        assert!(
            said.starts_with("SPINS; stops in ") || said.starts_with("doesn't spin; stops in "),
            "{said}"
        );
        assert!(rows.len() > 20 && rows[0].trim_start().starts_with("0.0 | "), "{:?}", rows.first());
    }
    assert_eq!(h.iter().filter(|p| p.is_read()).count(), 2);
    assert!(!others.iter().any(Planned::is_read));
}

/// The fit's own changes are still there once the airplane is loaded for the flights.
#[test]
fn the_loading_keeps_the_fitted_air() {
    let frozen = pinned(AIR).expect("the fitted air");
    let (fitted, ours) = (loaded(&frozen.harness, TWO_ABOARD_FUEL), loaded(&the_harness(), TWO_ABOARD_FUEL));
    assert_eq!(fitted.propeller, [frozen.values[5], frozen.values[6]]);
    assert_eq!(fitted.d.body.drag_area_m2, frozen.values[2]);
    assert_eq!(fitted.a.engine_loss.induction_exponent, frozen.values[7]);
    assert_eq!(fitted.d.stall_warning, frozen.harness.d.stall_warning);
    let polars = |h: &Harness| serde_json::to_string(&h.d.polars).expect("encodes");
    assert_eq!(polars(&fitted), polars(&frozen.harness));
    assert_ne!(polars(&fitted), polars(&ours));
    // Both are loaded alike: the same weight and the same CG on the wing.
    assert_eq!(fitted.a.payload_mass, ours.a.payload_mass);
    assert_eq!(quarter_chord_x(&fitted), quarter_chord_x(&ours));
}
