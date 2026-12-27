//! The LOW SPD sign in flight (docs/design/m8-autopilot-guard-sign.md), by its gates' numbers.

use super::*;

const FT_MIN: f64 = FOOT / 60.0;

/// On ALT with the airspeed not held, `msl` metres over the sea at `kt`, over ground at the sea's level.
fn level(model: Model, msl: f64, kt: f64, air: Weather) -> Flown {
    let at = from((40.0 * DEG, -100.0 * DEG), 0.0, 0.0, 0.0);
    let mut f = Flown::new(model, (at, 0.0), (msl, 40.0, kt), air, AvionicsState::default());
    f.panel.guarded = true;
    f.e.ap.throttle_hold = false;
    f
}

/// How high it is over the altitude it holds, feet.
fn over(f: &Flown) -> f64 {
    (f.shown.sensors.altitude_indicated - f.e.ap.altitude) / FOOT
}

fn lit(f: &Flown) -> bool {
    f.panel.signals(&f.shown, &f.avionics).low_speed
}

/// Frames in `minutes` of flight.
fn frames(minutes: f64) -> usize {
    (minutes * 60.0 * 60.0) as usize
}

/// Seconds lit in `minutes`.
fn lights(f: &mut Flown, minutes: f64) -> f64 {
    (0..frames(minutes))
        .map(|_| {
            f64::from(u8::from({
                f.frame();
                lit(f)
            })) / 60.0
        })
        .sum()
}

#[derive(Clone, Copy)]
struct Level {
    model: Model,
    kt: f64,
    held: bool,
    wind: (f64, f64),
}

fn gate_1(models: &[Model], minutes: f64) {
    let mut all = vec![];
    for &model in models {
        for kt in [90.0, 110.0] {
            for held in [false, true] {
                all.extend([(0.0, 0.0), (20.0, 8.0)].map(|wind| Level { model, kt, held, wind }));
            }
        }
    }
    let named = |c: Level| format!("{:?} at {} kt, SPD {}, {:?}", c.model, c.kt, c.held, c.wind);
    judged(&all, named, |c| {
        let mut f = level(c.model, 2_000.0 * FOOT, c.kt, weather(130.0, c.wind.0, c.wind.1));
        f.e.ap.throttle_hold = c.held;
        vec![("lit, s", lights(&mut f, minutes), 0.0)]
    });
}

#[test]
fn gate_1_it_s_never_lit_without_cause() {
    gate_1(&[Model::Systems], 1.0);
}

#[test]
#[ignore = "slow, 16 flights of 10 minutes; one is known to light it, with cause (the note's As run)"]
fn gate_1_it_s_never_lit_without_cause_in_ten_minutes() {
    gate_1(&MODELS, 10.0);
}

/// 500 ft a minute from 90 kt at full throttle, low down.
#[test]
fn gate_1_it_s_never_lit_in_a_climb_that_the_power_gives() {
    for model in MODELS {
        let mut f = level(model, 500.0 * FOOT, 90.0, Weather::default());
        f.e.controls.throttle = 1.0;
        (f.e.ap.vertical_mode, f.e.ap.vertical_speed) = (VerticalMode::VerticalSpeed, 500.0 * FT_MIN);
        let seconds = lights(&mut f, 3.0);
        let s = &f.shown.sensors;
        println!("{model:?}: {:.0} ft/min at {:.1} kt", s.vertical_speed / FT_MIN, s.ias / KNOT);
        assert!(s.vertical_speed > 450.0 * FT_MIN);
        assert_eq!(seconds, 0.0);
    }
}

