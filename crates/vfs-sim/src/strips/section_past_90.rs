//! The measured section past 90° on trial (docs/design/m7-section-past-90-plan.md, "The trial, exactly"):
//! what a process runs on, by `VFS_SECTION`, and the gates that aren't another item's already. Test-only.
use std::borrow::Cow;

use vfs_core::flight_model::{StripAerodynamicsDefinition, StripControl};
use vfs_core::math::{DEG, add, cross, dot, smoothstep, sub};

use super::evaluate::{Commands, Downwash, Input, Scratch, Settings, try_evaluate_with};
use super::explore_r4::{at_the_ground, input, parked};
use super::gate_h::{FULL_FUEL, KT, the_harness};
use super::geometry::{FIN, Prepared, Strip, System, TAIL, WING, prepare};
use super::jump_180::{A, by, the_reading, with_the_reading};
use super::section::{Polar, SectionSettings, table};
use super::solve::flow;
use crate::aerodynamics::mass_properties;

/// Which sections and controls: the profile's own, the reading past 90°, or that and the controls scaled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Trial {
    Own,
    Section,
    Both,
}

/// This process's, by `VFS_SECTION`: the profile's own without it.
pub(super) fn trial() -> Trial {
    static CHOSEN: std::sync::OnceLock<Trial> = std::sync::OnceLock::new();
    *CHOSEN.get_or_init(|| match std::env::var("VFS_SECTION").as_deref() {
        Err(_) => Trial::Own,
        Ok("section") => Trial::Section,
        Ok("both") => Trial::Both,
        Ok(other) => panic!("VFS_SECTION is section or both, not {other}"),
    })
}

/// `d`, with the reading past 90° where this process's trial has it.
pub(crate) fn on_trial(d: &StripAerodynamicsDefinition) -> Cow<'_, StripAerodynamicsDefinition> {
    if trial() == Trial::Own { Cow::Borrowed(d) } else { Cow::Owned(with_the_reading(d)) }
}

pub(crate) fn controls_scaled() -> bool {
    trial() == Trial::Both
}

/// A control's effect with the wind from straight behind, over its effect with it from in front: the
/// plan's table. The trim turns the whole surface, so it keeps its own.
pub(super) fn ratio(control: StripControl) -> f64 {
    match control {
        StripControl::Flaps | StripControl::Aileron => 0.10,
        StripControl::Rudder => 0.11,
        StripControl::Elevator => 0.16,
        StripControl::Trim => 1.0,
    }
}

/// What the controls turn `s`'s angle by where the oncoming air is at `alpha`: `whole` up to 90°, and
/// from there down to each one's ratio at 180°.
pub(crate) fn controls_angle(system: &System, s: &Strip, commands: &Commands, alpha: f64, whole: f64) -> f64 {
    let quarter = 90.0 * DEG;
    if alpha.abs() <= quarter {
        return whole;
    }
    let behind = smoothstep(quarter, 180.0 * DEG, alpha.abs());
    let lost = |&(c, share): &(usize, f64)| {
        let control = &system.controls[c];
        let command = commands.of(control.kind);
        let factor = table(&control.large_deflection, control.deflection_per_command * command, 1.0);
        share * control.angle_per_command * command * factor * (1.0 - ratio(control.kind)) * behind
    };
    whole - s.controls.iter().map(lost).sum::<f64>()
}

/// A with both, whatever this process runs on.
fn a_with_both() -> Settings {
    let s = by(A);
    Settings { section: SectionSettings { controls_scaled: true, ..s.section }, ..s }
}

/// The harness's airplane with the reading.
fn with_both() -> Prepared {
    let h = the_harness();
    prepare(&with_the_reading(&h.d), h.a.wing_area, h.a.prop_diameter).expect("it prepares")
}

const SURFACES: [usize; 3] = [WING, TAIL, FIN];

