# laws-1-and-2.sh CHECKOUT BEFORE: puts autopilot.rs as it is at the commit BEFORE beside the CHECKOUT's own, and a
# test that flies both on random readings on laws 1 and 2, to the bit. For a throwaway checkout. Then:
#   cargo test --locked -p vfs-sim --lib law_bits -- --nocapture
set -e; cd "$1/crates/vfs-sim/src"; L=$2
git show $L:crates/vfs-sim/src/autopilot.rs | awk '/^#\[cfg\(test\)\]$/{held=$0; next} /^mod tests \{/{exit} {if(held!=""){print held; held=""} print}' > autopilot_before.rs
sed -i 's/^pub mod autopilot;/pub mod autopilot;\n#[cfg(test)]\n#[allow(dead_code, unused)]\nmod autopilot_before;\n#[cfg(test)]\nmod law_bits;/' lib.rs
cat > law_bits.rs <<'RS'
use crate::{autopilot as new, autopilot_before as old, terrain::AnalyticTerrain, types::*};
use vfs_core::math::*;
struct R(u64);
impl R {
    fn u(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn f(&mut self, a: f64, b: f64) -> f64 { a + (b - a) * ((self.u() >> 11) as f64 / (1u64 << 53) as f64) }
    fn one_in(&mut self, n: u64) -> bool { self.u() % n == 0 }
}
#[test]
fn bits() {
    let a = crate::aircraft::trainer();
    let at = crate::trim::InitialCondition { altitude_msl: 1_000.0, airspeed: 46.0, ..Default::default() };
    let env = EnvironmentSnapshot { terrain: std::sync::Arc::new(AnalyticTerrain::new(at.lat, at.lon, 0.0)), weather: Weather::default(), utc: 0.0, turbulence_seed: 1 };
    let state = crate::trim::create_state(&a, &env, &at, 0.0).unwrap();
    let base = crate::sensors::read_sensors(&state, &Controls::default(), &env, &a).unwrap();
    let mut r = R(0x9e37_79b9_7f4a_7c15);
    let (mut ticks, mut on, mut guided, mut errors, mut spd, mut past10) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let (mut longest, mut seconds) = (0u32, 0u64);
    for run in 0..6_000 {
        let (lo, ln) = if run % 2 == 0 { (old::Law::KeptAngle, new::Law::KeptAngle) } else { (old::Law::FollowedAngle, new::Law::FollowedAngle) };
        let (mut o, mut n) = (old::Autopilot::new(), new::Autopilot::new());
        o.set_law(lo); n.set_law(ln);
        let strips = r.one_in(2);
        let mut ac = a.clone();
        if strips { ac = crate::aircraft::trainer_m7_ground_wind(); ac.flight_model.as_mut().unwrap().strips = Some(crate::strips::profile::strip_profile().0); }
        let mut c = AutopilotCommand { enabled: true, ..Default::default() };
        let mut s = base.clone();
        let wide = r.one_in(5); let mut input = Controls::default(); let mut long = 0u32;
        for t in 0..400 {
            if t == 0 || r.one_in(60) {
                c.enabled = !r.one_in(8); c.heading_hold = r.one_in(2); c.throttle_hold = r.one_in(2);
                c.vertical_mode = match r.u() % 3 { 0 => VerticalMode::Off, 1 => VerticalMode::Altitude, _ => VerticalMode::VerticalSpeed };
                c.heading = r.f(0.0, 360.0); c.altitude = s.altitude_indicated + r.f(-300.0, 300.0); c.vertical_speed = r.f(-8.0, 8.0);
                c.airspeed = r.f(20.0, 70.0);
                c.guide = (run % 2 == 1 && r.one_in(2) || r.one_in(200)).then(|| Guide { latitude: at.lat + r.f(-1e-3, 1e-3), longitude: at.lon + r.f(-1e-3, 1e-3), course: r.f(0.0, 360.0),
                    slope: r.one_in(2).then(|| Slope { along: r.f(-3e3, 3e3), elevation: r.f(0.0, 900.0), angle: r.f(2.0, 5.0) }) });
            }
            let k = if wide { 20.0 } else { 1.0 };
            s.ias = (s.ias + r.f(-0.2, 0.2) * k).clamp(if wide { 20.0 } else { 26.5 }, 90.0); s.tas = s.ias * 1.05;
            s.alpha = (s.alpha + r.f(-0.3, 0.3) * DEG * k).clamp(-20.0 * DEG, 25.0 * DEG);
            s.pitch = (s.pitch + r.f(-0.3, 0.3) * DEG * k).clamp(-40.0 * DEG, 40.0 * DEG);
            s.roll = (s.roll + r.f(-0.5, 0.5) * DEG * k).clamp(-50.0 * DEG, 50.0 * DEG);
            s.heading = wrap360(s.heading + r.f(-0.3, 0.3) * k); s.beta = r.f(-5.0, 5.0) * DEG; s.yaw_rate = r.f(-0.2, 0.2);
            s.vertical_speed = (s.vertical_speed + r.f(-0.3, 0.3) * k).clamp(-15.0, 15.0);
            s.altitude_indicated += s.vertical_speed / 120.0; s.stall = r.f(0.0, if wide { 0.9 } else { 0.5 }); s.flaps = (s.flaps + r.f(-0.02, 0.02)).clamp(0.0, 1.0);
            if t == 0 || r.one_in(150) { input = Controls { elevator: r.f(-1.0, 1.0), aileron: r.f(-1.0, 1.0), rudder: r.f(-1.0, 1.0), throttle: r.f(0.0, 1.0), ..Default::default() }; }
            let dt = if r.one_in(300) { [0.0, f64::NAN][(r.u() % 2) as usize] } else { 1.0 / 120.0 };
            let (mut co, mut cn) = (c, c);
            let x = o.update_on(&ac, &mut co, &input, &s, dt); let y = n.update_on(&ac, &mut cn, &input, &s, dt);
            assert_eq!(format!("{x:?}"), format!("{y:?}"), "run {run} tick {t}"); assert_eq!(format!("{co:?}"), format!("{cn:?}"));
            if let (Ok(x), Ok(y)) = (&x, &y) { for (p, q) in [(x.elevator, y.elevator), (x.aileron, y.aileron), (x.rudder, y.rudder), (x.throttle, y.throttle)] { assert_eq!(p.to_bits(), q.to_bits()); } }
            ticks += 1; errors += u64::from(x.is_err()); on += u64::from(co.enabled); guided += u64::from(co.enabled && c.guide.is_some() && x.is_ok()); spd += u64::from(co.enabled && c.throttle_hold); past10 += u64::from(co.enabled && s.alpha > 10.0 * DEG);
            long = if co.enabled { long + 1 } else { 0 }; longest = longest.max(long); if long == 120 { seconds += 1; }
            c.enabled = co.enabled || r.one_in(3);
        }
    }
    println!("{ticks} ticks the same: {on} with it on, {guided} on a guide, {spd} on SPD, {past10} over 10 degrees, {errors} refused alike; {seconds} stretches of a second or more, the longest {longest} ticks");
    assert!(on > 500_000 && guided > 50_000 && spd > 100_000 && past10 > 20_000);
}
RS
