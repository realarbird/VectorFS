//! Flights along a guide (docs/design/m8-autopilot-nav-approach.md): gates 2, 4, 5 and 8 on today's
//! trainer and on the strips, which the app doesn't fly yet. The needles are worked out here from the
//! antennas, not from the guide.
use vfs_core::geodesy::{Geodetic, distance_bearing, from_ecef, ned_basis, to_ecef};
use vfs_core::math::{DEG, FOOT, KNOT, Vec3, add, dot, scale, sub, wrap_pi, wrap360};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{
    AircraftDefinition, AutopilotCommand, EnvironmentSnapshot, Guide, SensorFrame, SimulationSnapshot, Slope,
    VerticalMode, Weather,
};

use crate::aircraft::{trainer_m7_ground_wind, trainer_with_systems};
use crate::autopilot::Law;
use crate::engine::{ReplayProgress, SimulationEngine};
use crate::guide::LETS_GO_M;
use crate::recording::Recording;
use crate::strips::fit::optimizer::{in_order, threads};
use crate::strips::live::{Admit, GROUND_WIND_MODEL_ID};
use crate::strips::profile::strip_profile;
use crate::terrain::AnalyticTerrain;
use crate::trim::InitialCondition;

mod second_law;
mod slow_speed;
mod spd_off;

const NM: f64 = 1_852.0;
const TICK: f64 = 1.0 / 120.0;
/// The gates' gusts: the same at the same second in every flight.
const SEED: u32 = 172;

/// A runway's localizer and glideslope: where the antennas stand, degrees and metres over the sea; the
/// course, true; from the course to two dots; and the slope's angle, degrees.
struct Ils {
    runway: &'static str,
    localizer: ([f64; 2], f64),
    course: f64,
    half_width: f64,
    slope: ([f64; 2], f64),
    angle: f64,
}

const fn ils(
    runway: &'static str,
    localizer: ([f64; 2], f64),
    (course, half_width): (f64, f64),
    slope: ([f64; 2], f64),
    angle: f64,
) -> Ils {
    Ils { runway, localizer, course, half_width, slope, angle }
}

