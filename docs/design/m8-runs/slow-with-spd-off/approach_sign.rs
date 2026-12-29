//! How approach-sign.txt was read: as approach_through.rs, with the LOW SPD sign's own code from vfs-app looking at
//! every tick. It also needs `extern crate self as vfs_sim;` in the scratch checkout's crates/vfs-sim/src/lib.rs.

#[path = "../../../vfs-app/src/low_speed.rs"]
mod sign;

/// Scratch: an approach at 65 kt with full flaps to 200 ft or to where it lets go, on one law. `calm_first`
/// is the minute of settling. `hand` is the throttle by hand with SPD off, set once it's on the slope.
fn scratch_through(load: f64, seed: u32, law: Law, calm_first: bool, hand: Option<f64>) -> String {
    let kt = 65.0;
    let ils = &TWENTY[0];
    let height = 5.0 * NM * (ils.angle * DEG).tan() - 60.0;
    let out = 5.0 * NM + if calm_first { 60.0 * kt * KNOT } else { 0.0 };
    let start = (ils.slope.1 + height, ils.course, kt);
    let weather = Weather { turbulence: if calm_first { 0.0 } else { LIGHT }, ..Weather::default() };
    let mut e = flying_loaded(Trainer, load, (ils.place(out, 0.0), ils.slope.1), start, (weather, seed));
    e.set_autopilot_law(law).unwrap();
    e.controls.flaps = 1.0;
    follow(&mut e, ils.guide(false));
    let (mut slowest, mut most, mut worked, mut first, mut on, mut last, mut joined) = (f64::MAX, f64::MIN, 0.0, None, None, None, 0.0);
    let mut dots = [0.0f64; 2];
    let (mut sign, mut lights, mut from) = (sign::LowSpeed::default(), vec![], 0.0);
    for tick in 0..(LONGEST_WAIT_S / TICK) as u32 {
        let at = f64::from(tick) * TICK;
        if calm_first && at >= 60.0 {
            e.environment.weather.turbulence = LIGHT;
        }
        let snapshot = step(&mut e);
        let s = snapshot.sensors.clone();
        let over = (s.msl - ils.slope.1) / FOOT;
        let was = sign.lit();
        sign.look(&snapshot, law);
        if sign.lit() != was {
            lights.push((sign.lit(), at, over, s.ias / KNOT, ils.needles(&s).0[1]));
        }
        if !e.ap.enabled || over < 50.0 {
            let (n, _) = ils.needles(&s);
            for (lit, when, high, kt, dots) in &lights {
                println!("SIGN {:.0} kg, {hand:?}, {law:?}: {} at {when:.1} s, {high:.0} ft over the runway, {kt:.1} kt, {dots:.2} dots under the slope, {:.0} s before the end; on the slope from {from:.1} s", 1_157.0 - FULL + load, if *lit { "lit" } else { "out" }, at - when);
            }
            return format!(
                "{}, slowest {slowest:.1} kt, most past {most:.1}°, guard at work {worked:.1} s{}, over 10 s on the slope most off course {:.2} dots and slope {:.2} (from {}), at the end {:.2} dots of slope",
                if e.ap.enabled { "came to 50 ft, still on".to_owned() } else { format!("lets go {over:.0} ft over the runway at {at:.0} s, {:.1} kt", s.ias / KNOT) },
                first.map_or(String::new(), |f: f64| format!(" (first at {f:.1}, last at {:.1})", last.unwrap_or(0.0))),
                dots[0], dots[1], on.map_or("never on it".to_owned(), |o: f64| format!("{o:.0} s")), n[1]
            );
        }
        if at > if calm_first { 60.0 } else { 0.0 } {
            slowest = slowest.min(s.ias / KNOT);
            most = most.max(past(&s) / DEG);
            if e.autopilot.calm() > 0.0 {
                worked += TICK;
                first.get_or_insert(at);
                last = Some(at);
            }
        }
        let (n, _) = ils.needles(&s);
        if on.is_none() && n[1] <= 0.0 {
            follow(&mut e, ils.guide(true));
            on = Some(at);
            joined = at;
            from = at;
            if let Some(hand) = hand {
                e.ap.throttle_hold = false;
                e.controls.throttle = hand;
            }
        }
        if on.is_some() && at > joined + 10.0 {
            dots = [dots[0].max(n[0].abs()), dots[1].max(n[1].abs())];
        }
    }
    "never let go".to_owned()
}

#[test]
fn scratch_approaches_through() {
    let mut cases = vec![];
    for hand in [0.0, 0.1, 0.2] {
        for load in [FULL, LIGHTER] {
            cases.push((load, SEEDS[0], true, Some(hand)));
        }
    }
    let rows = in_order(cases.len(), threads(), |i| {
        let (load, seed, calm_first, hand) = cases[i];
        [Law::FollowedAngle, Law::SlowestSpeed].map(|law| scratch_through(load, seed, law, calm_first, hand))
    });
    for ((load, seed, _, hand), [second, third]) in cases.iter().zip(&rows) {
        println!("APP {:.0} kg, seed {seed}, {}", 1_157.0 - FULL + load, hand.map_or("SPD on, flaps out as it begins".to_owned(), |h| format!("SPD off on the slope, throttle {h}, settled first")));
        println!("APP    law 2: {second}\nAPP    law 3: {third}");
    }
}
