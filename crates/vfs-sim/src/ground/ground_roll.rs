//! M7 slice 4's ground-roll harness (docs/design/m7-calibration-ground-harness.md): the
//! handbook's short-field take-off and landing on slice 1's ground, on the legacy's air or the
//! strips', and the harness's gates. Test-only.
//!
//! The pilots, the scripts, the starts and the conditions are the acceptance harness's
//! (`crates/vfs-sim/tests/acceptance.rs`), ported statement for statement, its constants
//! unchanged and named: it's an integration test, so the crate can't call it. [`Ride::Bare`]
//! flies the port on the legacy evaluator's own ground, as the acceptance harness does, which is
//! how the port is checked against it.
use std::f64::consts::PI;

use vfs_core::{
    geodesy::{from_ecef, ned_basis},
    math::{DEG, Vec3, clamp, norm, scale, sub, unrotate},
    types::{
        AircraftDefinition, Controls, EnvironmentSnapshot, SensorFrame, SimulationState, Weather,
        neutral_controls, standard_weather,
    },
};

use super::taxi::{Taxi, tests as taxi_tests};
use crate::{
    aerodynamics::{evaluate_forces, mass_properties},
    aircraft::trainer,
    atmosphere::isa,
    dynamics::{PHYSICS_DT, advance},
    error::SimError,
    ground::pilot::{Pilot, Pose, pose},
    sensors::read_sensors,
    strips::flight::{Fault, StageMemory, capturing_stages, contact_mode, trim_strips, with_fault},
    trim::{InitialCondition, create_state},
};

const POUND: f64 = 0.45359237;
const FOOT: f64 = 0.3048;
const KNOT: f64 = 1852.0 / 3600.0;

/// The acceptance harness's `reference_c172s::poh`, the figures its techniques fly by.
mod poh {
    pub const GROSS_WEIGHT_LB: f64 = 2550.0;
    pub const STALL_KCAS_FLAPS_30_BANK0: f64 = 48.0;
    pub const TAKEOFF_GROUND_ROLL_FT: f64 = 960.0;
    pub const TAKEOFF_OVER_50FT_FT: f64 = 1630.0;
    pub const TAKEOFF_LIFTOFF_KIAS: f64 = 51.0;
    pub const TAKEOFF_AT_50FT_KIAS: f64 = 56.0;
    pub const TAKEOFF_FLAPS_DEG: f64 = 10.0;
    pub const LANDING_GROUND_ROLL_FT: f64 = 575.0;
}

/// The training take-off rows (m7-calibration.md: the POH row and the old held-out rows, all
/// already used): pressure altitude, ft, OAT, °C (None: standard), ground roll and distance over
/// 50 ft, ft.
const TAKEOFF_ROWS: [(f64, Option<f64>, f64, f64); 5] = [
    (0.0, None, poh::TAKEOFF_GROUND_ROLL_FT, poh::TAKEOFF_OVER_50FT_FT),
    (0.0, Some(0.0), 860.0, 1465.0),
    (0.0, Some(30.0), 1070.0, 1810.0),
    (4000.0, Some(0.0), 1235.0, 2120.0),
    (4000.0, Some(20.0), 1440.0, 2480.0),
];

/// The training landing rows: pressure altitude, ft, OAT, °C, and ground roll, ft.
const LANDING_ROWS: [(f64, Option<f64>, f64); 6] = [
    (0.0, None, poh::LANDING_GROUND_ROLL_FT),
    (0.0, Some(0.0), 545.0),
    (0.0, Some(40.0), 625.0),
    (4000.0, Some(10.0), 655.0),
    (8000.0, Some(0.0), 735.0),
    (8000.0, Some(40.0), 840.0),
];

const LAT: f64 = 40.0 * DEG;
const LON: f64 = -75.0 * DEG;
/// The take-off's settle on the brakes, s.
const STATIC_SETTLE_S: f64 = 5.0;
/// The acceptance harness's turbulence seed. The air is still, but the legacy's stall buffet
/// takes its phase from it.
const SEED: u32 = 1;
/// `sensors::read_sensors`'s weight on the wheels: any strut's load over this, N.
const WEIGHT_ON_WHEELS_N: f64 = 50.0;
/// The residual gate, m/s.
const RESIDUAL_MPS: f64 = 1e-6;

/// The handbook's reference configuration: 2550 lb with full usable fuel.
fn poh_aircraft() -> AircraftDefinition {
    let mut a = trainer();
    let gross = poh::GROSS_WEIGHT_LB * POUND;
    a.payload_mass = gross - a.empty_mass - a.fuel_capacity;
    a
}

