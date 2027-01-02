//! One flight on the autopilot's second law with its end written down to the bit, as recordings on that law
//! may be about and the other tests here start on the newest. A change that moves this isn't a change to the
//! second law but a new one (docs/design/m8-autopilot-law-3-review.md).
use super::*;

/// A localizer's course to the northeast. Every number here is written out, as the system's own sines
/// aren't the same to the bit everywhere.
const LINE: Guide = Guide { latitude: 0.7, longitude: -1.3, course: 40.0, slope: None };
/// Where it starts: some 7.5 NM short of the line's point and 0.9 NM to the left of its course.
const START: Geodetic = Geodetic { lat: 0.698_5, lon: -1.302_1, altitude: 0.0 };
/// Two minutes and a half, in ticks. SPD is on for the first half.
const HALF: u32 = 9_000;
/// The last half minute.
const OFF_THE_LINE: u32 = 14_400;
/// Where it is, m, how fast it goes, m/s, how it lies, and its elevator, ailerons, rudder and flaps.
const END: [f64; 14] = [
    1302600.0730747506,
    -4713540.7626911765,
    4082199.417566925,
    20.409618050897038,
    18.851564442214574,
    13.975962717403233,
    -0.5216141861846518,
    0.632900126843014,
    0.5492487772661757,
    0.1602555798861024,
    0.08210560505038943,
    -0.00044299299980936086,
    0.1596140509930827,
    0.17453292519943042,
];

#[test]
fn a_flight_on_the_second_law_ends_as_it_always_has() {
    let air = weather(310.0, 12.0, 4.0);
    let mut e = flying(Trainer, (START, 0.0), (2_000.0 * FOOT, 10.0, 80.0), (air, SEED));
    e.set_autopilot_law(Law::FollowedAngle).unwrap();
    // What the flight has to show for the end to mean much: a climb held back for the airspeed, then for the
    // wing's angle, and the line joined.
    let (mut for_the_airspeed, mut for_the_wing, mut right) = (0, 0, 0.0_f64);
    for tick in 0..2 * HALF {
        match tick {
            // A turn on ALT, and then a climb that it hasn't the power for at the airspeed held.
            0 => e.ap.heading += 20.0,
            1_800 => (e.ap.vertical_mode, e.ap.vertical_speed) = (VerticalMode::VerticalSpeed, 5.0),
            3_600 => follow(&mut e, LINE),
            // The third law never aims for so little.
            6_600 => e.ap.airspeed = 58.0 * KNOT,
            // With flaps the later laws keep the wing to less than this one's 10°.
            HALF => (e.ap.throttle_hold, e.controls.flaps) = (false, 1.0 / 3.0),
            // Off the line and on a heading again, with the wing at its limit.
            OFF_THE_LINE => {
                right = crate::guide::beside(&LINE, &e.snapshot().unwrap().sensors).right;
                (e.ap.guide, e.ap.heading_hold) = (None, true);
                e.ap.heading = e.snapshot().unwrap().sensors.heading + 8.0;
            }
            _ => {}
        }
        if tick >= HALF {
            e.controls.throttle = if tick < OFF_THE_LINE { 0.75 } else { 0.6 };
        }
        let s = step(&mut e).sensors;
        let climbs = e.ap.vertical_mode == VerticalMode::VerticalSpeed;
        for_the_airspeed += u32::from(climbs && e.ap.throttle_hold && s.ias < e.ap.airspeed);
        for_the_wing += u32::from(climbs && !e.ap.throttle_hold && s.alpha > 7.0 * DEG);
    }
    let end = [&e.state.position[..], &e.state.velocity, &e.state.attitude, &e.state.surfaces].concat();
    assert!(e.ap.enabled && for_the_airspeed > 3_000 && for_the_wing > 3_000 && right.abs() < 200.0);
    let bits = |end: &[f64]| end.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert!(bits(&end) == bits(&END), "it ends at {end:?} and not at {END:?}");
}
