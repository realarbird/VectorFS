//! The LOW SPD sign in flight (docs/design/m8-autopilot-guard-sign.md), by its gates' numbers.

use vfs_core::math::{dot, rotate, unrotate};
use vfs_core::types::SimulationState;
use vfs_sim::aerodynamics::wind_at;

use super::*;

mod speed_held;

const FT_MIN: f64 = FOOT / 60.0;

/// On ALT with the airspeed not held, `msl` metres over the sea at `kt`, over ground at the sea's level.
fn level(model: Model, msl: f64, kt: f64, air: Weather) -> Flown {
    let at = from((40.0 * DEG, -100.0 * DEG), 0.0, 0.0, 0.0);
    let mut f = Flown::new(model, (at, 0.0), (msl, 40.0, kt), air, AvionicsState::default());
    f.panel.law = f.e.autopilot.law();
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

/// The flight by its own path and air, with neither the sensors nor the sign's code: the second sum of gates 1
/// and 3.
#[derive(Clone, Copy, Debug)]
struct Own {
    /// Feet under where it began, which is the altitude it holds.
    low: f64,
    /// The wing's angle of attack, degrees, and the one from which its law holds a climb back.
    angle: f64,
    from: f64,
    /// Feet a minute.
    climb: f64,
}

impl Own {
    /// Of the airplane as `s` has it, in the air of the tick that begins there, which `next` ends. The sensors
    /// at `s` read that tick's gust too.
    fn of(
        s: &SimulationState,
        next: &SimulationSnapshot,
        env: &EnvironmentSnapshot,
        began: f64,
        from: impl Fn(f64) -> f64,
    ) -> Self {
        let at = from_ecef(s.position);
        let [north, east, down] = ned_basis(at.lat, at.lon);
        let air = match next.flight_model.as_ref().and_then(|frame| frame.wind) {
            // The newer air: the weather's steady wind, and the tick's gust along the axes it began on.
            Some(tick) => {
                let (sin, cos) = (env.weather.wind_direction * DEG).sin_cos();
                let steady = scale(add(scale(north, cos), scale(east, sin)), -env.weather.wind_speed);
                let rising = scale(down, -(tick.ridge_updraft_mps + tick.thermal_updraft_mps));
                add(add(steady, rising), rotate(s.attitude, tick.linear_gust_body_mps))
            }
            None => wind_at(env, s.time, s.position),
        };
        let through = unrotate(s.attitude, sub(s.velocity, air));
        let angle = through[2].atan2(through[0]) / DEG;
        Self {
            low: (began - at.altitude) / FOOT,
            angle,
            from: from(angle),
            climb: -dot(s.velocity, down) / FT_MIN,
        }
    }

    /// Whether the wing holds a climb back that isn't there: the first line of the rule's table on ALT.
    fn held_back(self) -> bool {
        self.low > 50.0 && self.angle > self.from && self.climb < 100.0
    }

    /// Gate 1's cause.
    fn cause(self) -> bool {
        self.low.abs() > 200.0 || self.held_back()
    }

    /// Whether a line of the rule's table is so, for gate 3.
    fn line(self) -> bool {
        self.held_back() || self.low.abs() > 200.0 && self.climb * self.low.signum() < 100.0
    }
}

/// The angle, degrees, from which `law` holds a tenth of a climb back: 2.7° under the one it keeps to. For the
/// third that's the angle the wing would have at 60 kt with the load it carries, or 10° if that's less. The
/// wing lifts nothing at -3.46°, and 8.25° lower with full flaps.
fn held_back_from(law: Law, angle: f64, kt: f64, flaps: f64) -> f64 {
    let none = -3.46 - 8.25 * flaps;
    let at_60 = none + (angle - none) * (kt / 60.0).powi(2);
    if law == Law::SlowestSpeed { at_60.min(10.0) - 2.7 } else { 7.3 }
}

/// Flies a frame: the airplane at its beginning, which the sign looks at then, and whether that lights it.
fn seen(f: &mut Flown, began: f64) -> (Own, bool) {
    let ticks = f.begin();
    let (lit, s) = (lit(f), f.shown.state.clone());
    let (law, kt, flaps) = (f.e.autopilot.law(), f.shown.sensors.ias / KNOT, f.shown.sensors.flaps);
    f.step(1);
    let own = Own::of(&s, &f.shown, &f.e.environment, began, |angle| held_back_from(law, angle, kt, flaps));
    f.step(ticks - 1);
    (own, lit)
}

/// Where it is over the Earth, metres.
fn height(f: &Flown) -> f64 {
    from_ecef(f.shown.state.position).altitude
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

/// Seconds lit in `minutes`, and of those the seconds with no cause at the look or in the 2 s before it, by the
/// flight's own path and air. Also how far that sum is from the sensors with the autopilot on: feet at most, and
/// degrees at most and by the root of their mean square.
fn with_no_cause(f: &mut Flown, minutes: f64) -> (f64, f64, [f64; 3]) {
    let began = height(f);
    let (mut seconds, mut none, mut apart) = (0.0, 0.0, [0.0_f64; 3]);
    let (mut caused, mut squares, mut looks) = (f64::NEG_INFINITY, 0.0, 0.0);
    for _ in 0..frames(minutes) {
        let (now, sensed, high, on) =
            (f.shown.state.time, f.shown.sensors.alpha / DEG, over(f), f.shown.autopilot.enabled);
        let (own, lit) = seen(f, began);
        if own.cause() {
            caused = now;
        }
        if on {
            let off = (own.angle - sensed).abs();
            (apart[0], apart[1]) = (apart[0].max((own.low + high).abs()), apart[1].max(off));
            (squares, looks) = (squares + off * off, looks + 1.0);
        }
        if lit {
            seconds += 1.0 / 60.0;
            if now - caused > 2.0 {
                none += 1.0 / 60.0;
                println!("no cause at {now:.2} s: {own:?}, {:.2} s after the last", now - caused);
            }
        }
    }
    apart[2] = (squares / looks).sqrt();
    (seconds, none, apart)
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
        let (seconds, none, apart) = with_no_cause(&mut f, minutes);
        let [feet, most, rms] = apart;
        println!(
            "{}: the second sum is within {feet:.4} ft and {most:.4}° of the sensors, {rms:.4}° rms",
            named(c)
        );
        // The one flight that doesn't hold its altitude (the note's ruling of 27 December).
        let sinks = c.model == Model::M7GroundWind && c.kt == 90.0 && !c.held && c.wind.0 > 0.0;
        vec![
            ("lit, s", seconds, if sinks { 60.0 * minutes } else { 0.0 }),
            ("of it with no cause, s", none, 0.0),
            ("the second sum off the sensors, °", most, 0.005),
        ]
    });
}