/// Gate S1's half: the reading's 29 nodes, as they were read.
#[test]
fn s1_the_nodes_are_the_reading_s() {
    let digest = |rows: &[[f64; 4]]| {
        rows.iter()
            .flatten()
            .flat_map(|x| x.to_bits().to_le_bytes())
            .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
    };
    let mut rows: Vec<[f64; 4]> = the_reading().into_iter().filter(|r| r[0] > 90.0).collect();
    assert_eq!(rows.len(), 29);
    assert_eq!(digest(&rows), 0x3ad6_c8ec_2920_6b61);
    for i in 0..rows.len() {
        for k in 0..4 {
            let own = rows[i][k];
            rows[i][k] += 0.005;
            assert_ne!(digest(&rows), digest(&the_reading()[1..]), "row {i}, column {k}");
            rows[i][k] = own;
        }
    }
    // The evaluator takes a section's greatest and least lift over the whole circle, so these have to stay
    // our own stalls'.
    let (own, now) = (the_harness().p, with_both());
    for (a, b) in own.polars.iter().zip(&now.polars) {
        let of = |p: &Polar| {
            [p.cl_max, p.alpha_max, p.cl_min, p.alpha_min, p.alpha_zero_lift, p.lift_slope].map(f64::to_bits)
        };
        assert_eq!(of(a), of(b));
    }
}

/// The controls' share by the angle: whole to 90°, the ratio at 180°, the same on both sides of it, and
/// the trim untouched.
#[test]
fn the_controls_scaling_is_the_plan_s() {
    let h = the_harness();
    for (k, kind, c) in [
        (WING, StripControl::Flaps, Commands { flaps: 1.0, ..Commands::default() }),
        (WING, StripControl::Aileron, Commands { aileron: 1.0, ..Commands::default() }),
        (TAIL, StripControl::Elevator, Commands { elevator: -1.0, ..Commands::default() }),
        (TAIL, StripControl::Trim, Commands { trim: 1.0, ..Commands::default() }),
        (FIN, StripControl::Rudder, Commands { rudder: 1.0, ..Commands::default() }),
    ] {
        let system = &h.p.systems[k];
        let mut seen = 0;
        for s in &system.strips {
            let whole = super::solve::control_terms(system, s, &h.p.polars[s.polar], &c).angle;
            if whole == 0.0 {
                continue;
            }
            seen += 1;
            let at = |deg: f64| controls_angle(system, s, &c, deg * DEG, whole);
            for deg in [0.0, 45.0, 90.0, -90.0] {
                assert_eq!(at(deg).to_bits(), whole.to_bits(), "{kind:?} at {deg}°");
            }
            for (deg, behind) in [(180.0, 1.0), (135.0, 0.5), (90.0 + 1e-7, 0.0)] {
                let want = whole * (1.0 - (1.0 - ratio(kind)) * behind);
                assert!((at(deg) - want).abs() < 1e-12 && at(deg) == at(-deg), "{kind:?} at {deg}°");
            }
        }
        assert!(seen > 0, "{kind:?} is on no strip");
    }
}

