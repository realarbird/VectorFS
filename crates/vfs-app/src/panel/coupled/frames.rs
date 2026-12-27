//! Gate 14 (docs/design/m8-autopilot-nav-approach.md, "Added on 27 December"): what's asked for in one frame is
//! sent in the next, after its snapshot, so it shows two looks later at the soonest.

use super::let_go::{climb, height, start};
use super::*;

/// How a flight's frames go: the ticks in each, and how many ticks late what's sent takes effect.
type Pace = (f64, u32);

/// The ticks to a frame that all of it is flown at: at 0.5 there's one every other frame.
const RATES: [f64; 7] = [0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 12.0];
/// At 480 and 960 frames a second.
const FAST: [f64; 2] = [0.25, 0.125];

/// Each of `rates` with what's sent taking effect at once, a tick late, and a frame and a tick late.
fn paces(rates: &[f64]) -> Vec<Pace> {
    rates.iter().flat_map(|&rate| [0, 1, rate.ceil() as u32 + 1].map(|late| (rate, late))).collect()
}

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

/// Whether it has asked for the slope.
fn caught(f: &Flown) -> bool {
    let is = |(_, sent): &(u32, Sent)| matches!(sent, Sent::Press(Press::Follow(g)) if g.slope.is_some());
    lines(f)[1] > 0 || f.due.iter().any(is)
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
        f.look_and_send(pace.0 * PHYSICS_DT);
    }
    stays_joined(&mut f)
}

/// APR takes the slope, and is still on it as APR 20 s later. `f` is about to catch it.
fn takes_the_slope(mut f: Flown) -> Vec<Read> {
    f.frames(6);
    stays_on_the_slope(f)
}