#[test]
fn gate_1_it_s_never_lit_without_cause() {
    gate_1(&[Model::Systems], 1.0);
}

#[test]
#[ignore = "slow, 16 flights of 10 minutes"]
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
            if s.alpha / DEG > held_back_from(f.panel.law, s.alpha / DEG, s.ias / KNOT, s.flaps) {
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
            "{model:?}: lit {after:.2} s after the law's angle, {changes} changes in the next minute; then {:.1} kt, {:.1}°, \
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
    f.panel.law = Law::KeptAngle;
    assert_eq!(lights(&mut f, 1.0), 0.0);
    f.panel.law = Law::NEWEST;
    assert!(lights(&mut f, 0.2) > 0.0 && lit(&f));
    f.e.ap.throttle_hold = true;
    f.frame();
    f.frame();
    assert!(!lit(&f));
    // With the airspeed held it's about the third law alone, which it has a file of its own for.
    f.panel.law = Law::FollowedAngle;
    assert_eq!(lights(&mut f, 0.2), 0.0);
    f.panel.law = Law::NEWEST;
    f.e.ap.throttle_hold = false;
    assert!(lights(&mut f, 0.2) > 0.0 && lit(&f));
    f.e.ap.enabled = false;
    f.frame();
    f.frame();
    assert!(!lit(&f));
}

/// `level` with `fuel` kg aboard and `payload` kg of people and bags.
fn light(model: Model, msl: f64, kt: f64, (fuel, payload): (f64, f64)) -> Flown {
    let mut f = level(model, msl, kt, Weather::default());
    let at = from_ecef(f.shown.state.position);
    let start = InitialCondition {
        lat: at.lat,
        lon: at.lon,
        altitude_msl: msl,
        heading: f.shown.sensors.heading * DEG,
        airspeed: kt * KNOT,
        fuel: Some(fuel),
        ..InitialCondition::default()
    };
    let (ap, env) = (f.e.ap, f.e.environment.clone());
    let env = EnvironmentSnapshot { terrain: Arc::new(AnalyticTerrain::new(at.lat, at.lon, 0.0)), ..env };
    f.aircraft.payload_mass = payload;
    f.e =
        SimulationEngine::new_with_systems(env, &start, f.aircraft.clone(), SystemsInitialCondition::Running)
            .unwrap();
    f.e.set_autopilot_law(Law::NEWEST).unwrap();
    f.e.paused = false;
    f.shown = f.e.snapshot().unwrap();
    let s = &f.shown.sensors;
    f.e.ap = AutopilotCommand { heading: s.heading, altitude: s.altitude_indicated, airspeed: s.ias, ..ap };
    f.shown = f.e.snapshot().unwrap();
    f.overlay = (f.shown.autopilot, 0);
    f
}