/// Gate S2: nothing in front moves. Every polar value to 90° either way, and the loads of every state of
/// gate J1's whose strips all have their air, oncoming and effective, within 90°.
#[test]
#[ignore = "the section past 90°'s gate S2: by hand, in release"]
fn gate_s2_nothing_in_front_moves() {
    let h = the_harness();
    let now = with_both();
    for (own, new) in h.p.polars.iter().zip(&now.polars) {
        for k in -9000..=9000 {
            let a = 0.01 * f64::from(k) * DEG;
            let of = |p: &Polar| {
                let c = p.at(a);
                [c.cl, c.cd, c.cm].map(f64::to_bits)
            };
            assert_eq!(of(own), of(new), "at {}°", a / DEG);
        }
    }
    let inputs = super::jump_180::j1_s_states(&h);
    let mut scratch = [h.scratch(), Scratch::new(&now)];
    let (mut within, mut past, mut moved) = (0, [0; 2], [0; 3]);
    for (k, at) in inputs.iter().enumerate() {
        let run = |p: &Prepared, s: &Settings, scratch: &mut Scratch| {
            let out = try_evaluate_with(p, s, at, Downwash::Instant, scratch).expect("it solves");
            let bits: Vec<u64> = out.force.iter().chain(&out.moment).map(|x| x.to_bits()).collect();
            let (mut oncoming, mut effective) = (0.0f64, 0.0f64);
            for surface in SURFACES {
                for (s, r) in p.systems[surface].strips.iter().zip(&scratch.work[surface].records) {
                    oncoming = oncoming.max(flow(s, r.onset, None).0.abs());
                    effective = effective.max(r.alpha_e.abs());
                }
            }
            (bits, oncoming <= 90.0 * DEG, effective <= 90.0 * DEG)
        };
        let [s0, s1] = &mut scratch;
        let (own, oncoming, effective) = run(&h.p, &Settings::bounded(), s0);
        let (new, ..) = run(&now, &a_with_both(), s1);
        let changed = usize::from(own != new);
        if oncoming && effective {
            within += 1;
            moved[0] += changed;
            assert_eq!(changed, 0, "S2 fails at state {k}");
        } else {
            let i = usize::from(!oncoming);
            past[i] += 1;
            moved[1 + i] += changed;
        }
    }
    println!(
        "S2: {} states: {within} with every strip's air within 90°, {} of them moved; {} with only an effective \
         angle past 90°, {} moved; {} with the oncoming air past 90°, {} moved",
        inputs.len(),
        moved[0],
        past[0],
        moved[1],
        past[1],
        moved[2]
    );
}

/// Glauert's share of the angle for a control of `e` of the chord in front of the rest: what its turning
/// is worth with the wind from behind.
fn share_from_behind(e: f64) -> f64 {
    let theta = (1.0 - 2.0 * e).acos();
    (theta - theta.sin()) / std::f64::consts::PI
}