fn stays_on_the_slope(mut f: Flown) -> Vec<Read> {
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

/// How far over the slope it was when that was taken, dots, with nobody looking for 20 s from there on.
fn on_it_after_a_gap(mut f: Flown) -> Vec<Read> {
    let (mut over, mut took) = (f64::NAN, f.sloped());
    if took {
        // Taken in the frames before.
        over = 0.0;
    }
    for tick in 0..20 * 120 + frames_in(&f, 1.0) {
        if tick < 20 * 120 {
            f.step(1);
        } else {
            f.frame();
        }
        if !took && f.sloped() {
            (took, over) = (true, -f.needles().1.expect("a slope"));
        }
    }
    let mut reads = stays_on_the_slope(f);
    reads.push(("dots over it when taken", over, 0.5));
    reads
}

/// The needles flagged by a radio tuned to nothing, and on down to where it lets go.
fn flagged(mut f: Flown) -> Vec<Read> {
    f.avionics.nav1_active_khz = 117_950;
    lets_go(f)
}

/// The line gone, and on down to where the autopilot lets go. Left before it has come down, it goes on level, so
/// it's sent down by the climb button.
fn lets_go(mut f: Flown) -> Vec<Read> {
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

/// On the slope at 600 ft.
fn at_600_feet(pace: Pace) -> Flown {
    let mut f = near_the_catch(pace, 0);
    while height(&f) > 600.0 {
        f.frame();
    }
    assert!(f.sloped());
    f
}

/// A replay ends there, with nobody's line behind the simulation's.
fn after_a_replay(pace: Pace) -> Vec<Read> {
    let mut f = at_600_feet(pace);
    f.panel.no_lines = Some("it's a replay");
    f.frames(frames_in(&f, 1.0));
    f.panel.no_lines = None;
    let mut looked = f.panel.courses.shown(&f.shown.autopilot);
    let mut reads = {
        f.begin();
        looked = f.coupling().or(looked);
        lets_go(f)
    };
    let flashing = matches!(looked, Some(Coupling { approach: true, .. }));
    reads.push(("not shown as APR", f64::from(u8::from(!flashing)), 0.0));
    reads
}

/// How the pilot chooses a mode: with the button before a look, or in the overlay after it.
#[derive(Clone, Copy, Debug)]
enum By {
    Button,
    Overlay,
}

/// The needles flagged at 600 ft, and `press` chosen `offset` frames from the look that finds them so. It's the
/// pilot's then: nothing switches it off at 200 ft.
fn chosen_round_the_flag(pace: Pace, press: Press, by: By, offset: i32) -> Vec<Read> {
    let mut f = at_600_feet(pace);
    for frame in -2..4 {
        if frame == 0 {
            f.avionics.nav1_active_khz = 117_950;
        }
        match by {
            By::Button if frame == offset => {
                f.panel.ask(Some(press));
                f.frame();
            }
            By::Overlay if frame == offset => f.frame_with(|ap| ap.heading_hold = true),
            _ => f.frame(),
        }
    }
    f.frames(frames_in(&f, 1.0));
    let line = f.e.ap.guide.is_some();
    while f.e.ap.enabled && height(&f) > 150.0 {
        f.frame();
        assert!(height(&f) < 700.0, "it doesn't come down");
    }
    vec![
        ("on a line a second later", f64::from(u8::from(line)), 0.0),
        ("switched off", f64::from(u8::from(!f.e.ap.enabled)), 0.0),
    ]
}

/// HDG, and 12 s more. From the look after it's chosen on, the display has a mode only while the simulation has a
/// line. With `held` the flight stands still for the first 5 s of frames.
fn on_a_heading(mut f: Flown, by: By, held: bool) -> Vec<Read> {
    match by {
        By::Button => f.panel.ask(Some(Press::Heading)),
        By::Overlay => f.frame_with(|ap| ap.heading_hold = true),
    }
    let mut stale = 0;
    for frame in 0..frames_in(&f, 7.0) {
        if held && frame < frames_in(&f, 5.0) {
            f.look_and_send(f.rate * PHYSICS_DT);
            stale += usize::from(f.shown.autopilot.guide.is_none() && f.coupling().is_some());
            continue;
        }
        let ticks = f.begin();
        stale += usize::from(f.shown.autopilot.guide.is_none() && f.coupling().is_some());
        f.step(ticks);
    }
    let mut on = 0;
    for _ in 0..frames_in(&f, 5.0) {
        on += usize::from(f.e.ap.guide.is_some());
        f.frame();
    }
    let ends = f.e.ap.enabled && f.e.ap.heading_hold && f.coupling().is_none();
    vec![
        ("frames on a line since", on as f64, 0.0),
        ("not on HDG alone at the end", f64::from(u8::from(!ends)), 0.0),
        ("frames showing a mode with no line", stale as f64, 0.0),
    ]
}

/// NAV pressed: shown from the next look on, on its line within a second, two frames and what's sent takes, and
/// there for 10 s more.
fn nav_again(mut f: Flown) -> Vec<Read> {
    f.press(Mode::Nav);
    let from = f.e.ticks();
    let most = 1.0 / PHYSICS_DT + 2.0 * f.rate + f64::from(f.late) + 2.0;
    let (mut dark, mut joined, mut off) = (0, None, 0);
    for _ in 0..frames_in(&f, 12.0) {
        let ticks = f.begin();
        dark += usize::from(f.coupling().is_none());
        for _ in 0..ticks {
            f.step(1);
            // The first line may only come now, and go again.
            if f.e.ap.guide.is_some() && lines(&f)[0] == 2 {
                joined.get_or_insert(f.e.ticks() - from);
            }
        }
        off += usize::from(joined.is_some() && f.e.ap.guide.is_none());
    }
    vec![
        ("ticks to the line", joined.map_or(f64::NAN, f64::from), most),
        ("frames off it since", off as f64, 0.0),
        ("frames with no mode shown", dark as f64, 0.0),
    ]
}

/// The airspeed drawn down by `by` over `frames`, in the overlay: what that shows in the end.
fn dragged(f: &mut Flown, frames: usize, by: f64) -> f64 {
    for _ in 0..frames {
        f.frame_with(|ap| ap.airspeed -= by / frames as f64);
    }
    f.overlay.0.airspeed
}

/// The airspeed drawn from half a second before the line or the slope is asked for to half a second after, or
/// edited once `after` frames from the one that asks.
fn an_edit_over(pace: Pace, mode: Mode, after: Option<usize>) -> Vec<Read> {
    let half = (0.5 / PHYSICS_DT / pace.0).ceil() as usize;
    let mut f = match (mode, after) {
        (Mode::Nav, _) => on_the_course(pace),
        (Mode::Approach, None) => near_the_catch(pace, -(half as i32)),
        (Mode::Approach, Some(_)) => near_the_catch(pace, 0),
    };
    if after.is_none() {
        dragged(&mut f, half, 2.5 * KNOT);
    }
    if mode == Mode::Nav {
        f.press(mode);
    }
    let shown = match after {
        None => dragged(&mut f, half, 2.5 * KNOT),
        Some(frames) => {
            f.frames(frames);
            dragged(&mut f, 1, 5.0 * KNOT)
        }
    };
    f.frames(frames_in(&f, 0.5));
    let off = (f.e.ap.airspeed - shown).abs() / KNOT;
    let mut reads = if mode == Mode::Nav { stays_joined(&mut f) } else { stays_on_the_slope(f) };
    reads.push(("off the airspeed shown, kt", off, 1e-6));
    reads
}

/// VS chosen in the overlay 3 s after the slope is taken: that's gone, and NAV stays on the line.
fn vertical_speed_in_the_overlay(pace: Pace) -> Vec<Read> {
    let mut f = near_the_catch(pace, 0);
    f.frames(frames_in(&f, 3.0));
    assert!(f.sloped());
    f.frame_with(|ap| ap.vertical_mode = VerticalMode::VerticalSpeed);
    f.frames(frames_in(&f, 1.0));
    let mut wrong = 0;
    for _ in 0..frames_in(&f, 10.0) {
        f.frame();
        let on = Some(Coupling { approach: false, course: Coupled::On, slope: None });
        let as_asked = f.e.ap.guide.is_some() && !f.sloped() && f.coupling() == on;
        wrong += usize::from(!as_asked || f.e.ap.vertical_mode != VerticalMode::VerticalSpeed);
    }
    vec![("frames not on NAV and VS", wrong as f64, 0.0)]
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
    /// Nobody looks from just before the frame so many after the one that catches it.
    ArmedAfterALongGap(i32),
    OnItAfterALongGap(i32),
    AfterAReplay,
    /// So many frames after the slope is caught.
    FlaggedAfter(i32),
    FlaggedAt600Feet,
    HeadingOnTheLine,
    /// So many frames after NAV is pressed.
    HeadingAfterNav(usize),
    /// So many frames after the one that catches the slope.
    HeadingAfterTheCatch(i32),
    /// Chosen in the overlay.
    HeadingInTheOverlay,
    VerticalSpeedInTheOverlay,
    /// As the first line is asked for.
    HeadingWhileHeld,
    /// NAV so many frames after HDG, and that one after the first line is asked for.
    NavAfterHeading(usize),
    /// On, off and on.
    NavThreeTimes,
    /// The airspeed, across what asks for the line or the slope, or once so many frames after.
    Drag(Mode),
    Edit(Mode, usize),
    /// A mode so many frames after the look that finds the needles flagged.
    HeadingRoundTheFlag(i32),
    VerticalSpeedRoundTheFlag(i32),
    OverlayRoundTheFlag(i32),
}

impl Part {
    fn flown(self, pace: Pace) -> Vec<Read> {
        let nav = |frames| {
            let mut f = on_the_course(pace);
            f.press(Mode::Nav);
            f.frames(frames);
            f
        };
        let on_it = || nav((5.0 / PHYSICS_DT / pace.0) as usize);
        match self {
            Self::Joins => joins(pace),
            Self::JoinsAfterAHold => joins_after_a_hold(pace),
            Self::TakesTheSlope => takes_the_slope(near_the_catch(pace, 0)),
            Self::TakesTheSlopeUnevenly => takes_the_slope(paced(near_the_catch((2.0, 0), 0), pace)),
            Self::TakesTheSlopeAfterAShortGap => takes_the_slope(after_a_gap(pace, 2)),
            Self::ArmedAfterALongGap(frames) => {
                let mut f = near_the_catch(pace, frames);
                f.step(20 * 120);
                stays_armed(f)
            }
            Self::OnItAfterALongGap(frames) => on_it_after_a_gap(near_the_catch(pace, frames)),
            Self::AfterAReplay => after_a_replay(pace),
            Self::FlaggedAfter(frames) => flagged(near_the_catch(pace, frames + 1)),
            Self::FlaggedAt600Feet => flagged(at_600_feet(pace)),
            Self::HeadingOnTheLine => on_a_heading(on_it(), By::Button, false),
            Self::HeadingInTheOverlay => on_a_heading(on_it(), By::Overlay, false),
            Self::VerticalSpeedInTheOverlay => vertical_speed_in_the_overlay(pace),
            Self::HeadingAfterNav(frames) => on_a_heading(nav(frames), By::Button, false),
            Self::HeadingWhileHeld => on_a_heading(nav(1), By::Button, true),
            Self::HeadingAfterTheCatch(frames) => {
                on_a_heading(near_the_catch(pace, frames), By::Button, false)
            }
            Self::NavAfterHeading(frames) => {
                let mut f = nav(1);
                f.panel.ask(Some(Press::Heading));
                f.frames(frames);
                nav_again(f)
            }
            Self::NavThreeTimes => {
                let mut f = nav(1);
                f.press(Mode::Nav);
                nav_again(f)
            }
            Self::Drag(mode) => an_edit_over(pace, mode, None),
            Self::Edit(mode, frames) => an_edit_over(pace, mode, Some(frames)),
            Self::HeadingRoundTheFlag(offset) => {
                chosen_round_the_flag(pace, Press::Heading, By::Button, offset)
            }
            Self::VerticalSpeedRoundTheFlag(offset) => {
                chosen_round_the_flag(pace, Press::VerticalSpeed, By::Button, offset)
            }
            Self::OverlayRoundTheFlag(offset) => {
                chosen_round_the_flag(pace, Press::Heading, By::Overlay, offset)
            }
        }
    }

    /// What the gate was at first, and what the second reading of it added.
    fn all() -> Vec<Self> {
        let mut parts = vec![Self::Joins, Self::JoinsAfterAHold, Self::TakesTheSlope];
        parts.extend([Self::TakesTheSlopeUnevenly, Self::TakesTheSlopeAfterAShortGap]);
        parts.extend([Self::ArmedAfterALongGap(0), Self::FlaggedAt600Feet]);
        parts.extend((0..=3).map(Self::FlaggedAfter));
        parts.push(Self::HeadingOnTheLine);
        parts.extend((1..=3).map(Self::HeadingAfterNav));
        parts.extend((-3..=3).map(Self::HeadingAfterTheCatch));
        for mode in [Mode::Nav, Mode::Approach] {
            parts.push(Self::Drag(mode));
            parts.extend((0..=2).map(|frames| Self::Edit(mode, frames)));
        }
        parts.extend([Self::HeadingInTheOverlay, Self::VerticalSpeedInTheOverlay, Self::AfterAReplay]);
        parts.extend([-2, -1].map(Self::ArmedAfterALongGap));
        parts.extend((1..=3).map(Self::OnItAfterALongGap));
        parts.extend((-1..=2).map(Self::HeadingRoundTheFlag));
        parts.extend([-1, 0].map(Self::VerticalSpeedRoundTheFlag));
        parts.extend([-1, 0].map(Self::OverlayRoundTheFlag));
        parts.push(Self::HeadingWhileHeld);
        parts.extend((1..=3).map(Self::NavAfterHeading));
        parts.push(Self::NavThreeTimes);
        parts
    }
}

fn gate_14(paces: &[Pace]) {
    // `VFS_PARTS` picks some by the start of their names.
    let picked = std::env::var("VFS_PARTS").unwrap_or_default();
    let is_picked = |part: &Part| {
        picked.is_empty() || picked.split(' ').any(|name| format!("{part:?}").starts_with(name))
    };
    // All of it is flown, whatever fails.
    let parts = Part::all().into_iter().filter(is_picked);
    let failed: Vec<_> = parts
        .filter(|&part| {
            println!("{part:?}");
            let mut paces = paces.to_vec();
            if matches!(part, Part::NavThreeTimes) {
                paces.extend(self::paces(&FAST));
            }
            let named = |(rate, late): Pace| format!("  {rate} ticks a frame, sent {late} late");
            std::panic::catch_unwind(|| judged(&paces, named, |pace| part.flown(pace))).is_err()
        })
        .collect();
    assert!(failed.is_empty(), "{failed:?}");
}

/// At 30 frames a second, a tick late.
#[test]
fn gate_14_what_s_sent_shows_frames_later() {
    gate_14(&[(4.0, 1)]);
}

#[test]
#[ignore = "slow; must pass before a change to NAV or APR lands"]
fn gate_14_what_s_sent_shows_frames_later_at_every_rate() {
    gate_14(&paces(&RATES));
}
