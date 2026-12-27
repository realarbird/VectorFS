//! The let-go that outlives the slope (docs/design/m8-autopilot-nav-approach.md, "Added on 26 December"),
//! by its gates' numbers.

use super::*;

const GATES: [fn(Model); 8] = [
    it_lets_go_with_too_little_power,
    it_lets_go_with_the_radio_tuned_away,
    a_mode_pressed_ends_it_and_nothing_else_does,
    it_ends_once_climbed_back_over_1_000_ft,
    it_ends_with_the_autopilot_off,
    vs_by_itself_and_nav_are_as_they_were,
    a_flight_with_it_replays,
    an_approach_with_its_line_is_as_it_was,
];

/// Each on a thread of its own, and all of them to their end.
fn flown(model: Model) {
    let failed = std::thread::scope(|scope| {
        let flying: Vec<_> = GATES.iter().map(|gate| scope.spawn(move || gate(model))).collect();
        let ended: Vec<_> = flying.into_iter().map(|gate| gate.join().is_err()).collect();
        ended.iter().zip(1..).filter(|(failed, _)| **failed).map(|(_, gate)| gate).collect::<Vec<u8>>()
    });
    assert!(failed.is_empty(), "gates {failed:?}");
}

#[test]
fn the_let_go_s_gates() {
    flown(Model::Systems);
}

#[test]
#[ignore = "slow; NAV and APR aren't offered on this model yet"]
fn the_let_go_s_gates_on_the_m7_model() {
    flown(Model::M7GroundWind);
}

/// Feet over the runway that `f` is approaching.
pub fn height(f: &Flown) -> f64 {
    (f.shown.sensors.msl - twenty()[0].slope.as_ref().unwrap().0.elevation) / FOOT
}

/// On the course at 90 kt, just under the slope.
pub fn start(model: Model) -> Flown {
    to_land(model, twenty()[0], (3.6 * NM, 0.0), (1_050.0 * FOOT, 0.0, 90.0), Weather::default())
}

/// Down the slope at 90 kt with APR on, to `feet` over the runway.
fn down_to(model: Model, feet: f64) -> Flown {
    let mut f = start(model);
    f.press(Mode::Approach);
    while !f.sloped() || height(&f) > feet {
        f.frame();
    }
    f
}

/// The slope lost at 600 ft, with NAV 1 tuned to where nothing is. It goes on down as it was.
fn lost(model: Model) -> Flown {
    let mut f = down_to(model, 600.0);
    f.avionics.nav1_active_khz = 117_950;
    for _ in 0..10 {
        f.frame();
    }
    assert!(f.e.ap.enabled && f.e.ap.guide.is_none() && f.e.ap.vertical_speed < -1.0, "{:?}", f.e.ap);
    f
}

/// Down to `feet`: how high the autopilot went off, if it did.
fn off_by(f: &mut Flown, feet: f64) -> Option<f64> {
    while f.e.ap.enabled {
        if height(f) <= feet {
            return None;
        }
        f.frame();
        assert!(height(f) < 1_500.0);
    }
    Some(height(f))
}

fn lets_go(f: &mut Flown) {
    let off = off_by(f, 150.0).expect("it lets go");
    assert!((off - LETS_GO_M / FOOT).abs() <= 1.0, "{off:.2} ft");
    assert_eq!(f.sent.last().unwrap().1, Press::Off);
}

fn stays_on(f: &mut Flown) {
    assert_eq!(off_by(f, 150.0), None);
}

/// Has the climb buttons ask for `feet` a minute.
pub fn climb(f: &mut Flown, feet: i32) {
    f.ask(Press::Climb(-20));
    f.ask(Press::Climb((feet + 900) / 100));
}

/// Gate 1.
fn it_lets_go_with_too_little_power(model: Model) {
    let mut f = down_to(model, 1_000.0);
    f.e.ap.throttle_hold = false;
    f.e.controls.throttle = 0.0;
    while f.sloped() {
        f.frame();
    }
    let (gone, since) = (height(&f), f.shown.sensors.time);
    lets_go(&mut f);
    let s = &f.shown.sensors;
    println!(
        "{model:?}: the line gone at {gone:.0} ft, the autopilot {:.1} s later at {:.2} ft and {:.1} kt, {:.2} \
         NM short",
        s.time - since,
        height(&f),
        s.ias / KNOT,
        short_of(twenty()[0], &f) / NM
    );
    assert!(gone > LETS_GO_M / FOOT + 1.0);
    let power = PanelPower { autopilot: true, ..Default::default() };
    f.panel.watch.look(&down_to(model, 1_000.0).shown, power, 0.0);
    f.panel.watch.look(&f.shown, power, 1.0 / 60.0);
    assert_eq!(f.panel.watch.flash(), Some(true));
}