/// Of the FAA's 1,368 localizers with a glideslope that lead straight to a runway, by airport and
/// runway, the first and every 68th or 69th after it, as the app lays them out.
const TWENTY: [Ils; 20] = [
    ils(
        "06FA 10",
        ([26.9081560, -80.3167610], 8.5),
        (89.9889, 2.8389),
        ([26.9089746, -80.3352914], 8.5),
        3.0,
    ),
    ils(
        "KATL 26L",
        ([33.6467854, -84.4417129], 311.2),
        (269.9722, 1.8193),
        ([33.6478916, -84.4091223], 302.9),
        3.0,
    ),
    ils(
        "KBKX 12",
        ([44.2988997, -96.8039774], 497.2),
        (118.5269, 2.8583),
        ([44.3079560, -96.8239041], 489.1),
        3.0,
    ),
    ils(
        "KCEV 18",
        ([39.6868064, -85.1309375], 264.1),
        (180.5278, 2.6670),
        ([39.7049551, -85.1294722], 262.7),
        3.0,
    ),
    ils(
        "KCVN 04",
        ([34.4409563, -103.0609595], 1282.3),
        (45.6096, 2.0426),
        ([34.4235169, -103.0807945], 1277.1),
        3.0,
    ),
    ils("KDOV 01", ([39.1478778, -75.4623874], 5.9), (3.2231, 1.7909), ([39.1200079, -75.4627252], 6.4), 3.0),
    ils(
        "KEZM 02",
        ([32.2276823, -83.1250098], 92.1),
        (15.3973, 2.6676),
        ([32.2104395, -83.1316008], 88.0),
        3.0,
    ),
    ils(
        "KGLH 18L",
        ([33.4720477, -90.9820906], 39.1),
        (180.0046, 2.2189),
        ([33.4939855, -90.9810070], 38.6),
        3.0,
    ),
    ils(
        "KHOU 04",
        ([29.6562622, -95.2663892], 11.1),
        (43.9600, 2.3130),
        ([29.6404196, -95.2819746], 12.6),
        3.0,
    ),
    ils(
        "KIND 32",
        ([39.7362089, -86.2914353], 238.4),
        (314.5465, 2.4122),
        ([39.7227915, -86.2717082], 238.4),
        3.0,
    ),
    ils(
        "KLCH 15",
        ([30.1091589, -93.2172800], 2.7),
        (154.6949, 2.5464),
        ([30.1256574, -93.2277392], 2.0),
        3.0,
    ),
    ils(
        "KMCI 19R",
        ([39.2897566, -94.7303774], 310.3),
        (192.9343, 1.6517),
        ([39.3197370, -94.7229657], 297.7),
        3.0,
    ),
    ils(
        "KMLB 09R",
        ([28.1029519, -80.6265018], 6.3),
        (86.8948, 1.7926),
        ([28.1024319, -80.6573208], 8.6),
        2.8,
    ),
    ils(
        "KNOG 13",
        ([27.8884496, -98.0304816], 68.4),
        (134.6277, 2.2256),
        ([27.9047967, -98.0473634], 77.0),
        3.0,
    ),
    ils(
        "KOSH 36",
        ([43.9870892, -88.5564102], 239.5),
        (0.5430, 2.3647),
        ([43.9668155, -88.5581928], 245.1),
        3.0,
    ),
    ils(
        "KPSC 21R",
        ([46.2540250, -119.1363479], 125.0),
        (225.7198, 2.4684),
        ([46.2684200, -119.1173293], 122.4),
        3.0,
    ),
    ils(
        "KROW 21",
        ([33.2827350, -104.5409185], 1120.1),
        (225.1181, 1.5000),
        ([33.3079967, -104.5083861], 1105.1),
        2.7,
    ),
    ils(
        "KSLC 16R",
        ([40.7722075, -111.9951478], 1288.5),
        (174.9490, 1.5410),
        ([40.8048063, -112.0004446], 1285.9),
        3.0,
    ),
    ils(
        "KTEB 06",
        ([40.8582814, -74.0532976], 1.9),
        (48.1692, 3.0000),
        ([40.8493972, -74.0684851], 1.3),
        3.0,
    ),
    ils(
        "KVPZ 27",
        ([41.4524169, -87.0220817], 233.3),
        (270.1097, 2.6364),
        ([41.4534769, -86.9978150], 234.9),
        3.0,
    ),
];

/// An antenna, and the way ahead along the course and to the right of it there.
struct Mast {
    at: Vec3,
    up: Vec3,
    ahead: Vec3,
    right: Vec3,
}

impl Ils {
    fn mast(&self, ([lat, lon], elevation): ([f64; 2], f64)) -> Mast {
        let (lat, lon) = (lat * DEG, lon * DEG);
        let [north, east, down] = ned_basis(lat, lon);
        let (sin, cos) = (self.course * DEG).sin_cos();
        Mast {
            at: to_ecef(lat, lon, elevation),
            up: scale(down, -1.0),
            ahead: add(scale(north, cos), scale(east, sin)),
            right: sub(scale(east, cos), scale(north, sin)),
        }
    }

    /// Where the slope meets the ground, metres along the course from the localizer.
    fn foot(&self) -> f64 {
        let localizer = self.mast(self.localizer);
        dot(sub(self.mast(self.slope).at, localizer.at), localizer.ahead)
    }

    /// The guide the app would send.
    fn guide(&self, slope: bool) -> Guide {
        let ([lat, lon], _) = self.localizer;
        let down = Slope { along: self.foot(), elevation: self.slope.1, angle: self.angle };
        Guide { latitude: lat * DEG, longitude: lon * DEG, course: self.course, slope: slope.then_some(down) }
    }

    /// The needles at `s`, dots: the course to the right, the slope above; and how far it is to where the
    /// slope meets the ground, metres.
    fn needles(&self, s: &SensorFrame) -> ([f64; 2], f64) {
        let here = to_ecef(s.location.lat, s.location.lon, s.msl);
        let view = |mast: &Mast| {
            let away = sub(here, mast.at);
            (-dot(away, mast.ahead), dot(away, mast.right), dot(away, mast.up))
        };
        let (before, right, _) = view(&self.mast(self.localizer));
        let off = right.atan2(before.abs()) / DEG;
        let (short, aside, over) = view(&self.mast(self.slope));
        let angle = over.atan2(short.hypot(aside)) / DEG;
        ([-2.0 * off / self.half_width, 2.0 * (self.angle - angle) / (0.24 * self.angle)], short)
    }

