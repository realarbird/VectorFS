//! Gate 14 (docs/design/m8-autopilot-nav-approach.md, "Added on 27 December"): what's asked for in one frame is
//! sent in the next, after its snapshot, so it shows two looks later at the soonest.

use super::let_go::{climb, height, start};
use super::*;

/// How a flight's frames go: the ticks in each, and how many ticks late what's sent takes effect.
type Pace = (f64, u32);

/// The ticks to a frame that all of it is flown at: at 0.5 there's one every other frame.
const RATES: [f64; 7] = [0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 12.0];

/// `f` at `pace`.
fn paced(mut f: Flown, pace: Pace) -> Flown {
    (f.rate, f.late) = pace;
    f
}

/// How many of `f`'s frames `seconds` take.
fn frames_in(f: &Flown, seconds: f64) -> usize {
    (seconds / PHYSICS_DT / f.rate).ceil() as usize
}

/// 4 NM out on the course at 90 kt.
fn on_the_course(pace: Pace) -> Flown {
    let how = (900.0 * FOOT, 0.0, 90.0);
    paced(to_land(Model::Systems, twenty()[0], (4.0 * NM, 0.0), how, Weather::default()), pace)
}

fn flashes(f: &Flown) -> bool {
    matches!(f.coupling(), Some(Coupling { course: Coupled::Lost { .. }, .. }))
}

/// How often it was sent a line, and how often one with a slope.
fn lines(f: &Flown) -> [usize; 2] {
    let count = |sloped: bool| {
        let is = |press: &Press| matches!(press, Press::Follow(guide) if guide.slope.is_some() == sloped);
        f.sent.iter().filter(|(_, press)| is(press)).count()
    };
    [count(false), count(true)]
}

/// Whether the last look asked for the slope.
fn caught(f: &Flown) -> bool {
    f.panel.presses.iter().any(|press| matches!(press, Press::Follow(guide) if guide.slope.is_some()))
}

/// With APR on, just before the frame `offset` frames from the one that catches the slope.
fn near_the_catch(pace: Pace, offset: i32) -> Flown {
    let armed = || {
        let mut f = paced(start(Model::Systems), pace);
        f.press(Mode::Approach);
        f
    };
    let mut f = armed();
    let mut frames = 0;
    while !caught(&f) {
        assert!(height(&f) > 600.0 && frames < 120 * 120, "at {pace:?} the slope isn't caught");
        f.frame();
        frames += 1;
    }
    f = armed();
    f.frames((frames - 1 + offset) as usize);
    f
}

/// NAV joins, and stays for 20 s.
fn joins(pace: Pace) -> Vec<Read> {
    let mut f = on_the_course(pace);
    f.press(Mode::Nav);
    stays_joined(&mut f)
}

fn stays_joined(f: &mut Flown) -> Vec<Read> {
    let (mut off, mut flashed, mut on) = (0, 0, false);
    for _ in 0..frames_in(f, 20.0) {
        f.frame();
        on |= f.e.ap.guide.is_some();
        off += usize::from(on && f.e.ap.guide.is_none());
        flashed += usize::from(flashes(f));
    }
    let shown = f.coupling().map(|c| (c.approach, c.course));
    let stays = on && shown == Some((false, Coupled::On)) && f.sent.len() == 1;
    vec![
        ("not on NAV's one line at the end", f64::from(u8::from(!stays)), 0.0),
        ("frames off it since", off as f64, 0.0),
        ("frames flashing", flashed as f64, 0.0),
    ]
}

/// The same, with the flight held still for 10 s once the line is asked for.
fn joins_after_a_hold(pace: Pace) -> Vec<Read> {
    let mut f = on_the_course(pace);
    f.press(Mode::Nav);
    f.frame();
    for _ in 0..frames_in(&f, 10.0) {
        f.send_and_look(pace.0 * PHYSICS_DT);
    }
    stays_joined(&mut f)
}

/// APR takes the slope, and is still on it as APR 20 s later. `f` is about to catch it.
fn takes_the_slope(mut f: Flown) -> Vec<Read> {
    f.frames(6);
    let mut off = 0;
    for _ in 0..frames_in(&f, 20.0) {
        f.frame();
        off += usize::from(!f.sloped());
    }
    let on = Coupling { approach: true, course: Coupled::On, slope: Some(Coupled::On) };
    let as_apr = f.panel.courses.says(Mode::Approach, &f.e.ap) == "on the course and the slope";
    let stays = as_apr && f.coupling() == Some(on) && lines(&f) == [1, 1] && f.sent.len() == 2;
    vec![
        ("not on the slope as APR at the end", f64::from(u8::from(!stays)), 0.0),
        ("frames off it since", off as f64, 0.0),
    ]
}

/// Nobody looks for `seconds`, with APR on and the slope just over it.
fn after_a_gap(pace: Pace, seconds: usize) -> Flown {
    let mut f = near_the_catch(pace, 0);
    f.step(seconds * 120);
    f
}

/// It stays armed for 10 s.
fn stays_armed(mut f: Flown) -> Vec<Read> {
    let (mut sloped, over) = (0, -f.needles().1.expect("a slope"));
    for _ in 0..frames_in(&f, 10.0) {
        f.frame();
        sloped += usize::from(f.sloped());
    }
    let armed = Coupling { approach: true, course: Coupled::On, slope: Some(Coupled::Armed) };
    vec![
        ("frames on the slope", sloped as f64, 0.0),
        ("not armed at the end", f64::from(u8::from(f.coupling() != Some(armed))), 0.0),
        ("less than a dot over it after the gap", f64::from(u8::from(over < 1.0)), 0.0),
    ]
}