/// Gate 2.
fn it_lets_go_with_the_radio_tuned_away(model: Model) {
    lets_go(&mut lost(model));
}

/// Gate 3.
fn a_mode_pressed_ends_it_and_nothing_else_does(model: Model) {
    for press in [Press::Heading, Press::Altitude, Press::VerticalSpeed] {
        let mut f = lost(model);
        f.ask(press);
        for _ in 0..10 {
            f.frame();
        }
        if f.e.ap.vertical_mode != VerticalMode::VerticalSpeed {
            f.ask(Press::VerticalSpeed);
        }
        climb(&mut f, -500);
        stays_on(&mut f);
    }
    for mode in [Mode::Nav, Mode::Approach] {
        let mut f = lost(model);
        f.press(mode);
        stays_on(&mut f);
    }
    for press in [Press::Airspeed, Press::Climb(1), Press::TurnBug(5.0)] {
        let mut f = lost(model);
        f.ask(press);
        lets_go(&mut f);
    }
    // On the slope, ALT and VS leave it, and HDG leaves the line too.
    for press in [Press::Heading, Press::Altitude, Press::VerticalSpeed] {
        let mut f = down_to(model, 600.0);
        f.ask(press);
        for _ in 0..10 {
            f.frame();
        }
        if f.e.ap.vertical_mode != VerticalMode::VerticalSpeed {
            f.ask(Press::VerticalSpeed);
        }
        climb(&mut f, -500);
        stays_on(&mut f);
    }
}

/// Gate 4.
fn it_ends_once_climbed_back_over_1_000_ft(model: Model) {
    for (top, ends) in [(1_050.0, true), (900.0, false)] {
        let mut f = lost(model);
        climb(&mut f, 500);
        while height(&f) < top {
            f.frame();
            assert!(f.e.ap.enabled);
        }
        climb(&mut f, -500);
        if ends { stays_on(&mut f) } else { lets_go(&mut f) }
    }
}

/// Gate 5.
fn it_ends_with_the_autopilot_off(model: Model) {
    let mut f = lost(model);
    f.ask(Press::Off);
    f.frame();
    f.frame();
    f.ask(Press::On);
    assert!(f.e.ap.enabled);
    climb(&mut f, -500);
    stays_on(&mut f);
}

/// Gate 6.
fn vs_by_itself_and_nav_are_as_they_were(model: Model) {
    for nav in [false, true] {
        let mut f = start(model);
        if nav {
            f.press(Mode::Nav);
            while f.e.ap.guide.is_none() {
                f.frame();
            }
        }
        f.ask(Press::VerticalSpeed);
        climb(&mut f, -500);
        stays_on(&mut f);
    }
}

/// Gate 7: a flight with a let-go in it, which the window asks for nothing of as it's replayed. The old
/// recordings are the corpus's.
fn a_flight_with_it_replays(model: Model) {
    let mut f = lost(model);
    lets_go(&mut f);
    for _ in 0..120 {
        f.frame();
    }
    let recording = f.e.recording().unwrap();
    let bytes = recording.to_bytes().unwrap();
    let decoded = Recording::from_bytes(&bytes, &f.aircraft).unwrap();
    assert_eq!(decoded.to_bytes().unwrap(), bytes);
    for _ in 0..2 {
        let mut again = start(model);
        again.panel.no_lines = Some("it's a replay");
        let mut session = again.e.begin_replay(decoded.clone()).unwrap();
        while !matches!(session.advance(&mut again.e, 120).unwrap(), ReplayProgress::Complete(_)) {
            again.shown = again.e.snapshot().unwrap();
            again.look(1.0);
            assert!(again.panel.presses.is_empty());
        }
        assert_eq!(format!("{:?}", again.e.state), format!("{:?}", f.e.state), "{model:?}");
        assert!(!again.e.ap.enabled);
    }
}

/// Gate 8: with the line still there, the simulation lets go and the window sends nothing.
fn an_approach_with_its_line_is_as_it_was(model: Model) {
    let mut f = down_to(model, 600.0);
    let sent = f.sent.len();
    let off = off_by(&mut f, 150.0).expect("it lets go");
    assert!((off - LETS_GO_M / FOOT).abs() <= 1.0, "{off:.2} ft");
    for _ in 0..10 {
        f.frame();
    }
    assert_eq!(f.sent.len(), sent, "{:?}", f.sent);
}