/// Slow enough for the wing's angle to be over the sign's, but on the altitude, or coming down as asked.
#[test]
fn gate_1_it_s_never_lit_slow_where_no_climb_is_wanted() {
    for model in MODELS {
        for down in [0.0, -300.0] {
            let mut f = level(model, 3_000.0 * FOOT, 65.0, Weather::default());
            if down != 0.0 {
                (f.e.ap.vertical_mode, f.e.ap.vertical_speed) = (VerticalMode::VerticalSpeed, down * FT_MIN);
            }
            let (mut seconds, mut over_the_angle) = (0.0, 0.0);
            for _ in 0..frames(2.0) {
                // The pilot's own hand keeps it at 65 kt.
                let fast = f.shown.sensors.ias / KNOT - 65.0;
                f.e.controls.throttle = (f.e.controls.throttle - fast * 0.001).clamp(0.0, 1.0);
                f.frame();
                seconds += f64::from(u8::from(lit(&f))) / 60.0;
                over_the_angle += f64::from(u8::from(f.shown.sensors.alpha > 7.3 * DEG)) / 60.0;
            }
            let s = &f.shown.sensors;
            println!(
                "{model:?} asked for {down:.0} ft/min: {:.0} ft/min at {:.1} kt, over 7.3° for {over_the_angle:.0} s",
                s.vertical_speed / FT_MIN,
                s.ias / KNOT
            );
            assert!(over_the_angle > 60.0);
            assert_eq!(seconds, 0.0);
        }
    }
}

/// VS 1,500 ft a minute from 90 kt at 8,000 ft, full throttle. The simulation takes 984 of it.
fn too_much(model: Model) -> Flown {
    let mut f = level(model, 8_000.0 * FOOT, 90.0, Weather::default());
    f.e.controls.throttle = 1.0;
    (f.e.ap.vertical_mode, f.e.ap.vertical_speed) = (VerticalMode::VerticalSpeed, 1_500.0 * FT_MIN);
    f
}

#[test]
fn gate_2_it_s_lit_in_a_climb_that_the_power_can_t_give() {
    for model in MODELS {
        let mut f = too_much(model);
        let mut passed = None;
        while !lit(&f) {
            f.frame();
            let s = &f.shown.sensors;
            if s.alpha > 7.3 * DEG {
                passed.get_or_insert(s.time);
            }
            assert!(s.time < 120.0);
        }
        let after = f.shown.sensors.time - passed.unwrap();
        let (mut changes, mut was) = (0, true);
        for _ in 0..frames(1.0) {
            f.frame();
            changes += usize::from(lit(&f) != was);
            was = lit(&f);
        }
        let s = &f.shown.sensors;
        println!(
            "{model:?}: lit {after:.2} s after 7.3°, {changes} changes in the next minute; then {:.1} kt, {:.1}°, \
             {:.0} ft/min",
            s.ias / KNOT,
            s.alpha / DEG,
            s.vertical_speed / FT_MIN
        );
        assert!(after <= 3.0 && changes <= 1);
    }
}

/// The autopilot off, or the older altitude hold, or the airspeed held: the same climb lights nothing.
#[test]
fn gate_1_it_s_only_for_the_guard() {
    let mut f = too_much(Model::Systems);
    f.panel.guarded = false;
    assert_eq!(lights(&mut f, 1.0), 0.0);
    f.panel.guarded = true;
    assert!(lights(&mut f, 0.2) > 0.0 && lit(&f));
    f.e.ap.throttle_hold = true;
    f.frame();
    f.frame();
    assert!(!lit(&f));
    f.e.ap.throttle_hold = false;
    assert!(lights(&mut f, 0.2) > 0.0 && lit(&f));
    f.e.ap.enabled = false;
    f.frame();
    f.frame();
    assert!(!lit(&f));
}