/// Gate S6: with the air from exactly behind, each control at each stop pushes the way thin-airfoil
/// theory says and by 2/3 to 4/3 of what it says.
#[test]
#[ignore = "the section past 90°'s gate S6: by hand, in release"]
fn gate_s6_the_controls_from_behind() {
    assert!((share_from_behind(0.26) - 0.06).abs() < 0.005 && (share_from_behind(0.38) - 0.11).abs() < 0.005);
    let h = the_harness();
    let p = with_both();
    let mut scratch = Scratch::new(&p);
    let mut forces = |commands: Commands| {
        let at = Input {
            point: [0.0; 3],
            velocity: [-25.0 * KT, 0.0, 0.0],
            rates: [0.0; 3],
            density: 1.225,
            commands,
            ground: None,
            thrust_n: 0.0,
            gradient: None,
        };
        try_evaluate_with(&p, &a_with_both(), &at, Downwash::Instant, &mut scratch).expect("it solves");
        SURFACES.map(|k| {
            let strips = p.systems[k].strips.iter().zip(&scratch.work[k].records);
            strips.map(|(s, r)| (dot(add(r.lift, r.drag), s.normal), r.onset)).collect::<Vec<_>>()
        })
    };
    let still = forces(Commands::default());
    let none = Commands::default();
    let mut failures = vec![];
    for (name, k, kind, commands) in [
        ("flaps 10°", WING, StripControl::Flaps, Commands { flaps: 1.0 / 3.0, ..none }),
        ("flaps 30°", WING, StripControl::Flaps, Commands { flaps: 1.0, ..none }),
        ("aileron +1", WING, StripControl::Aileron, Commands { aileron: 1.0, ..none }),
        ("aileron -1", WING, StripControl::Aileron, Commands { aileron: -1.0, ..none }),
        ("elevator +1", TAIL, StripControl::Elevator, Commands { elevator: 1.0, ..none }),
        ("elevator -1", TAIL, StripControl::Elevator, Commands { elevator: -1.0, ..none }),
        ("rudder +1", FIN, StripControl::Rudder, Commands { rudder: 1.0, ..none }),
        ("rudder -1", FIN, StripControl::Rudder, Commands { rudder: -1.0, ..none }),
    ] {
        let surface = h.d.surfaces.iter().find(|s| s.controls.iter().any(|c| c.control == kind));
        let of = surface.expect("its surface").controls.iter().find(|c| c.control == kind).expect("it");
        let behind = share_from_behind(of.chord_fraction);
        let moved = forces(commands);
        // The left and the right are summed apart, since the ailerons go opposite ways.
        let mut sums = [[0.0; 2]; 2];
        for (i, s) in p.systems[k].strips.iter().enumerate() {
            for &(c, share) in s.controls.iter().filter(|(c, _)| p.systems[k].controls[*c].kind == kind) {
                let delta = p.systems[k].controls[c].deflection_per_command * commands.of(kind);
                let speed = flow(s, moved[k][i].1, None).1;
                let q_area = 0.5 * 1.225 * speed * speed * s.chord * s.length;
                let half = usize::from(s.control_point[1] > 0.0);
                sums[half][0] += moved[k][i].0 - still[k][i].0;
                // The trailing edge down lifts less from behind, and the strip's normal points down.
                sums[half][1] += q_area * 2.0 * std::f64::consts::PI * behind * share * delta;
            }
        }
        for (half, [ours, theory]) in sums.into_iter().enumerate().filter(|(_, s)| s[1] != 0.0) {
            let of = ours / theory;
            println!(
                "S6, {name}, {}: {ours:+.2} N along the normal, theory {theory:+.2} N: {of:.3} of it",
                if k == FIN { "the fin" } else { ["left", "right"][half] }
            );
            if !(2.0 / 3.0..=4.0 / 3.0).contains(&of) {
                failures.push(format!("{name}: {of:.3}"));
            }
        }
    }
    assert!(failures.is_empty(), "S6 fails: {failures:?}");
}

/// Run 254: what a wind from exactly behind does to the parked airplane at each pitch, on A.
#[test]
#[ignore = "run 254, the stance in a wind from behind, a report: by hand, in release"]
fn the_stance_in_a_wind_from_behind() {
    let (h, env) = (the_harness(), at_the_ground());
    let cg = mass_properties(&h.a, FULL_FUEL).cg;
    let now = with_both();
    println!("the air's force up, N, and its pitching moment about the CG, N m, nose-up positive");
    println!("each: the stick centered | full forward | full back");
    for kt in [25.0, 40.0] {
        for pitch in -8..=8 {
            let pitch = f64::from(pitch);
            let still = input(&h, &env, &parked(&h, &env, pitch * DEG, 0.0, 0.0));
            let (sin, cos) = (pitch * DEG).sin_cos();
            // Level air from behind, and the way up, in the body's axes.
            let velocity = [-kt * KT * cos, 0.0, -kt * KT * sin];
            let up = [sin, 0.0, -cos];
            for (name, p, s) in [("today's", &h.p, by(A)), ("both", &now, a_with_both())] {
                let mut scratch = Scratch::new(p);
                let line = [0.0, -1.0, 1.0].map(|elevator| {
                    let commands = Commands { elevator, ..Commands::default() };
                    let at = Input {
                        point: [0.0; 3],
                        velocity,
                        rates: [0.0; 3],
                        thrust_n: 0.0,
                        commands,
                        ..still
                    };
                    let out =
                        try_evaluate_with(p, &s, &at, Downwash::Instant, &mut scratch).expect("it solves");
                    let moment = sub(out.moment, cross(cg, out.force));
                    format!("{:+7.0} {:+7.0}", dot(out.force, up), moment[1])
                });
                println!("{kt} kt, pitch {pitch:+}°, {name:7}: {}", line.join(" | "));
            }
        }
    }
}
