//! The spins with one thing about the second profile revision changed at a time
//! (docs/design/m7-strip-profile-revision-2.md, "Predictions 5 to 9, as read"). By hand, one run for each of
//! `ARMS`, named by `VFS_REVISION_ARM`. Reported only.
use vfs_core::flight_model::{StripAerodynamicsDefinition, StripControl};

use super::super::fit::optimizer::{in_order, threads};
use super::super::gate7::flights;
use super::super::gate7r1::{Record, fly, summary, verdicts};
use super::script2::entries_by_the_second_script;
use super::*;

pub(in crate::strips) type Edit = fn(&mut StripAerodynamicsDefinition);

/// The revision, then without each of its four changes, then the fin's return ending at 22 and 35° where
/// it's 25°, and the elevator's measured −1.07 at 25° where it's −0.82.
pub(in crate::strips) const ARMS: [(&str, Edit); 8] = [
    ("the-revision", |_| {}),
    ("no-body-side-force", |d| {
        d.body.side_force_per_rad.clear();
        d.body.side_force_point_m = None;
    }),
    ("no-body-yaw", |d| d.body.yaw_per_rad.clear()),
    ("no-fin-fade", |d| d.interference.fin_sideslip_fade.clear()),
    ("no-control-limits", |d| {
        d.surfaces.iter_mut().flat_map(|s| &mut s.controls).for_each(|c| c.lift_limit_change.clear());
    }),
    ("fin-back-by-22", |d| fin_back_by(d, 22.0)),
    ("fin-back-by-35", |d| fin_back_by(d, 35.0)),
    ("elevator-1.07", |d| {
        let elevator =
            |c: &&mut vfs_core::flight_model::ControlSpanDefinition| c.control == StripControl::Elevator;
        for c in d.surfaces.iter_mut().flat_map(|s| &mut s.controls).filter(elevator) {
            let last = c.lift_limit_change.last_mut().expect("the elevator's table");
            assert_eq!(last[2], -0.82);
            last[2] = -1.07;
        }
    }),
];

fn fin_back_by(d: &mut StripAerodynamicsDefinition, deg: f64) {
    let last = d.interference.fin_sideslip_fade.last_mut().expect("the fin's table");
    assert_eq!(*last, [25.0 * DEG, 1.0]);
    last[0] = deg * DEG;
}

pub(in crate::strips) fn arm(edit: Edit) -> Harness {
    let h = the_harness();
    let mut d = h.d.clone();
    edit(&mut d);
    let mut changed = Harness::new(h.a.clone(), d).expect("the harness builds");
    (changed.settings, changed.propeller) = (h.settings, h.propeller);
    changed
}

/// Each arm but the first changes the profile, and the four that leave one out together leave all out.
#[test]
fn each_arm_is_its_own_change() {
    let whole = the_harness().d;
    let mut none = whole.clone();
    for (k, (name, edit)) in ARMS.iter().enumerate() {
        assert_eq!(arm(*edit).d == whole, k == 0, "{name}");
        if (1..=4).contains(&k) {
            edit(&mut none);
        }
    }
    assert!(none == without_them(&whole), "the four left out");
}

#[test]
#[ignore = "the spins with one change of the second revision, reported only: by hand, in release, once an arm"]
fn the_spins_with_one_change() {
    let name = std::env::var("VFS_REVISION_ARM").expect("set VFS_REVISION_ARM");
    let (_, edit) = ARMS.iter().find(|(n, _)| *n == name).expect("one of ARMS");
    let (h, env) = (arm(*edit), env());
    println!("==== {name}");
    let specs: Vec<_> = flights().into_iter().filter(|s| ["P1", "P2", "P3", "P4"].contains(&s.id)).collect();
    let records: Vec<Record> = in_order(specs.len(), threads(), |i| fly(&h, &env, Model::Strips, &specs[i]));
    records.iter().for_each(|r| print!("{}", summary(r)));
    for (item, ok, why) in verdicts(&records).iter().filter(|v| v.0.contains('P')) {
        println!("  {item}: {} ({why})", if *ok { "holds" } else { "doesn't" });
    }
    for r in &records {
        println!("  {} at its end: {}", r.base.id, r.base.history.last().map_or("", String::as_str));
    }
    println!("\n==== {name}: the first script");
    entries_on(&h);
    println!("\n==== {name}: the second script");
    entries_by_the_second_script(&h);
}
