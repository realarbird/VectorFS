//! The last states of P3 and P7 (docs/design/m7-fin-shielding.md): the air's pitching moment
//! against the inertia's, and what the rudder does there. Static and reported only.
use vfs_core::math::{cross, mat_vec};

use super::super::evaluate::Downwash;
use super::super::evaluate::whole_wind::{ON, ONCOMING, TRUE_ANGLE};
use super::super::explore7::{qs, strips_read};
use super::super::gate7::{Model, flights};
use super::super::gate7r1::{self, LAST};
use super::super::geometry::FIN;
use super::skid::{loads, moved};
use super::*;

/// `run` with the whole-wind rule on `which`, from the oncoming wind, at the true angle or not.
fn ruled<R>(which: [bool; 3], true_angle: bool, run: impl FnOnce() -> R) -> R {
    ONCOMING.with(|x| x.set(true));
    TRUE_ANGLE.with(|x| x.set(true_angle));
    ON.with(|x| x.set(which));
    let out = run();
    ON.with(|x| x.set([false; 3]));
    TRUE_ANGLE.with(|x| x.set(false));
    ONCOMING.with(|x| x.set(false));
    out
}

#[test]
#[ignore = "P3's and P7's last states, reported only: by hand, in release, once"]
fn the_last_states_pitch_and_rudder() {
    const TAIL_ONLY: [bool; 3] = [false, true, false];
    let (h, env) = (the_harness(), env());
    // Full right rudder against a left spin, as the script holds it.
    let c = Controls { elevator: -0.2, rudder: 1.0, ..vfs_core::types::neutral_controls() };
    let states = [
        ("P3, today", "P3", [false; 3], true),
        ("P7, today", "P7", [false; 3], true),
        ("P7, the rule on the tail", "P7", TAIL_ONLY, true),
        ("P7, the first rule on the tail", "P7", TAIL_ONLY, false),
    ];
    for (name, id, which, true_angle) in states {
        let spec = flights().into_iter().find(|s| s.id == id).expect("in the list");
        let record = ruled(which, true_angle, || gate7r1::fly(&h, &env, Model::Strips, &spec));
        println!("\n{name}\n    {}", record.base.history.last().expect("its history"));
        let last = LAST.take().expect("its last state");
        let (s, memory) = (&last.state, Downwash::Lagged(&last.memory));
        ruled(which, true_angle, || {
            let read = strips_read(&h, &env, s, &c, memory, &mut h.scratch()).expect("evaluates");
            // Steady: the moment is ω × (I ω).
            let inertia = cross(s.omega, mat_vec(read.f.inertia, s.omega))[1];
            let per = qs(&h.a, &read.f) * h.a.chord;
            println!(
                "    A: the air's pitching moment {:.0} N·m, C_m {:+.4}; the inertia's {:.0}, {:+.4}; off by {:.1}%",
                read.f.moment[1],
                read.f.moment[1] / per,
                inertia,
                inertia / per,
                100.0 * (read.f.moment[1] / inertia - 1.0)
            );
        });
        for (what, fin) in [("today's fin", false), ("the rule on the fin", true)] {
            let at = |rudder: f64| {
                let s = moved(s, 2, rudder * h.a.limits.rudder);
                let on = [false, which[1], fin];
                ruled(on, true_angle, || loads(&h, &env, &s, &c, memory).parts[FIN][2])
            };
            let (with, neutral, against) = (at(-1.0), at(0.0), at(1.0));
            println!(
                "    B, {what}: the fin's C_n, rudder with the turn {with:+.4}, neutral {neutral:+.4}, against {against:+.4}; \
                 neutral to against {:+.4}",
                against - neutral
            );
        }
    }
}