fn msl_for_pressure_altitude(pressure_altitude_m: f64, temperature_delta: f64) -> f64 {
    let target = isa(pressure_altitude_m, 0.0).pressure;
    let mut low = -1000.0;
    let mut high = 20000.0;
    for _ in 0..50 {
        let middle = (low + high) / 2.0;
        if isa(middle, temperature_delta).pressure > target {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) / 2.0
}

fn oat_deviation(altitude_ft: f64, oat_c: f64) -> f64 {
    const CELSIUS_TO_KELVIN: f64 = 273.15;
    oat_c + CELSIUS_TO_KELVIN - isa(altitude_ft * FOOT, 0.0).temperature
}

/// A row's conditions: its field's height, m, and its weather.
fn conditions(altitude_ft: f64, oat_c: Option<f64>) -> (f64, Weather) {
    let temperature_delta = oat_c.map_or(0.0, |oat| oat_deviation(altitude_ft, oat));
    let elevation = msl_for_pressure_altitude(altitude_ft * FOOT, temperature_delta);
    (elevation, Weather { temperature_delta, ..standard_weather() })
}

/// `Flight::on_ground`: parked heading east at the attitude that puts all wheels on the ground.
fn on_ground(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    elevation: f64,
    drop_m: f64,
    extra_pitch_deg: f64,
) -> Result<SimulationState, SimError> {
    let cg = mass_properties(a, a.fuel_capacity).cg;
    let nose = &a.gear[0];
    let left = &a.gear[1];
    let nose_bottom = nose.position[2] - cg[2] + nose.radius;
    let main_bottom = left.position[2] - cg[2] + left.radius;
    let pitch = (main_bottom - nose_bottom).atan2(nose.position[0] - left.position[0]);
    let height = main_bottom * pitch.cos() + (left.position[0] - cg[0]) * pitch.sin();
    let mut state = create_state(
        a,
        env,
        &InitialCondition {
            lat: LAT,
            lon: LON,
            altitude_msl: elevation + height + drop_m,
            heading: 90.0 * DEG,
            airspeed: 0.0,
            fuel: None,
            flight_path: None,
        },
        pitch + extra_pitch_deg * DEG,
    )?;
    state.rpm = 700.0;
    Ok(state)
}

/// The landing's start: dropped 0.15 m, 2° nose-up, flaps 30, 900 rpm, at 1.1 times the
/// flaps-30 stall's EAS.
fn flare(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    elevation: f64,
) -> Result<SimulationState, SimError> {
    let mut state = on_ground(a, env, elevation, 0.15, 2.0)?;
    state.surfaces = [0.0, 0.0, 0.0, a.limits.flaps];
    state.rpm = 900.0;
    let controls = Controls { flaps: 1.0, ..neutral_controls() };
    let density = evaluate_forces(&state, &controls, env, a)?.atmosphere.density;
    let flare_eas = 1.1 * poh::STALL_KCAS_FLAPS_30_BANK0 * KNOT;
    let flare_tas = flare_eas * (1.225 / density).sqrt();
    let q = state.attitude;
    let forward = [
        1.0 - 2.0 * (q[2] * q[2] + q[3] * q[3]),
        2.0 * (q[1] * q[2] + q[0] * q[3]),
        2.0 * (q[1] * q[3] - q[0] * q[2]),
    ];
    state.velocity = scale(forward, flare_tas);
    Ok(state)
}

/// What flies: the taxi's prototype on its air, or the legacy evaluator on its own ground.
#[derive(Clone)]
enum Ride {
    Taxi(Box<Taxi>),
    Bare(Box<Bare>),
}

/// The acceptance harness's own flight: `dynamics::advance` on its aircraft.
#[derive(Clone)]
struct Bare {
    state: SimulationState,
    env: EnvironmentSnapshot,
    aircraft: AircraftDefinition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Provider {
    /// The acceptance harness's own model, ground included: the port's check.
    Bare,
    Legacy,
    Strips,
}

/// A flight under the acceptance harness's pilots.
#[derive(Clone)]
struct Flight {
    ride: Ride,
    controls: Controls,
    ticks: usize,
    /// The struts' normal forces at the last tick's last substep, N; none out of contact mode.
    loads: [f64; 3],
    residual: f64,
    /// Each tick's public state and memories, as bits (R5).
    trace: Vec<String>,
}

type Outcome<T> = Result<T, String>;

impl Flight {
    fn new(
        provider: Provider,
        elevation: f64,
        weather: Weather,
        start: impl FnOnce(&AircraftDefinition, &EnvironmentSnapshot) -> Result<SimulationState, SimError>,
    ) -> Self {
        let taxi = Taxi::without_systems(poh_aircraft(), elevation, weather, SEED, start).unwrap();
        let ride = match provider {
            Provider::Bare => {
                Ride::Bare(Box::new(Bare { state: taxi.legacy, env: taxi.env, aircraft: taxi.aircraft }))
            }
            Provider::Legacy => Ride::Taxi(Box::new(taxi)),
            Provider::Strips => Ride::Taxi(Box::new(taxi.on_strips().unwrap())),
        };
        Self {
            ride,
            controls: neutral_controls(),
            ticks: 0,
            loads: [0.0; 3],
            residual: 0.0,
            trace: Vec::new(),
        }
    }

    fn halved(mut self) -> Self {
        if let Ride::Taxi(taxi) = &mut self.ride {
            taxi.substeps = 8;
        }
        self
    }

    fn state(&self) -> &SimulationState {
        match &self.ride {
            Ride::Taxi(taxi) => &taxi.legacy,
            Ride::Bare(bare) => &bare.state,
        }
    }

    fn at(&self) -> String {
        format!("at {:.3} s", self.ticks as f64 / 120.0)
    }

    fn tick(&mut self) -> Outcome<()> {
        let at = self.at();
        match &mut self.ride {
            Ride::Taxi(taxi) => {
                let h = PHYSICS_DT / taxi.substeps as f64;
                let substeps = taxi.tick(&self.controls).map_err(|e| format!("the tick {at}: {e:?}"))?;
                self.loads = substeps
                    .last()
                    .map_or([0.0; 3], |(_, limits)| std::array::from_fn(|i| limits[i].normal_impulse_ns / h));
                self.residual = substeps.iter().fold(self.residual, |r, (d, _)| r.max(d.residual_mps));
                let live = taxi.live.as_ref().unwrap();
                let words: Vec<u64> =
                    crate::dynamics::pack(&taxi.legacy).iter().map(|v| v.to_bits()).collect();
                self.trace.push(format!(
                    "{words:x?} {} {:?} {:?}",
                    taxi.legacy.contact_mode, live.memory, live.strips
                ));
            }
            Ride::Bare(bare) => {
                bare.state = advance(&bare.state, &self.controls, &bare.env, &bare.aircraft, PHYSICS_DT)
                    .map_err(|e| e.to_string())?;
            }
        }
        self.ticks += 1;
        if self.state().crashed {
            return Err(format!("crashed {}", self.at()));
        }
        Ok(())
    }

    fn fly(&mut self, seconds: f64) -> Outcome<()> {
        for _ in 0..(seconds * 120.0).round() as usize {
            self.tick()?;
        }
        Ok(())
    }

    fn fly_until(
        &mut self,
        condition: impl Fn(&Self) -> bool,
        limit_seconds: f64,
        mut pilot: impl FnMut(&mut Self),
    ) -> Outcome<()> {
        for _ in 0..(limit_seconds * 120.0).round() as usize {
            if condition(self) {
                return Ok(());
            }
            pilot(self);
            self.tick()?;
        }
        Err(format!("condition not reached within {limit_seconds} s, {}", self.at()))
    }

    /// `read_sensors` on the tick's public state. On the taxi the struts' loads are the tick's
    /// last substep's, and the weight on the wheels is read from them by the sensors' own rule.
    fn sensors(&self) -> SensorFrame {
        match &self.ride {
            Ride::Taxi(taxi) => {
                let mut s = read_sensors(&taxi.legacy, &self.controls, &taxi.env, &taxi.aircraft).unwrap();
                s.gear_loads = self.loads;
                s.weight_on_wheels = self.loads.iter().any(|v| *v > WEIGHT_ON_WHEELS_N);
                s
            }
            Ride::Bare(bare) => read_sensors(&bare.state, &self.controls, &bare.env, &bare.aircraft).unwrap(),
        }
    }

    fn earth_relative_rates(&self) -> Vec3 {
        let s = self.state();
        sub(s.omega, unrotate(s.attitude, [0.0, 0.0, 7.292115e-5]))
    }

    fn distance_from(&self, start: Vec3) -> f64 {
        norm(sub(self.state().position, start))
    }

    fn speed(&self) -> f64 {
        norm(self.state().velocity)
    }

    fn sink(&self) -> f64 {
        let s = self.state();
        let at = from_ecef(s.position);
        let down = ned_basis(at.lat, at.lon)[2];
        s.velocity.iter().zip(down).map(|(v, d)| v * d).sum()
    }
}

/// The acceptance harness's `PitchPilot`.
struct PitchPilot {
    base_elevator: f64,
    integral: f64,
}

impl PitchPilot {
    fn elevator(&mut self, flight: &Flight, target_pitch: f64) -> f64 {
        let error = target_pitch - flight.sensors().pitch;
        self.integral = clamp(self.integral + error / 120.0, -0.5, 0.5);
        let pitch_rate = flight.earth_relative_rates()[1];
        clamp(self.base_elevator + 3.0 * error + 1.2 * self.integral - 1.2 * pitch_rate, -1.0, 1.0)
    }
}

/// Its `SpeedPilot`: the speed hold, on IAS.
struct SpeedPilot {
    pitch: PitchPilot,
    target_mps: f64,
    reference_pitch: f64,
    integral: f64,
}

impl SpeedPilot {
    fn new(target_mps: f64, reference_pitch: f64, base_elevator: f64) -> Self {
        let pitch = PitchPilot { base_elevator, integral: 0.0 };
        Self { pitch, target_mps, reference_pitch, integral: 0.0 }
    }

    fn elevator(&mut self, flight: &Flight) -> f64 {
        let error = flight.sensors().ias - self.target_mps;
        self.integral = clamp(self.integral + error / 120.0, -8.0, 8.0);
        let target = self.reference_pitch + clamp(0.02 * error + 0.002 * self.integral, -0.35, 0.35);
        self.pitch.elevator(flight, target)
    }
}

/// Its `WingLeveler`, from neutral.
fn level_wings(flight: &mut Flight) {
    let s = flight.sensors();
    let [roll_rate, _, yaw_rate] = flight.earth_relative_rates();
    flight.controls.aileron = clamp(-1.2 * s.roll - 0.35 * roll_rate, -1.0, 1.0);
    flight.controls.rudder = clamp(2.5 * s.beta - 0.6 * yaw_rate, -1.0, 1.0);
}

/// Its `RunwayPilot`, on heading 90.
fn hold_runway(flight: &mut Flight) {
    let heading = flight.sensors().heading;
    let yaw_rate = flight.earth_relative_rates()[2];
    let error = (((90.0 - heading + 540.0) % 360.0) - 180.0) * (PI / 180.0);
    flight.controls.rudder = clamp(2.5 * error - 0.5 * yaw_rate, -1.0, 1.0);
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TakeOff {
    roll_ft: f64,
    over_50_ft: f64,
    lift_off_kias: f64,
    at_50_kias: f64,
    rpm: f64,
    residual: f64,
}

/// `short_field_takeoff`: flaps 10, brakes held through a settle, then full throttle for 5 s;
/// the brakes released, the elevator neutral to 51 KIAS, then the speed hold for 56 KIAS.
fn take_off(flight: &mut Flight) -> Outcome<TakeOff> {
    (flight.controls.brake_left, flight.controls.brake_right) = (1.0, 1.0);
    flight.controls.flaps = poh::TAKEOFF_FLAPS_DEG / 30.0;
    flight.fly(STATIC_SETTLE_S)?;
    flight.controls.throttle = 1.0;
    flight.fly(5.0)?;
    let start_agl = flight.sensors().agl;
    let start = flight.state().position;
    let rpm = flight.state().rpm;
    (flight.controls.brake_left, flight.controls.brake_right) = (0.0, 0.0);
    let mut speed = SpeedPilot::new(poh::TAKEOFF_AT_50FT_KIAS * KNOT, 8.0 * DEG, 0.1);
    let mut fly = |f: &mut Flight| {
        let s = f.sensors();
        f.controls.elevator = if s.ias < poh::TAKEOFF_LIFTOFF_KIAS * KNOT { 0.0 } else { speed.elevator(f) };
        if s.weight_on_wheels {
            hold_runway(f);
        } else {
            level_wings(f);
        }
    };
    flight.fly_until(|f| !f.sensors().weight_on_wheels, 60.0, &mut fly)?;
    let roll_ft = flight.distance_from(start) / FOOT;
    let lift_off_kias = flight.sensors().ias / KNOT;
    flight.fly_until(|f| f.sensors().agl - start_agl > 50.0 * FOOT, 60.0, &mut fly)?;
    Ok(TakeOff {
        roll_ft,
        over_50_ft: flight.distance_from(start) / FOOT,
        lift_off_kias,
        at_50_kias: flight.sensors().ias / KNOT,
        rpm,
        residual: flight.residual,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Landing {
    roll_ft: f64,
    touchdown_kias: f64,
    sink_mps: f64,
    rest_s: f64,
    residual: f64,
}

/// `short_field_landing_roll_ft`: from the end of the flare to rest, the flaps up, full brakes
/// and full aft elevator once the nose is down.
fn land(flight: &mut Flight) -> Outcome<Landing> {
    flight.controls.flaps = 1.0;
    flight.fly_until(|f| f.sensors().weight_on_wheels, 6.0, |_| {})?;
    let touchdown = flight.state().position;
    let (touchdown_kias, sink_mps) = (flight.sensors().ias / KNOT, flight.sink());
    flight.fly_until(|f| f.sensors().gear_loads[0] > 100.0, 6.0, hold_runway)?;
    flight.controls.flaps = 0.0;
    (flight.controls.brake_left, flight.controls.brake_right) = (1.0, 1.0);
    flight.controls.elevator = 1.0;
    flight.fly_until(|f| f.speed() < 0.3, 60.0, hold_runway)?;
    Ok(Landing {
        roll_ft: flight.distance_from(touchdown) / FOOT,
        touchdown_kias,
        sink_mps,
        rest_s: flight.ticks as f64 / 120.0,
        residual: flight.residual,
    })
}

fn take_off_row(provider: Provider, altitude_ft: f64, oat_c: Option<f64>) -> Flight {
    let (elevation, weather) = conditions(altitude_ft, oat_c);
    Flight::new(provider, elevation, weather, |a, env| on_ground(a, env, elevation, 0.0, 0.0))
}

fn landing_row(provider: Provider, altitude_ft: f64, oat_c: Option<f64>) -> Flight {
    let (elevation, weather) = conditions(altitude_ft, oat_c);
    Flight::new(provider, elevation, weather, |a, env| flare(a, env, elevation))
}

/// Items 7 and 8's taxis on the strips: the trainer without systems, 144 kg of fuel, on their
/// plane; the take-off from `Taxi::new`'s start.
fn item_7() -> Taxi {
    let start = Taxi::new(0.0, 144.0, [0.0; 2]).unwrap().legacy;
    Taxi::without_systems(trainer(), 0.0, Weather::default(), start.rng, |_, _| Ok(start))
        .unwrap()
        .on_strips()
        .unwrap()
}

/// The landing's start: `trim_strips`'s trim at 55 kt and 30 m, its memory with it.
fn item_8() -> Taxi {
    let mut taxi = item_7();
    let initial = InitialCondition {
        lat: LAT,
        lon: LON,
        altitude_msl: 30.0,
        airspeed: 55.0 * KNOT,
        fuel: Some(144.0),
        ..Default::default()
    };
    let harness = taxi.live.as_ref().unwrap().strips.as_ref().unwrap().harness.clone();
    let (flight, _, _) = trim_strips(&harness, &taxi.env, &initial, 0.0, &mut harness.scratch()).unwrap();
    let memory = taxi.live.as_ref().unwrap().memory.clone();
    taxi.resume(flight.state, memory).unwrap();
    taxi.live.as_mut().unwrap().strips.as_mut().unwrap().memory = flight.memory;
    taxi
}

fn lags(taxi: &Taxi) -> vfs_core::flight_model::StripAerodynamicsState {
    taxi.live.as_ref().unwrap().strips.as_ref().unwrap().memory.clone()
}

/// Everything a failed tick must leave: the public state, the ground memory, the strips' memory
/// and the integrator's state, as bits.
fn everything(taxi: &Taxi) -> String {
    let words: Vec<u64> = crate::dynamics::pack(&taxi.legacy)
        .iter()
        .chain([&taxi.legacy.time])
        .chain(&taxi.state.velocity)
        .chain(&[taxi.state.caster_angle, taxi.state.linkage_angle])
        .map(|v| v.to_bits())
        .collect();
    let l = lags(taxi);
    let lags: Vec<u64> = l.tail_downwash_mps.iter().chain(&l.fin_sidewash_mps).map(|v| v.to_bits()).collect();
    format!(
        "{words:x?} {lags:x?} {} {} {:?} {:?}",
        taxi.legacy.contact_mode,
        taxi.legacy.crashed,
        taxi.live.as_ref().unwrap().memory,
        taxi.state.modes
    )
}

/// The shared decision at its boundaries, entering and leaving, and production's own
/// (`dynamics::advance_core`) beside it on either side of 2 and 3 m.
#[test]
fn the_contact_mode_decision_is_productions() {
    assert!(contact_mode(false, 1.999_999) && !contact_mode(false, 2.0));
    assert!(contact_mode(true, 2.999_999) && !contact_mode(true, 3.0));
    let taxi = item_7();
    for was in [false, true] {
        for height in [1.9, 1.999, 2.001, 2.1, 2.9, 2.999, 3.001, 3.1] {
            let start = InitialCondition {
                lat: LAT,
                lon: LON,
                altitude_msl: height,
                airspeed: 30.0,
                fuel: Some(144.0),
                ..Default::default()
            };
            let mut s = create_state(&taxi.aircraft, &taxi.env, &start, 0.0).unwrap();
            s.contact_mode = was;
            let agl = pose(&s, &taxi.env).height;
            let next = advance(&s, &neutral_controls(), &taxi.env, &taxi.aircraft, PHYSICS_DT).unwrap();
            assert_eq!(contact_mode(was, agl), next.contact_mode, "was {was}, {height} m");
        }
    }
}

/// A tick across the switch reads the lags as the tick before left them, bit for bit at every
/// evaluation, and leaves `advance` toward the targets at its accepted state: into contact mode
/// on item 8's landing and out of it on the take-off.
#[test]
fn the_strips_memory_carries_across_the_switch_both_ways() {
    fn crossing(mut taxi: Taxi, into: bool, mut script: impl FnMut(&Pose, f64) -> Controls) -> usize {
        for tick in 0..70 * 120 {
            let p = pose(&taxi.legacy, &taxi.env);
            let controls = script(&p, tick as f64 / 120.0);
            let (was, before) = (taxi.legacy.contact_mode, lags(&taxi));
            let (result, stages) = capturing_stages(|| taxi.tick(&controls));
            result.unwrap();
            let now = taxi.legacy.contact_mode;
            // Every tick's evaluations read the memory at the tick's start; the switch's too.
            let expected =
                StageMemory { tail: before.tail_downwash_mps.clone(), fin: before.fin_sidewash_mps.clone() };
            assert!(stages.iter().all(|m| *m == expected), "tick {tick} read another memory");
            assert_eq!(stages.len(), 4, "tick {tick}");
            if was != now && now == into && tick > 0 {
                let air = taxi.live.as_ref().unwrap().strips.as_ref().unwrap();
                let after = air.advanced_from(&before, &taxi.env, &taxi.legacy, &controls, PHYSICS_DT);
                assert_eq!(after, lags(&taxi), "tick {tick}'s memory isn't the rule's");
                // The next tick, on the other path from the last, reads what this one left.
                let left = lags(&taxi);
                let (result, stages) = capturing_stages(|| taxi.tick(&controls));
                result.unwrap();
                let expected = StageMemory { tail: left.tail_downwash_mps, fin: left.fin_sidewash_mps };
                assert!(stages.iter().all(|m| *m == expected));
                return tick;
            }
        }
        panic!("the switch never came");
    }
    let mut pilot = Pilot::default();
    let into = crossing(item_8(), true, |p, t| pilot.land(p, t));
    let mut pilot = Pilot::default();
    let out = crossing(item_7(), false, |p, t| pilot.take_off(p, t));
    eprintln!("into contact mode at tick {into}, out of it at tick {out}");
}

/// A strips failure at any contact substep, or in the targets after them, goes out through the
/// tick with its text and leaves the public state, the ground memory and the strips' memory as
/// they were; the tick then runs as if it hadn't been tried.
#[test]
fn a_strips_failure_in_contact_restores_all_three_memories() {
    for substeps in [4, 8] {
        let mut taxi = item_7();
        taxi.substeps = substeps;
        let controls = Controls { throttle: 1.0, ..neutral_controls() };
        for _ in 0..240 {
            taxi.tick(&controls).unwrap();
        }
        assert!(taxi.legacy.contact_mode && taxi.ground_speed() > 1.0);
        let before = everything(&taxi);
        let mut twin = taxi.clone();
        twin.tick(&controls).unwrap();
        for fault in (1..=substeps as u8).map(Fault::Stage).chain([Fault::Targets]) {
            let failed = with_fault(fault, || taxi.tick(&controls));
            let text = format!("{:?}", failed.expect_err("the planted failure"));
            assert!(text.contains(&format!("{fault:?}")), "{text}");
            assert_eq!(everything(&taxi), before, "{fault:?} changed something");
        }
        taxi.tick(&controls).unwrap();
        assert_eq!(everything(&taxi), everything(&twin));
    }
}

/// R1, for items 7 and 8: on the legacy's air the prototype gives the digits recorded in
/// docs/design/m7-adapter-prototype.md. (The existing taxi gates run unchanged beside it.)
#[test]
fn r1_the_legacy_provider_reproduces_items_7_and_8() {
    let mut taxi = Taxi::live(0.0, 144.0, [0.0; 2]).unwrap();
    let start = pose(&taxi.legacy, &taxi.env).height;
    let mut pilot = Pilot::default();
    let flight = taxi_tests::prototype_flight(
        &mut taxi,
        70.0,
        |p, t| pilot.take_off(p, t),
        |p, _| p.height - start >= 15.24,
    );
    assert_eq!(
        flight.take_off(start),
        "lift-off at 36.55 s and 35.2 m/s after a 486 m roll; 50 ft at 45.88 s; pitch 8.3 deg, heading -1.55 deg there"
    );
    let (mut taxi, _) = taxi_tests::landing();
    let mut pilot = Pilot::default();
    let flight = taxi_tests::prototype_flight(
        &mut taxi,
        120.0,
        |p, t| pilot.land(p, t),
        |p, t| t > 5.0 && p.speed < 0.3,
    );
    assert_eq!(
        flight.landing(pilot.touchdown),
        "touchdown at 15.81 s, 27.2 m/s, sink up to 1.09 m/s, pitch 4.2 deg; 0.30 m/s after 34.13 s and a 247 m roll, heading -0.03 deg; crashed false"
    );
}

/// R3's take-off: item 7's script on the strips.
#[test]
#[ignore = "a gate; run by hand, once, its output committed before it's read"]
fn r3_the_take_off_flies_on_the_strips() {
    let mut taxi = item_7();
    let start = pose(&taxi.legacy, &taxi.env).height;
    let climbed = |p: &Pose, _: f64| p.height - start >= 15.24;
    let mut pilot = Pilot::default();
    let flight = taxi_tests::prototype_flight(&mut taxi, 70.0, |p, t| pilot.take_off(p, t), climbed);
    let switches = flight.contact.windows(2).filter(|w| w[0] != w[1]).count();
    eprintln!(
        "strips: {}; contact mode switches {switches}; residual {:.1e} m/s; {:.0} rpm at the end",
        flight.take_off(start),
        flight.residual,
        taxi.legacy.rpm
    );
    assert!(flight.residual <= RESIDUAL_MPS && !flight.crashed);
    assert!(flight.poses.iter().any(|p| p.height - start >= 15.24), "no 50 ft within 70 s");
    assert!(flight.contact[0] && switches == 1, "contact mode ends once");
    let ends = flight.contact.iter().position(|&c| !c).unwrap();
    assert!(flight.clear[ends..].iter().all(|&c| c), "a mode bit set after contact mode ended");
}

/// R3's landing: item 8's script on the strips, from the strips' trim.
#[test]
#[ignore = "a gate; run by hand, once, its output committed before it's read"]
fn r3_the_landing_flies_on_the_strips() {
    let mut taxi = item_8();
    let mut pilot = Pilot::default();
    let at_rest = |p: &Pose, t: f64| t > 5.0 && p.speed < 0.3;
    let flight = taxi_tests::prototype_flight(&mut taxi, 120.0, |p, t| pilot.land(p, t), at_rest);
    let switches = flight.contact.windows(2).filter(|w| w[0] != w[1]).count();
    eprintln!(
        "strips: {}; contact mode switches {switches}; residual {:.1e} m/s; past travel {}; {:.0} rpm at the end",
        flight.landing(pilot.touchdown),
        flight.residual,
        flight.past_travel,
        taxi.legacy.rpm
    );
    assert!(flight.residual <= RESIDUAL_MPS && !flight.crashed);
    assert!(!flight.contact[0] && switches == 1, "contact mode begins once and never ends");
    assert!(flight.poses.last().is_some_and(|p| p.speed < 0.3), "not at rest within 120 s");
}

/// R4: the POH's sea-level take-off on the strips, at the contact step and at half of it: the
/// ground roll agrees to 0.5%.
#[test]
#[ignore = "a gate; run by hand, once, its output committed before it's read"]
fn r4_the_contact_step_converges() {
    let whole = take_off(&mut take_off_row(Provider::Strips, 0.0, None)).unwrap();
    let half = take_off(&mut take_off_row(Provider::Strips, 0.0, None).halved()).unwrap();
    let change = half.roll_ft / whole.roll_ft - 1.0;
    eprintln!("4 substeps: {whole:?}\n8 substeps: {half:?}\nground roll {change:+.3e}");
    assert!(change.abs() <= 0.005, "{change}");
    assert!(whole.residual <= RESIDUAL_MPS && half.residual <= RESIDUAL_MPS);
}

/// R5: two runs give byte-identical outputs, every tick's state and memories included.
#[test]
#[ignore = "a gate; run by hand, once, its output committed before it's read"]
fn r5_two_runs_are_byte_identical() {
    use sha2::{Digest, Sha256};
    let run = || {
        let (mut up, mut down) =
            (take_off_row(Provider::Strips, 0.0, None), landing_row(Provider::Strips, 0.0, None));
        let printed = format!("{:?} {:?}", take_off(&mut up), land(&mut down));
        let mut hash = Sha256::new();
        for line in up.trace.iter().chain(&down.trace) {
            hash.update(line.as_bytes());
        }
        (printed, up.trace.len() + down.trace.len(), format!("{:x}", hash.finalize()))
    };
    let (first, second) = (run(), run());
    eprintln!("{} ticks, trace {}", first.1, first.2);
    assert_eq!(first, second);
}

/// The port against the acceptance harness: the same scripts on the legacy evaluator's own
/// ground land in the acceptance suite's tolerances on every training row, as they do there. The
/// distances were also compared with the acceptance harness's own, digit for digit, by hand (the
/// note's "As committed").
#[test]
fn the_port_flies_the_acceptance_rows() {
    for (altitude_ft, oat_c, roll_ft, over_50_ft) in TAKEOFF_ROWS {
        let t = take_off(&mut take_off_row(Provider::Bare, altitude_ft, oat_c)).unwrap();
        eprintln!("PORT take-off {altitude_ft} {oat_c:?} {:?} {:?}", t.roll_ft, t.over_50_ft);
        assert!((t.roll_ft / roll_ft - 1.0).abs() < 0.1);
        assert!((t.over_50_ft / over_50_ft - 1.0).abs() < 0.15);
    }
    for (altitude_ft, oat_c, roll_ft) in LANDING_ROWS {
        let l = land(&mut landing_row(Provider::Bare, altitude_ft, oat_c)).unwrap();
        eprintln!("PORT landing {altitude_ft} {oat_c:?} {:?}", l.roll_ft);
        assert!((l.roll_ft / roll_ft - 1.0).abs() < 0.15);
    }
}

/// The reported run (section 4, "Reported, not gated"): each training row's distances on both
/// providers, beside the handbook's, at the estimates.
#[test]
#[ignore = "the reported run; by hand, once, after the gates, its output committed before it's read"]
fn reported_rows() {
    let oat = |o: Option<f64>| o.map_or("ISA".to_owned(), |o| format!("{o} C"));
    let share = |x: f64, book: f64| format!("{x:.0} ft ({:+.1}%)", (x / book - 1.0) * 100.0);
    for provider in [Provider::Legacy, Provider::Strips] {
        for (altitude_ft, oat_c, roll, over) in TAKEOFF_ROWS {
            let row = format!("{provider:?} take-off, {altitude_ft} ft, {}", oat(oat_c));
            match take_off(&mut take_off_row(provider, altitude_ft, oat_c)) {
                Ok(t) => eprintln!(
                    "{row}: roll {} of {roll}; over 50 ft {} of {over}; lift-off {:.1} KIAS, {:.1} KIAS at 50 ft; {:.0} rpm at release; residual {:.1e} m/s",
                    share(t.roll_ft, roll),
                    share(t.over_50_ft, over),
                    t.lift_off_kias,
                    t.at_50_kias,
                    t.rpm,
                    t.residual
                ),
                Err(why) => eprintln!("{row}: FAILED, {why}"),
            }
        }
        for (altitude_ft, oat_c, roll) in LANDING_ROWS {
            let row = format!("{provider:?} landing, {altitude_ft} ft, {}", oat(oat_c));
            match land(&mut landing_row(provider, altitude_ft, oat_c)) {
                Ok(l) => eprintln!(
                    "{row}: roll {} of {roll}; touchdown {:.1} KIAS, sink {:.2} m/s; at rest at {:.2} s; residual {:.1e} m/s",
                    share(l.roll_ft, roll),
                    l.touchdown_kias,
                    l.sink_mps,
                    l.rest_s,
                    l.residual
                ),
                Err(why) => eprintln!("{row}: FAILED, {why}"),
            }
        }
    }
}