/// The needles flagged by a radio tuned to nothing, and on down to where it lets go. Flagged before it has come
/// down, it goes on level, so it's sent down by the climb button.
fn flagged(mut f: Flown) -> Vec<Read> {
    f.avionics.nav1_active_khz = 117_950;
    let from = f.e.ticks();
    let (mut gone, mut passed, mut off) = (None, None, None);
    while off.is_none() && height(&f) > 150.0 {
        assert!(f.e.ticks() - from < 300 * 120, "it doesn't come down");
        if gone.is_some() && f.e.ap.vertical_speed > -500.0 * FOOT / 60.0 {
            climb(&mut f, -600);
        }
        for _ in 0..f.begin() {
            f.step(1);
            let ticks = f.e.ticks();
            if f.e.ap.guide.is_none() && f.sent.iter().any(|(_, press)| *press == Press::Leave) {
                gone.get_or_insert(ticks - from);
            }
            if height(&f) <= LETS_GO_M / FOOT {
                passed.get_or_insert(ticks);
            }
            if !f.e.ap.enabled {
                off.get_or_insert(ticks);
            }
        }
    }
    let ticks = |count: Option<u32>| count.map_or(f64::NAN, f64::from);
    let late = off.zip(passed).and_then(|(off, passed)| off.checked_sub(passed));
    vec![
        ("ticks to the line gone", ticks(gone), (2.0 * f.rate).max(0.5 / PHYSICS_DT)),
        ("ticks under 200 ft with it on", ticks(late), 2.0 * f.rate + 2.0),
    ]
}

/// HDG, and 12 s more.
fn on_a_heading(mut f: Flown) -> Vec<Read> {
    f.panel.presses.push(Press::Heading);
    f.frames(frames_in(&f, 2.0));
    let mut on = 0;
    for _ in 0..frames_in(&f, 10.0) {
        on += usize::from(f.e.ap.guide.is_some());
        f.frame();
    }
    let ends = f.e.ap.enabled && f.e.ap.heading_hold && f.coupling().is_none();
    vec![
        ("frames on a line since", on as f64, 0.0),
        ("not on HDG alone at the end", f64::from(u8::from(!ends)), 0.0),
    ]
}

/// What's flown at each pace, by its name.
#[derive(Clone, Copy, Debug)]
enum Part {
    Joins,
    JoinsAfterAHold,
    TakesTheSlope,
    /// At 60 frames a second until then.
    TakesTheSlopeUnevenly,
    TakesTheSlopeAfterAShortGap,
    ArmedAfterALongGap,
    /// So many frames after the slope is caught.
    FlaggedAfter(i32),
    FlaggedAt600Feet,
    HeadingOnTheLine,
    /// So many frames after NAV is pressed.
    HeadingAfterNav(usize),
    /// So many frames after the one that catches the slope.
    HeadingAfterTheCatch(i32),
}

impl Part {
    fn flown(self, pace: Pace) -> Vec<Read> {
        let nav = |frames| {
            let mut f = on_the_course(pace);
            f.press(Mode::Nav);
            f.frames(frames);
            f
        };
        match self {
            Self::Joins => joins(pace),
            Self::JoinsAfterAHold => joins_after_a_hold(pace),
            Self::TakesTheSlope => takes_the_slope(near_the_catch(pace, 0)),
            Self::TakesTheSlopeUnevenly => takes_the_slope(paced(near_the_catch((2.0, 0), 0), pace)),
            Self::TakesTheSlopeAfterAShortGap => takes_the_slope(after_a_gap(pace, 2)),
            Self::ArmedAfterALongGap => stays_armed(after_a_gap(pace, 20)),
            Self::FlaggedAfter(frames) => flagged(near_the_catch(pace, frames + 1)),
            Self::FlaggedAt600Feet => {
                let mut f = near_the_catch(pace, 0);
                while height(&f) > 600.0 {
                    f.frame();
                }
                flagged(f)
            }
            Self::HeadingOnTheLine => on_a_heading(nav((5.0 / PHYSICS_DT / pace.0) as usize)),
            Self::HeadingAfterNav(frames) => on_a_heading(nav(frames)),
            Self::HeadingAfterTheCatch(frames) => on_a_heading(near_the_catch(pace, frames)),
        }
    }
}

fn gate_14(rates: &[f64]) {
    let mut parts = vec![Part::Joins, Part::JoinsAfterAHold, Part::TakesTheSlope];
    parts.extend([Part::TakesTheSlopeUnevenly, Part::TakesTheSlopeAfterAShortGap]);
    parts.extend([Part::ArmedAfterALongGap, Part::FlaggedAt600Feet]);
    parts.extend((0..=3).map(Part::FlaggedAfter));
    parts.push(Part::HeadingOnTheLine);
    parts.extend((1..=3).map(Part::HeadingAfterNav));
    parts.extend((-3..=3).map(Part::HeadingAfterTheCatch));
    let paces: Vec<Pace> = rates.iter().flat_map(|&rate| [(rate, 0), (rate, 1)]).collect();
    // All of it is flown, whatever fails.
    let failed: Vec<_> = (parts.iter())
        .filter(|&&part| {
            println!("{part:?}");
            let named = |(rate, late): Pace| format!("  {rate} ticks a frame, sent {late} late");
            std::panic::catch_unwind(|| judged(&paces, named, |pace| part.flown(pace))).is_err()
        })
        .collect();
    assert!(failed.is_empty(), "{failed:?}");
}

/// At 30 frames a second.
#[test]
fn gate_14_what_s_sent_shows_frames_later() {
    gate_14(&[4.0]);
}

#[test]
#[ignore = "slow; must pass before a change to NAV or APR lands"]
fn gate_14_what_s_sent_shows_frames_later_at_every_rate() {
    gate_14(&RATES);
}