/// Idle on ALT until it's 500 ft low, then full throttle until it's back. It goes out once neither line of the
/// table is so, by the flight's own path and air, and doesn't come on again (the note's rulings of 27
/// December). `Err` says where the autopilot let go.
fn idle_and_back(mut f: Flown, name: &str) -> Result<Vec<Read>, String> {
    let began = height(&f);
    f.e.controls.throttle = 0.0;
    let (mut on, mut out, mut again) = (None, None, 0);
    // The last moment that a line of the table was so.
    let mut line = 0.0;
    loop {
        let now = f.shown.state.time;
        let (own, lit) = seen(&mut f, began);
        let kt = f.shown.sensors.ias / KNOT;
        if !f.e.ap.enabled {
            let kind = if on.is_some() { "after" } else { "before" };
            return Err(format!(
                "{name}: the autopilot lets go at {now:.1} s, {kind} the sign, {:.0} ft low at {kt:.1} kt and \
                 {:.1}°, the stall reading {:.2}",
                own.low, own.angle, f.shown.sensors.stall
            ));
        }
        if own.low >= 500.0 {
            f.e.controls.throttle = 1.0;
        }
        let back = f.e.controls.throttle > 0.0;
        match (lit, on, out) {
            (true, None, _) => {
                println!("{name}: lit {:.0} ft low at {:.1}° and {kt:.1} kt, {now:.1} s", own.low, own.angle);
                on = Some(own.low);
            }
            (false, Some(_), None) => {
                println!(
                    "{name}: out {:.1} s after the last line, {now:.1} s: {own:.1?}, {kt:.1} kt",
                    now - line
                );
                assert!(back && !own.line());
                out = Some(now - line);
            }
            (true, _, Some(_)) => again += 1,
            _ => {}
        }
        if out.is_none() && own.line() {
            line = now;
        }
        if back && own.low <= 200.0 {
            println!("{name}: within 200 ft at {now:.1} s, lit again for {:.1} s", f64::from(again) / 60.0);
            break;
        }
        assert!(now < 900.0 && own.low < 1_500.0);
    }
    Ok(vec![
        ("lit at, ft low", on.unwrap(), 300.0),
        ("out after the last line, s", out.unwrap_or(f64::NAN), 5.0),
        ("lit again, s", f64::from(again) / 60.0, 0.0),
    ])
}

/// How high, and the fuel and the payload, kg: `None` for full weight.
type Back = (Model, f64, Option<(f64, f64)>);

fn gate_3(cases: &[Back]) {
    let named = |(model, ft, weight): Back| format!("{model:?} from {ft} ft, {weight:?}");
    judged(cases, named, |case| {
        let (model, ft, weight) = case;
        let f = match weight {
            Some(weight) => light(model, ft * FOOT, 90.0, weight),
            None => level(model, ft * FOOT, 90.0, Weather::default()),
        };
        idle_and_back(f, &named(case)).unwrap()
    });
}

#[test]
fn gate_3_it_s_lit_at_idle_until_power_has_it_climbing_back() {
    gate_3(&MODELS.map(|model| (model, 3_000.0, None)));
}

/// And on the second law, which a flight that goes on from a replay may be on.
#[test]
fn gate_3_on_the_second_law_it_s_lit_as_before() {
    let mut f = level(Model::Systems, 3_000.0 * FOOT, 90.0, Weather::default());
    f.e.set_autopilot_law(Law::FollowedAngle).unwrap();
    f.panel.law = Law::FollowedAngle;
    let reads = idle_and_back(f, "on the second law").unwrap();
    assert!(reads.iter().all(|(_, value, most)| value <= most), "{reads:?}");
}

/// A tenth of the fuel is the lightest that a player's airplane gets: the payload is as it is.
const LIGHTEST: (f64, f64) = (14.4, 251.0);

#[test]
#[ignore = "slow, 6 flights"]
fn gate_3_the_same_where_the_rule_wasn_t_chosen() {
    let fresh = [(4_500.0, None), (7_500.0, None), (3_000.0, Some(LIGHTEST))];
    let all: Vec<_> =
        MODELS.iter().flat_map(|&model| fresh.map(|(ft, weight)| (model, ft, weight))).collect();
    gate_3(&all);
}

/// Not judged: a fifth under full weight.
#[test]
#[ignore = "not a gate"]
fn gate_3_lighter_than_a_player_s_airplane_gets() {
    for model in MODELS {
        let f = light(model, 3_000.0 * FOOT, 90.0, (87.0, 77.0));
        println!("{:?}", idle_and_back(f, &format!("{model:?} at 926 kg")));
    }
}