    /// `short` of where the slope meets the ground and `right` of the course, metres.
    fn place(&self, short: f64, right: f64) -> Geodetic {
        let mast = self.mast(self.localizer);
        let level = add(scale(mast.ahead, self.foot() - short), scale(mast.right, right));
        from_ecef(add(mast.at, level))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Model {
    Trainer,
    /// The app's newest, without the strips.
    GroundWind,
    Strips,
}
use Model::{GroundWind, Strips, Trainer};

impl Model {
    fn aircraft(self) -> AircraftDefinition {
        let mut a = match self {
            Trainer => return trainer_with_systems(),
            GroundWind => return trainer_m7_ground_wind(),
            Strips => trainer_m7_ground_wind(),
        };
        let model = a.flight_model.as_mut().unwrap();
        model.strips = Some(strip_profile().0);
        model.model_id = GROUND_WIND_MODEL_ID.to_owned();
        // They lift even in a calm.
        model.wind.as_mut().unwrap().thermals = None;
        a
    }
}

/// `wind` knots from `from`, true, and what a report that adds `gusts` more says of the air.
fn weather(from: f64, wind: f64, gusts: f64) -> Weather {
    let (wind_speed, gust) = (wind * KNOT, (wind + gusts) * KNOT);
    let turbulence = ((gust - wind_speed) / 12.0).min(1.0);
    Weather { wind_direction: wrap360(from), wind_speed, gust, turbulence, ..Weather::default() }
}

/// Flying at `at`, over ground `ground` metres over the sea, itself `msl` over it, on `heading`, held there at
/// `kt`. The newer models' wind goes by the height over the ground. Where the power isn't enough for `kt` in
/// level flight it starts at the fastest it is, by fives, and is still asked for `kt`.
fn flying(
    model: Model,
    over: (Geodetic, f64),
    start: (f64, f64, f64),
    air: (Weather, u32),
) -> SimulationEngine {
    flying_loaded(model, model.aircraft().payload_mass, over, start, air)
}

/// The same with `payload` kg of people and bags.
fn flying_loaded(
    model: Model,
    payload: f64,
    (at, ground): (Geodetic, f64),
    (msl, heading, kt): (f64, f64, f64),
    (weather, turbulence_seed): (Weather, u32),
) -> SimulationEngine {
    let mut aircraft = model.aircraft();
    aircraft.payload_mass = payload;
    let environment = EnvironmentSnapshot {
        terrain: std::sync::Arc::new(AnalyticTerrain::new(at.lat, at.lon, ground)),
        weather,
        utc: 1_793_545_200_000.0,
        turbulence_seed,
    };
    let at = |airspeed: f64| {
        let start = InitialCondition {
            lat: at.lat,
            lon: at.lon,
            altitude_msl: msl,
            heading: wrap_pi(heading * DEG),
            airspeed,
            ..InitialCondition::default()
        };
        let running = SystemsInitialCondition::Running;
        SimulationEngine::new_with_systems(environment.clone(), &start, aircraft.clone(), running).ok()
    };
    let slower = (0..8).map(|i| kt - 5.0 * f64::from(i));
    let (from, mut e) = slower.filter_map(|from| Some((from, at(from * KNOT)?))).next().unwrap();
    if from != kt {
        println!("{model:?} at {msl:.0} m can't fly level at {kt} kt and starts at {from}");
    }
    e.set_autopilot_law(Law::NEWEST).unwrap();
    e.paused = false;
    let s = e.snapshot().unwrap().sensors;
    e.ap = AutopilotCommand {
        enabled: true,
        heading_hold: true,
        vertical_mode: VerticalMode::Altitude,
        throttle_hold: true,
        heading: s.heading,
        altitude: s.altitude_indicated,
        airspeed: s.ias * (kt / from),
        ..Default::default()
    };
    e
}

fn step(e: &mut SimulationEngine) -> SimulationSnapshot {
    let snapshot = e.step().unwrap();
    assert!(!snapshot.paused, "{:?}", e.pause_reason);
    snapshot
}

/// Follows `guide` as the app does once a needle is in, in place of the heading, and of the vertical mode
/// if it has a slope.
fn follow(e: &mut SimulationEngine, guide: Guide) {
    e.ap.heading_hold = false;
    if guide.slope.is_some() {
        e.ap.vertical_mode = VerticalMode::Off;
    }
    e.ap.guide = Some(guide);
}

/// One of a flight's numbers and the most it may be.
type Read = (&'static str, f64, f64);

/// Flies all of `cases` on `model`, prints each flight's numbers and fails on any that are over.
fn judged<C: Copy + Sync>(
    model: Model,
    cases: &[C],
    named: impl Fn(C) -> String,
    flown: impl Fn(C) -> Vec<Read> + Sync,
) {
    let rows = in_order(cases.len(), threads(), |i| {
        let _admit = Admit::new();
        flown(cases[i])
    });
    let mut failed = 0;
    let mut worst: Vec<Read> = vec![];
    for (case, reads) in cases.iter().zip(rows) {
        let over = reads.iter().any(|(_, value, most)| value.is_nan() || value > most);
        failed += usize::from(over);
        let text: Vec<_> = reads.iter().map(|(name, value, _)| format!("{name} {value:.3}")).collect();
        println!("{model:?} {}: {}{}", named(*case), text.join(", "), if over { "  FAILS" } else { "" });
        for (i, read) in reads.iter().enumerate() {
            match worst.get_mut(i) {
                Some(most) => (most.1, most.2) = (most.1.max(read.1), most.2.max(read.2)),
                None => worst.push(*read),
            }
        }
    }
    let text: Vec<_> =
        worst.iter().map(|(name, value, most)| format!("{name} {value:.3} of {most}")).collect();
    println!("{model:?}, {} flights, {failed} fail; the worst: {}", cases.len(), text.join(", "));
    assert_eq!(failed, 0);
}

// -----------------------------------------------------------------------------------------------
// Gate 4.

#[derive(Clone, Copy)]
struct Joining {
    ils: &'static Ils,
    kt: f64,
    /// 1 from the right of the course, −1 from the left.
    side: f64,
    /// Degrees.
    angle: f64,
    /// Knots across, from the right.
    wind: f64,
}

fn joinings(ils: &'static [Ils]) -> Vec<Joining> {
    let mut all = vec![];
    for ils in ils {
        for kt in [90.0, 120.0] {
            for side in [1.0, -1.0] {
                for angle in [30.0, 45.0] {
                    for wind in [0.0, 20.0] {
                        all.push(Joining { ils, kt, side, angle, wind });
                    }
                }
            }
        }
    }
    all
}

/// From 12 NM out and four dots off, 2,000 ft over the runway, on a heading to the course until its
/// needle is inside two dots.
fn joined(model: Model, c: Joining) -> Vec<Read> {
    let ils = c.ils;
    let short = 12.0 * NM;
    let aside = (short - ils.foot()) * (2.0 * ils.half_width * DEG).tan();
    let air = weather(ils.course + 90.0, c.wind, 0.0);
    let start = (ils.slope.1 + 2_000.0 * FOOT, ils.course - c.side * c.angle, c.kt);
    let mut e = flying(model, (ils.place(short, c.side * aside), ils.slope.1), start, (air, SEED));
    let (mut past, mut off) = (0.0_f64, 0.0_f64);
    let mut banks = vec![];
    loop {
        let s = step(&mut e).sensors;
        assert!(e.ap.enabled, "it let go");
        let ([dots, _], short) = ils.needles(&s);
        if short <= NM {
            break;
        }
        if e.ap.guide.is_none() && dots.abs() < 2.0 {
            follow(&mut e, ils.guide(false));
        }
        // The needle is to the other side from the start's, so this is past the course.
        past = past.max(dots * c.side);
        if short <= 5.0 * NM {
            off = off.max(dots.abs());
        }
        banks.push(s.roll);
    }
    let last = &banks[banks.len().saturating_sub((180.0 / TICK) as usize)..];
    let turns = last.windows(2).filter(|w| (w[0] > 0.0) != (w[1] > 0.0)).count();
    vec![
        ("past the course, dots", past, 0.5),
        ("off it from 5 NM to 1, dots", off, 0.25),
        ("changes of bank", turns as f64, 4.0),
    ]
}

fn gate_4(model: Model, ils: &'static [Ils]) {
    let named = |c: Joining| {
        let side = if c.side > 0.0 { "right" } else { "left" };
        format!("{} at {} kt, {}° from the {side}, {} kt across", c.ils.runway, c.kt, c.angle, c.wind)
    };
    judged(model, &joinings(ils), named, |c| joined(model, c));
}

#[test]
fn gate_4_two_localizers_are_joined_and_kept() {
    gate_4(Trainer, &TWENTY[..2]);
}

#[test]
#[ignore = "320 flights; must pass before a change to the guide lands"]
fn gate_4_twenty_localizers_are_joined_and_kept() {
    gate_4(Trainer, &TWENTY);
}

#[test]
#[ignore = "slow, 320 flights on the strips; must pass before a change to the guide lands"]
fn gate_4_twenty_localizers_are_joined_and_kept_on_the_strips() {
    gate_4(Strips, &TWENTY);
}

// -----------------------------------------------------------------------------------------------
// Gate 5.

#[derive(Clone, Copy)]
struct Landing {
    ils: &'static Ils,
    kt: f64,
    /// Knots across, from the right, and of gusts on top.
    wind: (f64, f64),
    seed: u32,
}

fn landings(ils: &'static [Ils]) -> Vec<Landing> {
    let mut all = vec![];
    for ils in ils {
        for kt in [90.0, 120.0] {
            for wind in [(0.0, 0.0), (20.0, 8.0)] {
                all.push(Landing { ils, kt, wind, seed: SEED });
            }
        }
    }
    all
}

/// On the course from 9 NM out, 2,000 ft over the runway, down the slope once that's reached from below,
/// to where it lets go.
fn landed(model: Model, c: Landing) -> Vec<Read> {
    let ils = c.ils;
    let air = weather(ils.course + 90.0, c.wind.0, c.wind.1);
    let start = (ils.slope.1 + 2_000.0 * FOOT, ils.course, c.kt);
    let mut e = flying(model, (ils.place(9.0 * NM, 0.0), ils.slope.1), start, (air, c.seed));
    follow(&mut e, ils.guide(false));
    let held = e.ap.airspeed;
    let (mut course, mut slope, mut speed) = (0.0_f64, 0.0_f64, 0.0_f64);
    let height = loop {
        let s = step(&mut e).sensors;
        let height = s.msl - ils.slope.1;
        if !e.ap.enabled {
            break height;
        }
        let (dots, _) = ils.needles(&s);
        if e.ap.guide.is_some_and(|guide| guide.slope.is_none()) && dots[1] <= 0.0 {
            follow(&mut e, ils.guide(true));
        }
        if height <= 1_000.0 * FOOT {
            course = course.max(dots[0].abs());
            slope = slope.max(dots[1].abs());
            speed = speed.max((s.ias - held).abs() / KNOT);
        }
    };
    let most = if c.wind.0 == 0.0 { 0.5 } else { 1.0 };
    vec![
        ("off the course, dots", course, most),
        ("off the slope, dots", slope, most),
        ("off the airspeed, kt", speed, 5.0),
        // It lets go on the tick after the height, so a hair under it.
        ("from 200 ft as it lets go, ft", (height - LETS_GO_M).abs() / FOOT, 1.0),
    ]
}

fn gate_5(model: Model, ils: &'static [Ils]) {
    let named = |c: Landing| {
        format!("{} at {} kt, {} kt across gusting {} more", c.ils.runway, c.kt, c.wind.0, c.wind.1)
    };
    judged(model, &landings(ils), named, |c| landed(model, c));
}

#[test]
fn gate_5_two_approaches_are_flown_to_200_ft() {
    gate_5(Trainer, &TWENTY[..2]);
}

#[test]
#[ignore = "80 flights; must pass before a change to the guide lands"]
fn gate_5_twenty_approaches_are_flown_to_200_ft() {
    gate_5(Trainer, &TWENTY);
}

#[test]
#[ignore = "slow, 80 flights; the strips are known to fail it in gusts, so aren't offered a guide (the note's As run)"]
fn gate_5_twenty_approaches_are_flown_to_200_ft_on_the_strips() {
    gate_5(Strips, &TWENTY);
}

/// FNV-1a. The trainer's air takes its phase from the seed times 0.0000137, so small seeds, or ones close to
/// each other, would all be the same air.
fn seed(of: &str) -> u32 {
    of.bytes().fold(0x811c_9dc5, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// Reported beside gate 5, and doesn't decide it: every flight in gusts of its own.
#[test]
#[ignore = "a measurement, 40 flights"]
fn gate_5_s_gusty_flights_each_with_a_seed_of_its_own() {
    let mut gusty = landings(&TWENTY);
    gusty.retain(|c| c.wind.1 > 0.0);
    for c in &mut gusty {
        c.seed = seed(&format!("{} at {} kt", c.ils.runway, c.kt));
    }
    let named = |c: Landing| format!("{} at {} kt, seed {}", c.ils.runway, c.kt, c.seed);
    judged(Trainer, &gusty, named, |c| landed(Trainer, c));
}

/// How far off the airspeed is in the same air with no guide: on the runway's heading, and down at the slope's
/// angle from where the approach would take it, by the vertical speed hold.
fn without_a_guide(model: Model, c: Landing) -> Vec<Read> {
    let ils = c.ils;
    let start = (ils.slope.1 + 2_000.0 * FOOT, ils.course, c.kt);
    let mut e = flying(
        model,
        (ils.place(9.0 * NM, 0.0), ils.slope.1),
        start,
        (weather(ils.course + 90.0, c.wind.0, c.wind.1), c.seed),
    );
    let (held, mut speed) = (e.ap.airspeed, 0.0_f64);
    loop {
        let s = step(&mut e).sensors;
        assert!(e.ap.enabled, "it let go");
        let height = s.msl - ils.slope.1;
        if height <= LETS_GO_M {
            return vec![("off the airspeed, kt", speed, f64::INFINITY)];
        }
        if e.ap.vertical_mode == VerticalMode::Altitude && ils.needles(&s).0[1] <= 0.0 {
            e.ap.vertical_mode = VerticalMode::VerticalSpeed;
            e.ap.vertical_speed = -s.ground_speed * (ils.angle * DEG).tan();
        }
        if height <= 1_000.0 * FOOT {
            speed = speed.max((s.ias - held).abs() / KNOT);
        }
    }
}

/// Reported beside gate 5, and not judged.
#[test]
#[ignore = "a measurement, 120 flights"]
fn the_airspeed_is_held_as_well_without_a_guide() {
    let mut gusty = landings(&TWENTY);
    gusty.retain(|c| c.wind.1 > 0.0);
    for model in [Trainer, GroundWind, Strips] {
        let named = |c: Landing| format!("{} at {} kt, no guide", c.ils.runway, c.kt);
        judged(model, &gusty, named, |c| without_a_guide(model, c));
    }
}

// -----------------------------------------------------------------------------------------------
// Gate 8.

/// To a place 60 NM off on `course`, with the wind from the right: how far off the way there it is after
/// the first 5 NM, NM.
fn direct(model: Model, course: f64) -> Vec<Read> {
    let from = Geodetic { lat: 60.0 * DEG, lon: 10.0 * DEG, altitude: 0.0 };
    let [north, east, _] = ned_basis(from.lat, from.lon);
    let (sin, cos) = (course * DEG).sin_cos();
    let way = add(scale(north, cos), scale(east, sin));
    let to = from_ecef(add(to_ecef(from.lat, from.lon, 0.0), scale(way, 60.0 * NM)));
    // The line by its far end, as the app has it for the GPS.
    let back = distance_bearing(to, from)[1] / DEG;
    let guide = Guide {
        latitude: to.lat,
        longitude: to.lon,
        course: wrap360(back + 180.0).min(359.999),
        slope: None,
    };
    let mut e =
        flying(model, (from, 0.0), (1_000.0, course, 100.0), (weather(course + 90.0, 20.0, 0.0), SEED));
    follow(&mut e, guide);
    let mut off = 0.0_f64;
    let [whole, bearing] = distance_bearing(from, to);
    loop {
        let s = step(&mut e).sensors;
        assert!(e.ap.enabled, "it let go");
        let [gone, way] = distance_bearing(from, Geodetic { altitude: 0.0, ..s.location });
        if gone >= whole {
            return vec![("off the way, NM", off / NM, 0.1)];
        }
        if gone > 5.0 * NM {
            off = off.max((gone * (way - bearing).sin()).abs());
        }
    }
}

#[test]
#[ignore = "slow; must pass before a change to the guide lands"]
fn gate_8_direct_to_a_place_60_nm_off() {
    for model in [Trainer, Strips] {
        judged(model, &[20.0, 95.0, 275.0], |course| format!("on {course}°"), |course| direct(model, course));
    }
}

// -----------------------------------------------------------------------------------------------
// Gate 2, and what carries a flight on.

/// The first of the twenty, from 4 NM out and just under the slope, until it lets go.
fn short_approach(model: Model) -> (SimulationEngine, &'static Ils) {
    let ils = &TWENTY[0];
    let height = 4.0 * NM * (ils.angle * DEG).tan() - 60.0;
    let start = (ils.slope.1 + height, ils.course, 90.0);
    let mut e = flying(
        model,
        (ils.place(4.0 * NM, 30.0), ils.slope.1),
        start,
        (weather(ils.course + 90.0, 20.0, 8.0), SEED),
    );
    follow(&mut e, ils.guide(false));
    (e, ils)
}

/// A trainer following a line and its slope.
pub(crate) fn on_the_slope() -> SimulationEngine {
    let (mut e, ils) = short_approach(Trainer);
    follow(&mut e, ils.guide(true));
    step(&mut e);
    e
}

fn text(e: &SimulationEngine) -> String {
    format!("{:?} {:?}", e.state, e.ap)
}

#[test]
fn gate_2_an_approach_replays_and_resumes_on_the_slope() {
    let _admit = Admit::new();
    for model in [Trainer, Strips] {
        let (mut e, ils) = short_approach(model);
        let (mut kept, mut on_slope) = (None, 0);
        while e.ap.enabled {
            let s = step(&mut e).sensors;
            if e.ap.guide.is_some_and(|guide| guide.slope.is_none()) && ils.needles(&s).0[1] <= 0.0 {
                follow(&mut e, ils.guide(true));
            }
            on_slope += usize::from(e.ap.guide.is_some_and(|guide| guide.slope.is_some()));
            if on_slope == 3_000 && kept.is_none() {
                kept = Some((e.state.clone(), e.controls, e.ap, e.autopilot.clone()));
            }
        }
        let end = text(&e);
        let recording = e.recording().unwrap();
        // The start, the slope, and the pilot's nothing after that.
        assert!(recording.body.events.len() <= 3, "{} inputs", recording.body.events.len());
        let bytes = recording.to_bytes().unwrap();
        let decoded = Recording::from_bytes(&bytes, &model.aircraft()).unwrap();
        assert_eq!(decoded, recording);
        assert_eq!(decoded.to_bytes().unwrap(), bytes);
        for _ in 0..2 {
            let (mut again, _) = short_approach(model);
            let mut session = again.begin_replay(decoded.clone()).unwrap();
            while !matches!(session.advance(&mut again, 1_200).unwrap(), ReplayProgress::Complete(_)) {}
            assert_eq!(text(&again), end, "{model:?}, replayed");
        }
        let (state, controls, ap, autopilot) = kept.expect("on the slope for 25 s");
        let resumed = |ap: AutopilotCommand| {
            let (at, _) = short_approach(model);
            let mut on = SimulationEngine::from_state(
                at.environment.clone(),
                state.clone(),
                controls,
                model.aircraft(),
            )
            .unwrap();
            on.set_autopilot_law(Law::NEWEST).unwrap();
            (on.ap, on.autopilot, on.paused) = (ap, autopilot.clone(), false);
            for _ in 0..200_000 {
                if !on.ap.enabled {
                    break;
                }
                step(&mut on);
            }
            text(&on)
        };
        assert_eq!(resumed(ap), end, "{model:?}, resumed");
    }
}

/// Gate 3, in the engine and in a file.
#[test]
fn a_bad_guide_takes_no_tick_and_isn_t_loaded() {
    let (mut e, ils) = short_approach(Trainer);
    for _ in 0..10 {
        step(&mut e);
    }
    let recording = e.recording().unwrap();
    let before = (e.ticks(), text(&e));
    let good = ils.guide(true);
    let sloped = |change: &dyn Fn(&mut Slope)| {
        let mut slope = good.slope.unwrap();
        change(&mut slope);
        Guide { slope: Some(slope), ..good }
    };
    let bad = [
        Guide { latitude: f64::NAN, ..good },
        Guide { latitude: 1.6, ..good },
        Guide { longitude: f64::INFINITY, ..good },
        Guide { longitude: -3.2, ..good },
        Guide { course: f64::NAN, ..good },
        Guide { course: -0.1, ..good },
        Guide { course: 360.0, ..good },
        sloped(&|slope| slope.along = f64::NEG_INFINITY),
        sloped(&|slope| slope.elevation = f64::NAN),
        sloped(&|slope| slope.elevation = -1_000.1),
        sloped(&|slope| slope.elevation = 20_000.1),
        sloped(&|slope| slope.angle = f64::NAN),
        sloped(&|slope| slope.angle = 0.9),
        sloped(&|slope| slope.angle = 10.1),
    ];
    for guide in bad {
        let ap = e.ap;
        e.ap.guide = Some(guide);
        assert!(e.step().is_err(), "{guide:?}");
        e.ap = ap;
        assert_eq!((e.ticks(), text(&e)), before, "{guide:?}");
        let mut bad = recording.clone();
        bad.body.events[0].autopilot.guide = Some(guide);
        assert!(bad.validate(&e.aircraft).is_err(), "{guide:?}");
    }
    // A guide on the first law, which is what a header without one means.
    let mut old = recording.clone();
    old.header.autopilot_law = 1;
    assert!(recording.validate(&e.aircraft).is_ok());
    let refused = old.validate(&e.aircraft).unwrap_err().to_string();
    assert!(refused.contains("a guide on an autopilot's law that takes none"), "{refused}");
}

/// Gate 11's rule: the strips fail an approach that the trainer passes, so they aren't offered one.
#[test]
fn a_guide_is_offered_on_the_trainer_and_not_on_the_newer_models() {
    let offered = |model: Model, law| crate::guide::not_offered(&model.aircraft(), law).is_none();
    assert!(offered(Trainer, Law::FollowedAngle));
    assert!(!offered(GroundWind, Law::FollowedAngle) && !offered(Strips, Law::FollowedAngle));
    assert!(!offered(Trainer, Law::KeptAngle));
}

/// Gate 12: what a tick costs with a guide and without, on the trainer.
#[test]
#[ignore = "a measurement, for a release build on a quiet machine"]
fn gate_12_a_guide_costs_little() {
    let (e, ils) = short_approach(Trainer);
    let s = e.snapshot().unwrap().sensors;
    let guide = ils.guide(true);
    let timed = |of: &dyn Fn() -> f64| {
        let rounds = (0..21).map(|_| {
            let start = std::time::Instant::now();
            let mut sum = 0.0;
            for _ in 0..20_000 {
                sum += of();
            }
            std::hint::black_box(sum);
            start.elapsed().as_secs_f64() / 20_000.0 * 1e6
        });
        let mut rounds: Vec<f64> = rounds.collect();
        rounds.sort_by(f64::total_cmp);
        rounds[10]
    };
    let cost = timed(&|| {
        let followed = crate::guide::follow(std::hint::black_box(&guide), std::hint::black_box(&s));
        followed.bank + followed.climb.unwrap()
    });
    println!("following a guide with a slope takes {cost:.3} µs a tick of 2 allowed");
    assert!(cost <= 2.0);
}
