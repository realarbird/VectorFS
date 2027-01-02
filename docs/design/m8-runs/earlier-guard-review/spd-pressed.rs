// The lead's: appended to crates/vfs-sim/src/guided/slow_speed/earlier_guard.rs at 8e6b2965, flown in release.
#[test]
#[ignore = "throwaway: the lead's"]
fn throwaway_spd_pressed_while_the_guard_works() {
    let mut flights = vec![];
    for load in [FULL, LIGHTER] {
        for stop in 0..4 {
            for air in [0.0, LIGHT] {
                for (to, wait) in [(0.0, 60.0), (65.0, 60.0), (75.0, 60.0), (0.0, 20.0)] {
                    flights.push((load, stop, air, to, wait));
                }
            }
        }
    }
    let rows = in_order(flights.len(), threads(), |i| {
        let (load, stop, air, to, wait) = flights[i];
        let case = Case { load, flaps: STOPS[stop], from: 65.0, to: 65.0, air, seconds: 120.0, ..CASE };
        let mut told = format!("{}, SPD {to} after {wait} s", case.named());
        for (name, added) in [("planned", PLANNED), ("as built", AS_BUILT)] {
            ADDED_OVER.set(added);
            let mut e = case.start(Law::SlowestSpeed);
            let held = e.ap.altitude;
            let (mut first, mut last, mut most, mut fastest, mut high, mut low, mut full) =
                (None, 0.0, 0.0_f64, 0.0_f64, f64::MIN, f64::MIN, 0.0);
            let (mut at_work, mut kt, mut off, mut slowest, mut jump) = (false, 0.0, None, f64::MAX, 0.0_f64);
            for tick in 0..((60.0 + wait + 120.0) / TICK) as u32 {
                let second = f64::from(tick) * TICK - 60.0;
                case.ask(&mut e, second);
                if (0.0..wait).contains(&second) {
                    (e.ap.throttle_hold, e.controls.throttle) = (false, TOO_LITTLE[stop]);
                } else if second >= wait {
                    if first.is_none() {
                        kt = e.snapshot().unwrap().sensors.ias / KNOT;
                        at_work = e.autopilot.guard().1;
                    }
                    e.ap.throttle_hold = true;
                    e.ap.airspeed = if to > 0.0 { to * KNOT } else { kt * KNOT };
                }
                let snapshot = step(&mut e);
                let s = &snapshot.sensors;
                if !e.ap.enabled { off = Some(second - wait); break; }
                if second >= wait {
                    let t = snapshot.controls.throttle;
                    first.get_or_insert(t);
                    jump = jump.max((t - last).abs());
                    most = most.max(t);
                    full += if t >= 1.0 { TICK } else { 0.0 };
                    fastest = fastest.max(s.ias / KNOT);
                    slowest = slowest.min(s.ias / KNOT);
                    let up = (s.altitude_indicated - held) / FOOT;
                    high = high.max(up);
                    low = low.max(-up);
                }
                last = snapshot.controls.throttle;
            }
            told += &format!(
                "\n    {name:8}: guard {at_work}, {kt:.1} kt; throttle {:.2} at once, biggest step {jump:.2}, {most:.2} at most, at its stop {full:.1} s; {slowest:.1} to {fastest:.1} kt, {low:.0} ft low, {high:.0} high{}",
                first.unwrap_or(0.0),
                off.map_or(String::new(), |at| format!("; LETS GO at {at:.1}"))
            );
        }
        ADDED_OVER.set(PLANNED);
        told
    });
    rows.iter().for_each(|row| println!("{row}"));
}
