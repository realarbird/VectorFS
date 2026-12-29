// A scratch test, added for one run to the end of crates/vfs-app/src/panel/coupled/low_speed/speed_held.rs. Its
// output is approach-game.txt.
/// An approach at 65 kt with full flaps by the game's own radios and APR: a minute of still air, then light
/// turbulence, and SPD off with the throttle at `hand` once APR has the slope.
#[test]
fn scratch_approaches_in_the_game() {
    let aid = twenty()[0];
    let ground = aid.slope.as_ref().unwrap().0.elevation;
    let mut cases = vec![];
    for law in [Law::FollowedAngle, Law::SlowestSpeed] {
        for hand in [0.0, 0.1, 0.2] {
            for load in [FULL, LIGHTER] {
                cases.push((law, hand, load));
            }
        }
    }
    let told = in_order(cases.len(), |i| {
        let (law, hand, load) = cases[i];
        let out = 5.0 * NM + 60.0 * 65.0 * KNOT;
        let start = 5.0 * NM * (aid.slope.as_ref().unwrap().1).tan() - 60.0;
        let mut f = to_land(Model::Systems, aid, (out, 0.0), (start, 0.0, 65.0), Weather::default());
        f.e.set_autopilot_law(law).unwrap();
        f.panel.law = law;
        f.e.aircraft.payload_mass = load;
        f.e.controls.flaps = 1.0;
        f.press(Mode::Approach);
        let mut out = vec![format!("GAME {law:?}, throttle {hand}, {:.0} kg", 1_157.0 - FULL + load)];
        let (mut was, mut joined, mut slowest) = (String::new(), None, f64::MAX);
        for frame in 0..60_000_u32 {
            let at = f64::from(frame) / 60.0;
            if frame == 3_600 {
                f.e.environment.weather.turbulence = LIGHT;
            }
            f.frame();
            if joined.is_none() && f.sloped() {
                joined = Some(at);
                f.e.ap.throttle_hold = false;
                f.e.controls.throttle = hand;
            }
            let s = &f.shown.sensors;
            if joined.is_some() {
                slowest = slowest.min(s.ias / KNOT);
            }
            let ap = &f.e.ap;
            let now = format!(
                "AP {}, {}, LOW SPD {}, APR says \"{}\"",
                if ap.enabled { "on" } else { "off" },
                match (ap.guide.map(|guide| guide.slope.is_some()), ap.vertical_mode) {
                    (Some(true), _) => "on the slope".to_owned(),
                    (Some(false), mode) => format!("on the course, {mode:?}"),
                    (None, VerticalMode::VerticalSpeed) => format!("no line, VS {:.0} ft/min", ap.vertical_speed / FT_MIN),
                    (None, mode) => format!("no line, {mode:?}"),
                },
                if lit(&f) { "lit" } else { "out" },
                f.panel.courses.says(Mode::Approach, ap),
            );
            let over = (s.msl - ground) / FOOT;
            if now != was {
                out.push(format!(
                    "GAME   {at:.1} s: {now}; {over:.0} ft over the runway, {:.1} kt, {:.0} ft/min, needle {:?}, {:.1} NM short",
                    s.ias / KNOT, s.vertical_speed / FT_MIN, f.needles().1.map(|dots| (dots * 100.0).round() / 100.0), short_of(aid, &f) / NM
                ));
                was = now;
            }
            if !f.e.ap.enabled || over < 50.0 {
                break;
            }
        }
        out.push(format!("GAME   slowest on the slope and after {slowest:.1} kt, joined at {:.1} s", joined.unwrap_or(f64::NAN)));
        out.join("\n")
    });
    told.iter().for_each(|told| println!("{told}"));
}