/// 300 ft low at 90 kt with the throttle closed: it climbs back on its speed alone until the wing holds it.
#[test]
fn gate_3b_it_s_lit_once_the_speed_that_brings_it_back_is_gone() {
    for model in MODELS {
        let mut f = level(model, 2_000.0 * FOOT, 90.0, Weather::default());
        f.e.ap.altitude += 300.0 * FOOT;
        f.shown = f.e.snapshot().unwrap();
        f.e.controls.throttle = 0.0;
        let began = height(&f) + 300.0 * FOOT;
        let (mut first, mut highest) = (None, f64::INFINITY);
        loop {
            let now = f.shown.state.time;
            let (own, lit) = seen(&mut f, began);
            highest = highest.min(own.low);
            if own.angle > own.from && own.climb < 100.0 {
                first.get_or_insert(now);
            }
            if lit {
                let after = now - first.unwrap_or(f64::NAN);
                let under = own.low - highest;
                println!(
                    "{model:?}: lit at {now:.2} s, {after:.2} s after the first moment, {under:.1} ft under its \
                     highest point: {own:.1?}, {:.1} kt",
                    f.shown.sensors.ias / KNOT
                );
                assert!(after <= 3.0 && under < 50.0);
                break;
            }
            assert!(now < 120.0);
        }
    }
}

/// Only APR has the help about the slope, and only on the law that gives it up.
#[test]
fn only_the_third_law_s_approach_says_that_it_goes_below_the_slope() {
    use crate::low_speed::help;
    let laws = [Law::KeptAngle, Law::FollowedAngle, Law::SlowestSpeed];
    assert_eq!(laws.map(|law| help(Mode::Approach, law).is_some()), [false, false, true]);
    assert_eq!(laws.map(|law| help(Mode::Nav, law)), [None; 3]);
}

/// On the slope, the throttle closed 1,000 ft over the runway.
#[test]
fn gate_4_it_s_lit_as_it_sinks_under_the_slope() {
    let aid = twenty()[0];
    let ground = aid.slope.as_ref().unwrap().0.elevation;
    for model in MODELS {
        let mut f = to_land(model, aid, (6.0 * NM, 0.0), (1_600.0 * FOOT, 0.0, 90.0), Weather::default());
        f.panel.law = Law::NEWEST;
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
    let looks = |law: Law, low: f64, climb: f64, alpha: f64, (kt, flaps): (f64, f64)| {
        let mut snapshot = f.shown.clone();
        snapshot.autopilot = f.e.ap;
        let mut sign = LowSpeed::default();
        sign.look(&snapshot, law);
        let s = &mut snapshot.sensors;
        s.altitude_indicated = f.e.ap.altitude - low * FOOT;
        (s.vertical_speed, s.alpha) = (climb * FT_MIN, alpha * DEG);
        (s.ias, s.flaps) = (kt * KNOT, flaps);
        let looks = (1..1_800).find(|_| {
            snapshot.sensors.time += 1.0 / 60.0;
            sign.look(&snapshot, law);
            sign.lit()
        });
        looks.map(|looks| (f64::from(looks) / 60.0).round())
    };
    // At 90 kt, flaps up, both laws keep to 10°.
    let after = |low, climb, alpha| {
        let [second, third] =
            [Law::FollowedAngle, Law::SlowestSpeed].map(|law| looks(law, low, climb, alpha, (90.0, 0.0)));
        assert_eq!(second, third);
        third
    };
    // Off its altitude and not coming back.
    for (low, climb) in [(300.0, -50.0), (300.0, 50.0), (-300.0, 50.0), (-300.0, -50.0)] {
        assert_eq!(after(low, climb, 3.0), Some(10.0), "{low} ft low, {climb} ft/min");
    }
    for (low, climb) in [(300.0, 200.0), (-300.0, -200.0), (150.0, -50.0), (-150.0, 50.0)] {
        assert_eq!(after(low, climb, 3.0), None, "{low} ft low, {climb} ft/min");
    }
    // Held back, and not coming back.
    assert_eq!(after(100.0, 50.0, 8.0), Some(2.0));
    assert_eq!(after(100.0, 50.0, 7.0), None);
    assert_eq!(after(100.0, 200.0, 8.0), None);
    assert_eq!(after(-100.0, 50.0, 8.0), None);
    // The third keeps to 60 kt too, so near that it's held back at a smaller angle, most of all with the flaps out.
    for (alpha, kt, flaps, third) in [
        (2.0, 62.0, 1.0, Some(2.0)),
        (6.0, 62.0, 0.0, Some(2.0)),
        (2.0, 70.0, 1.0, None),
        (6.0, 70.0, 0.0, None),
    ] {
        assert_eq!(looks(Law::SlowestSpeed, 100.0, 50.0, alpha, (kt, flaps)), third, "{alpha}° at {kt} kt");
        assert_eq!(looks(Law::FollowedAngle, 100.0, 50.0, alpha, (kt, flaps)), None);
    }
}
