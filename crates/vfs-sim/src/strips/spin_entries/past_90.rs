//! Gate J1b (docs/design/m7-jump-at-180.md): how P1 to P8, and run 160's flat spins, move on the way past
//! 90° that `VFS_PAST_90` says. By hand: once on the solver before A, and once without it.
use super::super::evaluate::whole_wind::{SEEN, Seen};
use super::super::fit::optimizer::{in_order, threads};
use super::super::gate7::flights;
use super::super::gate7r1::{Record, fly, summary, verdicts};
use super::super::jump_180::{Past, chosen, counting};
use super::shielding::{DRAWN, behind, ruled, the_plate, the_wake, with_fin};
use super::*;

/// The airplane as it is, and run 160's ways 3 and 4: with the drawn fin in the wake, and with the tail's
/// rule too.
const AIRPLANES: [(&str, bool, bool); 3] = [
    ("as it is", false, false),
    ("the drawn fin in the wake", false, true),
    ("the drawn fin in the wake, and the tail's rule", true, true),
];

#[test]
#[ignore = "gate J1b, P1 to P8 and the flat spins past 90°, reported only: by hand, in release"]
fn gate_j1b_the_spins_past_90() {
    let specs: Vec<_> = flights().into_iter().filter(|s| s.id.starts_with('P')).collect();
    let env = env();
    let flown: Vec<((Record, Seen), Past)> = in_order(AIRPLANES.len() * specs.len(), threads(), |k| {
        let ((_, tail, drawn), spec) = (AIRPLANES[k / specs.len()], &specs[k % specs.len()]);
        let h = if drawn { with_fin(&DRAWN) } else { the_harness() };
        let (wake, plate) =
            if drawn { (Some(the_wake(&h)), Some(the_plate(&h, &DRAWN))) } else { (None, None) };
        SEEN.with(|s| s.set(Seen::default()));
        counting(|| {
            behind(wake, plate, || {
                let r = ruled([false, tail, drawn], true, || fly(&h, &env, Model::Strips, spec));
                (r, SEEN.with(std::cell::Cell::get))
            })
        })
    });
    println!("on {:?}", chosen());
    println!(
        "evaluations; with a strip's air from past 90° on the wing, the tail, the fin, any; the first; refused; digest"
    );
    for ((name, ..), flown) in AIRPLANES.iter().zip(flown.chunks(specs.len())) {
        println!("\n==== {name}");
        for ((r, seen), past) in flown {
            let [wing, tail, fin] = past.past;
            println!(
                "  {} {}; {wing} {tail} {fin} {}; {:?}; {}; {:016x}",
                r.base.id, past.solved, past.any, past.first, seen.refused, past.digest
            );
        }
        let records: Vec<Record> = flown.iter().map(|((r, _), _)| r.clone()).collect();
        records.iter().for_each(|r| print!("{}", summary(r)));
        for (item, ok, why) in verdicts(&records).iter().filter(|v| v.0.contains('P')) {
            println!("  {item}: {} ({why})", if *ok { "holds" } else { "doesn't" });
        }
    }
    for ((name, ..), flown) in AIRPLANES.iter().zip(flown.chunks(specs.len())) {
        for ((r, _), _) in flown.iter().filter(|(_, past)| past.any > 0) {
            println!("\n== {}, {name} ==", r.base.id);
            r.base.history.iter().for_each(|l| println!("{l}"));
        }
    }
}