/// Idle on ALT until it's 500 ft low, then full throttle until it's back. The gate's words keep it lit until
/// it's within 200 ft, but the rule puts it out once the airplane has its speed and climbs back (the note's
/// As run).
#[test]
fn gate_3_it_s_lit_at_idle_until_power_brings_it_back() {
    for model in MODELS {
        let mut f = level(model, 3_000.0 * FOOT, 90.0, Weather::default());
        f.e.controls.throttle = 0.0;
        while !lit(&f) {
            f.frame();
            assert!(over(&f) > -1_000.0);
        }
        let s = &f.shown.sensors;
        println!("{model:?}: lit {:.0} ft low, {:.1} kt, after {:.0} s", -over(&f), s.ias / KNOT, s.time);
        let first = -over(&f);
        while over(&f) > -500.0 {
            f.frame();
            assert!(lit(&f));
        }
        f.e.controls.throttle = 1.0;
        // Where it goes out on the way back, and how long after it's within 200 ft.
        let (mut out, mut within) = (None, None);
        for _ in 0..frames(5.0) {
            f.frame();
            let now = f.shown.sensors.time;
            if over(&f) > -200.0 {
                within.get_or_insert(now);
            }
            if !lit(&f) {
                let s = &f.shown.sensors;
                out.get_or_insert((now, -over(&f), s.ias / KNOT, s.vertical_speed / FT_MIN, s.alpha / DEG));
            }
        }
        println!("{model:?}: within 200 ft at {within:?} s, out at {out:?} (s, ft low, kt, ft/min, °)");
        let ((out, _, _, climb, alpha), within) = (out.unwrap(), within.unwrap());
        assert!(first <= 300.0, "lit {first:.0} ft low");
        assert!(out - within <= 5.0 && climb > 100.0 && alpha < 7.3);
    }
}

/// On the slope, the throttle closed 1,000 ft over the runway.
#[test]
fn gate_4_it_s_lit_as_it_sinks_under_the_slope() {
    let aid = twenty()[0];
    let ground = aid.slope.as_ref().unwrap().0.elevation;
    for model in MODELS {
        let mut f = to_land(model, aid, (6.0 * NM, 0.0), (1_600.0 * FOOT, 0.0, 90.0), Weather::default());
        f.panel.guarded = true;
        f.press(Mode::Approach);
        while !f.sloped() || f.shown.sensors.msl - ground > 1_000.0 * FOOT {
            f.frame();
            assert!(!lit(&f));
        }
        f.e.ap.throttle_hold = false;
        f.e.controls.throttle = 0.0;
        while !lit(&f) {
            f.frame();
            assert!(f.e.ap.enabled);
        }
        let ((_, slope), s) = (f.needles(), &f.shown.sensors);
        println!(
            "{model:?}: lit {:.2} dots off the slope, {:.0} ft over the runway, {:.1} kt",
            slope.unwrap(),
            (s.msl - ground) / FOOT,
            s.ias / KNOT
        );
        assert!(slope.unwrap().abs() < 1.0);
    }
}

/// The rule's table, a line at a time, by a snapshot made up for it: feet low, ft/min and degrees of angle.
#[test]
fn it_goes_by_the_altitude_and_by_the_wing_s_angle() {
    let f = level(Model::Systems, 3_000.0 * FOOT, 90.0, Weather::default());
    let after = |low: f64, climb: f64, alpha: f64| {
        let mut snapshot = f.shown.clone();
        snapshot.autopilot = f.e.ap;
        let mut sign = LowSpeed::default();
        sign.look(&snapshot, true);
        let s = &mut snapshot.sensors;
        s.altitude_indicated = f.e.ap.altitude - low * FOOT;
        (s.vertical_speed, s.alpha) = (climb * FT_MIN, alpha * DEG);
        let looks = (1..1_800).find(|_| {
            snapshot.sensors.time += 1.0 / 60.0;
            sign.look(&snapshot, true);
            sign.lit()
        });
        looks.map(|looks| (f64::from(looks) / 60.0).round())
    };
    // Off its altitude and not coming back.
    for (low, climb) in [(300.0, -50.0), (300.0, 50.0), (-300.0, 50.0), (-300.0, -50.0)] {
        assert_eq!(after(low, climb, 3.0), Some(10.0), "{low} ft low, {climb} ft/min");
    }
    for (low, climb) in [(300.0, 200.0), (-300.0, -200.0), (150.0, -50.0), (-150.0, 50.0)] {
        assert_eq!(after(low, climb, 3.0), None, "{low} ft low, {climb} ft/min");
    }
    // Held back.
    assert_eq!(after(100.0, 200.0, 8.0), Some(2.0));
    assert_eq!(after(100.0, 200.0, 7.0), None);
    assert_eq!(after(-100.0, -200.0, 8.0), None);
}
