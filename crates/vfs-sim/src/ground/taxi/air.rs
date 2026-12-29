//! The ground-roll harness's gates and its reported rows (docs/design/m7-calibration-ground-harness.md,
//! with its "Before code" section as approved): the taxi's prototype tick on the strips' air, the
//! acceptance harness's techniques ported onto it, and gates R2 to R5. Gate R1 is the taxi's own
//! tests, with `r1_the_legacy_air_flies_checks_7_and_8_as_recorded` among them. Test-only.
use super::*;
use crate::{
    ground::pilot::{Pilot, Pose, pose},
    handbook::{
        FOOT, Flown, GROSS_WEIGHT_LB, KNOT, LAT_DEG, LON_DEG, RunwayPilot, SpeedPilot, WingLeveler,
        msl_for_pressure_altitude, oat_deviation, poh_aircraft, weighing,
    },
    sensors::read_sensors,
    stance::{Watch, Wear, version_1, worn},
    strips::{
        flight::trim_strips,
        wheels::{VERSION, version_2},
    },
};
use vfs_core::{
    math::norm,
    types::{SensorFrame, neutral_controls},
};

mod fit;

/// The acceptance harness's handbook figures for the field rows (`tests/acceptance.rs`,
/// `reference_c172s`), ported verbatim: it's an integration test, so the crate can't call it.
mod reference {
    /// Figure 5-3, page 5-12: power off, most rearward CG, KCAS.
    pub const STALL_KCAS_FLAPS_30_BANK0: f64 = 48.0;
    /// Page iii, short-field technique. Lift-off 51 KIAS, 56 KIAS at 50 ft, flaps 10 (page 5-14).
    pub const TAKEOFF_GROUND_ROLL_FT: f64 = 960.0;
    pub const TAKEOFF_OVER_50FT_FT: f64 = 1630.0;
    pub const TAKEOFF_LIFTOFF_KIAS: f64 = 51.0;
    pub const TAKEOFF_AT_50FT_KIAS: f64 = 56.0;
    pub const TAKEOFF_FLAPS_DEG: f64 = 10.0;
    /// Page iii, short-field technique: flaps 30, power off, maximum braking, 61 KIAS at 50 ft.
    pub const LANDING_GROUND_ROLL_FT: f64 = 575.0;
    /// Figure 5-4, page 5-14: (altitude_ft, oat_c, ground_roll_ft, over_50ft_ft).
    pub const HELD_OUT_TAKEOFF: [(f64, f64, f64, f64); 4] = [
        (0.0, 0.0, 860.0, 1465.0),
        (0.0, 30.0, 1070.0, 1810.0),
        (4000.0, 0.0, 1235.0, 2120.0),
        (4000.0, 20.0, 1440.0, 2480.0),
    ];
    /// Short Field Landing Distance table, Section 5: (altitude_ft, oat_c, ground_roll_ft).
    pub const HELD_OUT_LANDING: [(f64, f64, f64); 5] = [
        (0.0, 0.0, 545.0),
        (0.0, 40.0, 625.0),
        (4000.0, 10.0, 655.0),
        (8000.0, 0.0, 735.0),
        (8000.0, 40.0, 840.0),
    ];
    /// The acceptance harness's settle on the brakes, s.
    pub const STATIC_SETTLE_S: f64 = 5.0;
}
use reference::*;

/// A row's conditions: pressure altitude, ft, the deviation from ISA, K (`FieldConditions`), and the
/// weight, lb.
#[derive(Clone, Copy, Debug)]
pub(super) struct Field {
    pub pressure_altitude_ft: f64,
    pub temperature_delta: f64,
    pub weight_lb: f64,
}

/// Sea level on a standard day at the handbook's weight.
impl Default for Field {
    fn default() -> Self {
        Self { pressure_altitude_ft: 0.0, temperature_delta: 0.0, weight_lb: GROSS_WEIGHT_LB }
    }
}

impl Field {
    /// The take-off's KIAS at the lift-off and at 50 ft, by the figure for its weight.
    fn take_off_kias(&self) -> Result<[f64; 2], String> {
        match self.weight_lb {
            GROSS_WEIGHT_LB => Ok([TAKEOFF_LIFTOFF_KIAS, TAKEOFF_AT_50FT_KIAS]),
            2400.0 => Ok([48.0, 54.0]),
            2200.0 => Ok([44.0, 50.0]),
            other => Err(format!("the handbook has no take-off at {other} lb")),
        }
    }
}

impl Taxi {
    /// This taxi, on an aircraft without systems, ticking through the adapter prototype on the
    /// legacy air (items 1 and 2), its memory at rest from its state. [`Taxi::with_strips`] then
    /// gives it the strips' air at its start.
    ///
    /// Checks 7 and 8 fly the systems trainer, whose ticks pass the running systems command:
    /// master switches and avionics on, both magnetos, the mixture rich, the fuel selector on
    /// both tanks, the starter released and the parking brake off. The trainer without systems
    /// has none of these: its engine runs on the throttle and the shaft's speed alone, with fuel
    /// aboard, and its brakes are the pedals'. So the `None` path starts with the same engine
    /// state as check 7 or 8 when its shaft turns: `create_state`'s 2400 rpm (check 7's start
    /// and the handbook rows' 700 or 900 rpm are set by their scripts), or the strips' trim's
    /// (check 8). Its one difference: with the throttle fully closed the engine stops rather
    /// than idling, as `ground::pilot` notes.
    pub(super) fn prototype(mut self) -> Result<Self, FlightError> {
        if self.aircraft.systems.is_some() {
            return Err(FlightError::Refused("the ground-roll harness flies the trainer without systems"));
        }
        self.live = Some(Live {
            memory: GroundHandlingState { wheels: Vec::new(), steering: None, roughness_chart: None },
            running: None,
            strips: None,
            fault_at_substep: None,
            mean_force: None,
        });
        self.commit()?;
        Ok(self)
    }

    /// This prototype taxi on the strips' air from its public state as it now stands, under
    /// `controls`: the flight's start, the memory at its targets there (item 4).
    pub(super) fn with_strips(self, controls: &Controls) -> Result<Self, FlightError> {
        // Item 6: on the taxi's own copy whose wheels can't reach the ground.
        let harness = Harness::with_profile(self.smooth.clone())?;
        self.with_harness(harness, controls)
    }

    /// [`Taxi::with_strips`] on `harness`, built from this taxi's `smooth`.
    fn with_harness(mut self, harness: Harness, controls: &Controls) -> Result<Self, FlightError> {
        if !matches!(&self.live, Some(live) if live.running.is_none()) {
            return Err(FlightError::Refused("the strips fly the prototype on the trainer without systems"));
        }
        self.air = Air::Strips(Arc::new(harness));
        self.settle_strips(controls)?;
        Ok(self)
    }

    /// A live taxi of the systems trainer ([`Taxi::live`]) on the strips' air from its public state,
    /// on the harness that makes M3's calls (m7-strip-step5.md, gate S5).
    fn with_strips_and_systems(mut self, controls: &Controls) -> Result<Self, FlightError> {
        let running = self.live.as_ref().and_then(|l| l.running);
        if running.is_none() {
            return Err(FlightError::Refused("a live taxi, its systems running"));
        }
        let (d, _) = crate::strips::profile::strip_profile();
        self.air = Air::Strips(Arc::new(Harness::with_systems(self.smooth.clone(), d)?));
        self.settle_strips(&Controls { systems: running, ..*controls })?;
        Ok(self)
    }

    /// The strips' memory at its targets at the public state under `controls`: a settled start
    /// (step 4's item 5). Nothing with the legacy air.
    pub(super) fn settle_strips(&mut self, controls: &Controls) -> Result<(), FlightError> {
        let Air::Strips(harness) = &self.air else { return Ok(()) };
        let memory = harness.initial_memory(&self.env, &self.legacy, controls, &mut harness.scratch())?;
        self.live.as_mut().ok_or(FlightError::Refused("taxi live"))?.strips = Some(memory);
        Ok(())
    }

    /// The acceptance harness's ground start (`Flight::on_ground`) under a row's conditions:
    /// `poh_aircraft()`, at the row's weight, on `wear`'s wheels, on a plane at the pressure altitude's height, in the
    /// row's temperature, heading 090, at the attitude that puts every wheel on the ground (on
    /// version 1 its sign is wrong, below), `drop_m` above it and `extra_pitch_deg` nose-up, at
    /// 700 rpm (item 3). On the legacy air: a script gives it the strips' once its start is set.
    pub(super) fn handbook(
        wear: Wear,
        field: Field,
        drop_m: f64,
        extra_pitch_deg: f64,
    ) -> Result<Self, FlightError> {
        let aircraft = wear(weighing(field.weight_lb));
        let mut smooth = aircraft.clone();
        for gear in &mut smooth.gear {
            gear.radius = 1e-9;
        }
        let (lat, lon) = (LAT_DEG * DEG, LON_DEG * DEG);
        let elevation = msl_for_pressure_altitude(field.pressure_altitude_ft * FOOT, field.temperature_delta);
        let terrain = Arc::new(AnalyticTerrain::new(lat, lon, elevation));
        let weather = Weather { temperature_delta: field.temperature_delta, ..Weather::default() };
        let env = EnvironmentSnapshot { terrain: terrain.clone(), weather, utc: 0.0, turbulence_seed: 1 };
        let cg = mass_properties(&aircraft, aircraft.fuel_capacity).cg;
        let nose = &aircraft.gear[0];
        let left = &aircraft.gear[1];
        let nose_bottom = nose.position[2] - cg[2] + nose.radius;
        let main_bottom = left.position[2] - cg[2] + left.radius;
        let pitch = (main_bottom - nose_bottom).atan2(nose.position[0] - left.position[0]);
        let height = main_bottom * pitch.cos() + (left.position[0] - cg[0]) * pitch.sin();
        // The acceptance harness's sign is wrong, and its height is right for the other one. Version 2
        // has the other one, and version 1 stays that harness's copy (docs/design/m7-stance-plan.md,
        // "The sign of `on_ground`'s pitch").
        let pitch = if aircraft.version == VERSION { -pitch } else { pitch };
        let mut legacy = create_state(
            &aircraft,
            &env,
            &InitialCondition {
                lat,
                lon,
                altitude_msl: elevation + height + drop_m,
                heading: 90.0 * DEG,
                airspeed: 0.0,
                fuel: None,
                flight_path: None,
            },
            pitch + extra_pitch_deg * DEG,
        )?;
        legacy.rpm = 700.0;
        let state = State {
            position_ecef: legacy.position,
            attitude: legacy.attitude,
            velocity: [0.0; DOFS],
            wheel_angle: [0.0; 3],
            caster_angle: 0.0,
            linkage_angle: 0.0,
            modes: Modes::default(),
        };
        let taxi = Taxi {
            aircraft,
            smooth,
            profile: profile::ground_profile(),
            env,
            terrain,
            legacy,
            state,
            substeps: 4,
            ground: None,
            live: None,
            air: Air::Legacy,
            strips_failure: std::cell::RefCell::new(None),
            applied: std::cell::Cell::new([0.0; 3]),
        };
        taxi.prototype()
    }
}

/// What a flight is on: the legacy air, the strips as they are, or the ground fit's overlay.
#[derive(Clone, Copy)]
pub(super) enum On {
    Legacy,
    Strips,
    Overlay(fit::Overlay),
}

impl From<bool> for On {
    fn from(strips: bool) -> Self {
        if strips { On::Strips } else { On::Legacy }
    }
}

impl On {
    /// The wheels it flies on: version 1's on the legacy air, and the strips' own on theirs.
    fn wear(self) -> Wear {
        match self {
            On::Legacy => version_1,
            On::Strips => worn,
            On::Overlay(overlay) => overlay.wear,
        }
    }

    fn put(self, taxi: Taxi, controls: &Controls) -> Result<Taxi, FlightError> {
        match self {
            On::Legacy => Ok(taxi),
            On::Strips => taxi.with_strips(controls),
            On::Overlay(overlay) => overlay.put(taxi, controls),
        }
    }
}

/// The substeps in which a main tire's force reached what it can hold sliding, after its spin-up,
/// and the largest normal force on such a tire, N. The ground fit holds the pavement's friction
/// because no row reads it, and this counts where one does. A tire's spin-up ends at the first
/// substep since the count began in which it's loaded and under that limit.
///
/// A tire whose brake is on before it touches may never spin up, so what's before that is counted
/// beside it: a few substeps are a spin-up, and thousands are a locked tire
/// (docs/design/m7-calibration-ground-fit-run.md, "Added on 27 December").
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Slides {
    spun_up: [bool; 3],
    pub substeps: usize,
    pub largest_normal_n: f64,
    /// The same two before the tire's spin-up has ended.
    pub before: usize,
    pub before_normal_n: f64,
    /// Each main tire's own substeps at the limit: before its spin-up has ended, and after.
    pub mains: [[usize; 2]; 2],
}

impl Slides {
    fn count(&mut self, substeps: &[(Diagnostics, [WheelLimit; 3])], h: f64) {
        for (d, limits) in substeps {
            let (mut any, mut before) = (false, false);
            for i in [1, 2] {
                let l = limits[i];
                if l.normal_impulse_ns <= 0.0 {
                    continue;
                }
                let sliding = l.normal_impulse_ns * l.kinetic_mu;
                if d.impulses[3 * i].hypot(d.impulses[3 * i + 1]) < (1.0 - 1e-9) * sliding {
                    self.spun_up[i] = true;
                    continue;
                }
                let normal = l.normal_impulse_ns / h;
                self.mains[i - 1][usize::from(self.spun_up[i])] += 1;
                if self.spun_up[i] {
                    any = true;
                    self.largest_normal_n = self.largest_normal_n.max(normal);
                } else {
                    before = true;
                    self.before_normal_n = self.before_normal_n.max(normal);
                }
            }
            self.substeps += usize::from(any);
            self.before += usize::from(before);
        }
    }
}

/// A tick's end, for `the_tail_under_the_ground`: the time, s; the airspeed, KIAS; the distance from
/// where the run began, m; the pitch, rad; our tail's height, m; and the mains' load, N.
#[derive(Clone, Copy, Debug)]
pub(super) struct Moment {
    time: f64,
    kias: f64,
    gone: f64,
    pitch: f64,
    tail: f64,
    mains: f64,
}

/// The acceptance harness's `Flight`, over the taxi: its controls and clock, with the
/// sensors read on the tick's public state and weight on the wheels as item 7 has it.
pub(super) struct Run {
    pub taxi: Taxi,
    pub controls: Controls,
    pub time: f64,
    /// Each strut's normal force at the last tick's last substep, N; zero out of contact mode.
    pub loads: [f64; 3],
    /// The largest contact residual of any substep so far, m/s.
    pub residual: f64,
    pub slides: Slides,
    /// Each tick's contact mode after it.
    pub contact: Vec<bool>,
    /// What the propeller, the tail and the struts came nearest to.
    pub watch: Watch,
    /// Each tick's moment, for a report that asks for them.
    pub moments: Option<Vec<Moment>>,
    /// Every substep's impulses and limits, for a test that asks for them.
    pub substeps: Option<Vec<(Diagnostics, [WheelLimit; 3])>>,
    /// Ticks through `dynamics::advance`, the legacy's own ground, as the acceptance harness
    /// does: the port's check only.
    pub on_the_legacys_ground: bool,
}

impl Run {
    pub fn new(taxi: Taxi, controls: Controls) -> Self {
        Self {
            taxi,
            controls,
            time: 0.0,
            loads: [0.0; 3],
            residual: 0.0,
            slides: Slides::default(),
            contact: Vec::new(),
            watch: Watch::default(),
            moments: None,
            substeps: None,
            on_the_legacys_ground: false,
        }
    }

    /// One 1/120 s tick, the pilot first. A failed tick is the error, with the strips' text.
    pub fn tick(&mut self, pilot: Option<&mut dyn FnMut(&mut Self)>) -> Result<(), String> {
        if let Some(p) = pilot {
            p(self);
        }
        if self.on_the_legacys_ground {
            let taxi = &mut self.taxi;
            taxi.legacy =
                crate::dynamics::advance(&taxi.legacy, &self.controls, &taxi.env, &taxi.aircraft, PHYSICS_DT)
                    .map_err(|e| e.to_string())?;
            self.time += 1.0 / 120.0;
            return Ok(());
        }
        let substeps = self.taxi.tick(&self.controls).map_err(|e| {
            format!("the tick at {:.4} s failed: {e:?}; strips: {:?}", self.time, self.taxi.strips_failure())
        })?;
        let h = PHYSICS_DT / self.taxi.substeps as f64;
        self.loads = substeps.last().map_or([0.0; 3], |(_, limits)| limits.map(|l| l.normal_impulse_ns / h));
        self.residual = substeps.iter().fold(self.residual, |r, (d, _)| r.max(d.residual_mps));
        self.slides.count(&substeps, h);
        if let Some(all) = &mut self.substeps {
            all.extend_from_slice(&substeps);
        }
        self.contact.push(self.taxi.legacy.contact_mode);
        self.watch.see(&self.taxi.aircraft, &self.taxi.legacy, &self.taxi.env);
        self.time += 1.0 / 120.0;
        if let Some(mut moments) = self.moments.take() {
            let (a, s, env) = (&self.taxi.aircraft, &self.taxi.legacy, &self.taxi.env);
            let gone = moments.last().map_or(0.0, |m: &Moment| m.gone) + self.speed_mps() * PHYSICS_DT;
            moments.push(Moment {
                time: self.time,
                kias: self.sensors().ias / KNOT,
                gone,
                pitch: crate::stance::pitch(s),
                tail: crate::stance::clearances(a, s, env)[1],
                mains: self.loads[1] + self.loads[2],
            });
            self.moments = Some(moments);
        }
        Ok(())
    }

    pub fn fly(&mut self, seconds: f64) -> Result<(), String> {
        for _ in 0..(seconds * 120.0).round() as usize {
            self.tick(None)?;
        }
        Ok(())
    }

    /// `fly_until`, with a miss reported rather than a panic.
    pub fn fly_until(
        &mut self,
        mut condition: impl FnMut(&Self) -> bool,
        limit_seconds: f64,
        mut pilot: Option<&mut dyn FnMut(&mut Self)>,
    ) -> Result<(), String> {
        for _ in 0..(limit_seconds * 120.0).round() as usize {
            if condition(self) {
                return Ok(());
            }
            match pilot.as_mut() {
                Some(p) => self.tick(Some(&mut **p))?,
                None => self.tick(None)?,
            }
        }
        if condition(self) {
            return Ok(());
        }
        Err(format!("not reached within {limit_seconds} s, at {:.2} s", self.time))
    }

    pub fn speed_mps(&self) -> f64 {
        norm(self.taxi.legacy.velocity)
    }
}

impl Flown for Run {
    /// `read_sensors` on the tick's public state, as `Flight::sensors`; weight on the wheels and
    /// the gear's loads are the struts' at the tick's last substep: any over 50 N (item 7).
    fn sensors(&self) -> SensorFrame {
        let mut frame = read_sensors(&self.taxi.legacy, &self.controls, &self.taxi.env, &self.taxi.aircraft)
            .expect("read_sensors");
        if self.on_the_legacys_ground {
            return frame;
        }
        frame.gear_loads = self.loads;
        frame.weight_on_wheels = self.loads.iter().any(|v| *v > 50.0);
        frame
    }
    fn state(&self) -> &SimulationState {
        &self.taxi.legacy
    }
    fn controls(&mut self) -> &mut Controls {
        &mut self.controls
    }
}

/// A take-off's results: the roll and the distance over 50 ft, ft, the lift-off and 50 ft
/// speeds, KIAS, the largest contact residual, m/s, the speed as the brakes are released, m/s, and
/// the main tires' slides from there to 50 ft.
#[derive(Clone, Copy, Debug)]
pub(super) struct TakeOff {
    pub ground_roll_ft: f64,
    pub over_50ft_ft: f64,
    pub lift_off_kias: f64,
    pub at_50ft_kias: f64,
    pub residual: f64,
    pub release_mps: f64,
    pub slides: Slides,
    pub watch: Watch,
}

/// `short_field_takeoff` on the taxi, its events word for word: the 5 s settle on the brakes
/// with flaps 10, 5 s at full throttle on them, then released; the elevator neutral to 51 KIAS
/// and the speed pilot for 56 KIAS after; the runway hold on the wheels, the wing leveler off
/// them. `substeps` is the contact step's (R4).
pub(super) fn take_off(field: Field, on: impl Into<On>, substeps: usize) -> Result<TakeOff, String> {
    fly_take_off_at(take_off_start(field, on, substeps)?, field.take_off_kias()?)
}

fn take_off_start(field: Field, on: impl Into<On>, substeps: usize) -> Result<Run, String> {
    let on = on.into();
    let mut taxi = Taxi::handbook(on.wear(), field, 0.0, 0.0).map_err(|e| e.to_string())?;
    taxi.substeps = substeps;
    let mut controls = neutral_controls();
    controls.brake_left = 1.0;
    controls.brake_right = 1.0;
    controls.flaps = TAKEOFF_FLAPS_DEG / 30.0;
    let taxi = on.put(taxi, &controls).map_err(|e| format!("the start: {e}"))?;
    Ok(Run::new(taxi, controls))
}

/// A take-off up to the brakes' release: the settle, then 5 s at full throttle on them.
fn run_up(field: Field, on: impl Into<On>) -> Result<Run, String> {
    let mut run = take_off_start(field, on, 4)?;
    hold(&mut run)?;
    Ok(run)
}

fn hold(run: &mut Run) -> Result<(), String> {
    run.fly(STATIC_SETTLE_S)?;
    run.controls.throttle = 1.0;
    run.fly(5.0)
}

fn fly_take_off(run: Run) -> Result<TakeOff, String> {
    fly_take_off_at(run, [TAKEOFF_LIFTOFF_KIAS, TAKEOFF_AT_50FT_KIAS])
}

/// [`fly_take_off`] at another pair of speeds, KIAS: the lift-off's and 50 ft's.
fn fly_take_off_at(mut run: Run, [lift_off, at_50ft]: [f64; 2]) -> Result<TakeOff, String> {
    hold(&mut run)?;
    let start_agl = run.sensors().agl;
    let start = run.taxi.legacy.position;
    let release_mps = run.speed_mps();
    run.slides = Slides::default();
    run.controls.brake_left = 0.0;
    run.controls.brake_right = 0.0;

    let mut speed = SpeedPilot::new(at_50ft * KNOT, 8.0 * DEG, 0.1);
    let runway = RunwayPilot { heading_deg: 90.0 };
    let wings = WingLeveler { base_aileron: 0.0, base_rudder: 0.0 };
    let mut fly = |f: &mut Run| {
        let s = f.sensors();
        f.controls.elevator = if s.ias < lift_off * KNOT { 0.0 } else { speed.elevator(f) };
        if s.weight_on_wheels {
            runway.apply(f);
        } else {
            wings.apply(f);
        }
    };
    run.fly_until(|f| !f.sensors().weight_on_wheels, 60.0, Some(&mut fly as &mut dyn FnMut(&mut Run)))
        .map_err(|e| format!("lift-off {e}"))?;
    let ground_roll_ft = run.distance_from(start) / FOOT;
    let lift_off_kias = run.sensors().ias / KNOT;
    run.fly_until(
        |f| f.sensors().agl - start_agl > 50.0 * FOOT,
        60.0,
        Some(&mut fly as &mut dyn FnMut(&mut Run)),
    )
    .map_err(|e| format!("50 ft {e}"))?;
    Ok(TakeOff {
        ground_roll_ft,
        over_50ft_ft: run.distance_from(start) / FOOT,
        lift_off_kias,
        at_50ft_kias: run.sensors().ias / KNOT,
        residual: run.residual,
        release_mps,
        slides: run.slides,
        watch: run.watch,
    })
}

/// The acceptance harness's static run-up on the legacy's own ground: 5 s on the brakes, then
/// 10 s at full throttle, and the RPM. The fitting tool's static balance is checked against it.
pub(crate) fn static_run_up_rpm() -> f64 {
    let taxi = Taxi::handbook(version_1, Field::default(), 0.0, 0.0).expect("the handbook start");
    let mut run = Run::new(taxi, Controls { brake_left: 1.0, brake_right: 1.0, ..neutral_controls() });
    run.on_the_legacys_ground = true;
    run.fly(STATIC_SETTLE_S).expect("the settle");
    run.controls.throttle = 1.0;
    run.fly(10.0).expect("the run-up");
    run.taxi.legacy.rpm
}

/// A landing's results: the roll from touchdown to rest, ft; the touchdown's IAS, KIAS, and
/// sink, m/s; the time at rest, s; the largest contact residual, m/s; and the main tires' slides
/// after their spin-up.
#[derive(Clone, Copy, Debug)]
pub(super) struct Landing {
    pub ground_roll_ft: f64,
    pub touchdown_kias: f64,
    pub touchdown_sink: f64,
    pub at_rest_s: f64,
    pub residual: f64,
    pub slides: Slides,
    pub watch: Watch,
}

/// `short_field_landing_roll_ft` on the taxi, its events word for word: dropped 0.15 m and
/// 2 degrees nose-up, flaps 30, 900 rpm, the throttle closed, at 1.1 times the flaps-30 stall's
/// EAS in TAS along the nose; to the wheels, to 100 N on the nosewheel on the runway hold, then
/// the flaps up, full brakes and full up elevator to rest.
pub(super) fn landing(field: Field, on: impl Into<On>) -> Result<Landing, String> {
    fly_landing(&mut landing_start(field, on)?)
}

fn landing_start(field: Field, on: impl Into<On>) -> Result<Run, String> {
    let on = on.into();
    let mut taxi = Taxi::handbook(on.wear(), field, 0.15, 2.0).map_err(|e| e.to_string())?;
    let mut controls = neutral_controls();
    controls.flaps = 1.0;
    let flaps = taxi.aircraft.limits.flaps;
    let mut public = taxi.legacy.clone();
    public.surfaces = [0.0, 0.0, 0.0, flaps];
    public.rpm = 900.0;
    let density = crate::aerodynamics::evaluate_forces(&public, &controls, &taxi.env, &taxi.aircraft)
        .map_err(|e| e.to_string())?
        .atmosphere
        .density;
    let ias = read_sensors(&public, &controls, &taxi.env, &taxi.aircraft).map_err(|e| e.to_string())?.ias;
    let flare_tas = if ias == 0.0 {
        let flare_eas = 1.1 * STALL_KCAS_FLAPS_30_BANK0 * KNOT;
        flare_eas * (1.225 / density).sqrt()
    } else {
        read_sensors(&public, &controls, &taxi.env, &taxi.aircraft).map_err(|e| e.to_string())?.tas
    };
    let q = public.attitude;
    let forward = [
        1.0 - 2.0 * (q[2] * q[2] + q[3] * q[3]),
        2.0 * (q[1] * q[2] + q[0] * q[3]),
        2.0 * (q[1] * q[3] - q[0] * q[2]),
    ];
    public.velocity = scale(forward, flare_tas);
    let memory = taxi.live.as_ref().map(|l| l.memory.clone()).ok_or("taxi live")?;
    taxi.resume(public, memory).map_err(|e| e.to_string())?;
    let taxi = on.put(taxi, &controls).map_err(|e| format!("the start: {e}"))?;
    Ok(Run::new(taxi, controls))
}

fn fly_landing(run: &mut Run) -> Result<Landing, String> {
    run.fly_until(|f| f.sensors().weight_on_wheels, 6.0, None).map_err(|e| format!("touchdown {e}"))?;
    let touchdown = run.taxi.legacy.position;
    let at = run.sensors();
    let runway = RunwayPilot { heading_deg: 90.0 };
    let mut hold = |f: &mut Run| runway.apply(f);
    run.fly_until(|f| f.sensors().gear_loads[0] > 100.0, 6.0, Some(&mut hold as &mut dyn FnMut(&mut Run)))
        .map_err(|e| format!("the nosewheel {e}"))?;
    run.controls.flaps = 0.0;
    run.controls.brake_left = 1.0;
    run.controls.brake_right = 1.0;
    run.controls.elevator = 1.0;
    run.fly_until(|f| f.speed_mps() < 0.3, 60.0, Some(&mut hold as &mut dyn FnMut(&mut Run)))
        .map_err(|e| format!("rest {e}"))?;
    Ok(Landing {
        ground_roll_ft: run.distance_from(touchdown) / FOOT,
        touchdown_kias: at.ias / KNOT,
        touchdown_sink: -at.vertical_speed,
        at_rest_s: run.time,
        residual: run.residual,
        slides: run.slides,
        watch: run.watch,
    })
}

/// Checks 7's and 8's scripts (the pilot in `ground::pilot`) on a taxi: each tick's pose and
/// contact mode after it, the largest residual, whether it crashed, and the first failure.
#[derive(Debug, Default)]
struct Scripted {
    poses: Vec<Pose>,
    contact: Vec<bool>,
    residual: f64,
    crashed: bool,
    failure: Option<String>,
}

fn scripted(
    taxi: &mut Taxi,
    seconds: f64,
    mut script: impl FnMut(&Pose, f64) -> Controls,
    done: impl Fn(&Pose, f64) -> bool,
) -> Scripted {
    let mut out = Scripted::default();
    for tick in 0..(seconds * 120.0).round() as usize {
        let t = tick as f64 / 120.0;
        let p = pose(&taxi.legacy, &taxi.env);
        if done(&p, t) || taxi.legacy.crashed {
            break;
        }
        match taxi.tick(&script(&p, t)) {
            Ok(substeps) => {
                out.residual = substeps.iter().fold(out.residual, |r, (d, _)| r.max(d.residual_mps))
            }
            Err(e) => {
                out.failure = Some(format!("at {t:.4} s: {e:?}; strips: {:?}", taxi.strips_failure()));
                break;
            }
        }
        out.crashed |= taxi.legacy.crashed;
        out.contact.push(taxi.legacy.contact_mode);
        out.poses.push(pose(&taxi.legacy, &taxi.env));
    }
    out
}

/// Check 7's start on the trainer without systems: at rest, level, heading 000, 144 kg of fuel.
fn check_7_taxi(on: impl Into<On>) -> Taxi {
    let on = on.into();
    let taxi = Taxi::new_on(on.wear(), 0.0, 144.0, [0.0; 2]).unwrap().prototype().unwrap();
    on.put(taxi, &neutral_controls()).unwrap()
}

/// Check 7's take-off on the strips: to 50 ft above the start, within 70 s.
fn check_7(on: impl Into<On>) -> (Scripted, f64) {
    let mut taxi = check_7_taxi(on);
    let start = pose(&taxi.legacy, &taxi.env).height;
    let mut pilot = Pilot::default();
    let flight = scripted(&mut taxi, 70.0, |p, t| pilot.take_off(p, t), |p, _| p.height - start >= 15.24);
    (flight, start)
}

/// Check 8's start on the strips (item 4): the strips' own trim at 55 kt with the CG 30 m above
/// the plane, flaps up as check 8's trim has them, its memory at its targets; the ground memory
/// the taxi's at rest.
fn check_8_taxi(on: impl Into<On>) -> Taxi {
    let mut taxi = check_7_taxi(on);
    let initial = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 30.0,
        airspeed: 55.0 * 1852.0 / 3600.0,
        fuel: Some(144.0),
        ..Default::default()
    };
    let Air::Strips(harness) = &taxi.air else { unreachable!() };
    let (trimmed, _, _) = trim_strips(harness, &taxi.env, &initial, 0.0, &mut harness.scratch()).unwrap();
    let live = taxi.live.as_mut().unwrap();
    let memory = live.memory.clone();
    live.strips = Some(trimmed.memory);
    taxi.resume(trimmed.state, memory).unwrap();
    taxi
}

/// Check 8's landing on the strips: to rest, within 120 s.
fn check_8(on: impl Into<On>) -> (Scripted, Option<f64>) {
    let mut taxi = check_8_taxi(on);
    let mut pilot = Pilot::default();
    let flight = scripted(&mut taxi, 120.0, |p, t| pilot.land(p, t), |p: &Pose, t| t > 5.0 && p.speed < 0.3);
    (flight, pilot.touchdown)
}

/// Contact mode's runs: (contact, ticks) in order.
fn runs(contact: &[bool]) -> Vec<(bool, usize)> {
    let mut out: Vec<(bool, usize)> = Vec::new();
    for &c in contact {
        match out.last_mut() {
            Some((last, n)) if *last == c => *n += 1,
            _ => out.push((c, 1)),
        }
    }
    out
}

/// `short_field_takeoff`'s ground roll and distance over 50 ft, ft, printed from
/// `tests/acceptance.rs` in full: the sea-level ISA row, then `HELD_OUT_TAKEOFF`'s.
const ACCEPTANCE_TAKEOFF_FT: [(f64, f64); 5] = [
    (979.6084847414803, 1712.776193444094),
    (870.1179125250011, 1550.9491333256024),
    (1097.381627512815, 1886.7354585488738),
    (1252.960597639153, 2123.81551842177),
    (1471.791518003079, 2450.0076124990146),
];
/// `short_field_landing_roll_ft`'s, ft: the sea-level ISA row, then `HELD_OUT_LANDING`'s.
const ACCEPTANCE_LANDING_FT: [f64; 6] = [
    544.5567406288009,
    515.8236361387704,
    591.3334424737996,
    617.9130583107284,
    692.6076744373657,
    788.6446205385197,
];

/// The port's check: the ported starts, pilots and scripts, on the legacy's own ground as the
/// acceptance harness flies them, give `tests/acceptance.rs`'s own distances on every training
/// row.
#[test]
fn the_port_flies_the_acceptance_harnesss_rows() {
    let row = |alt: f64, oat: f64| Field {
        pressure_altitude_ft: alt,
        temperature_delta: oat_deviation(alt, oat),
        ..Field::default()
    };
    let same = |what: String, got: f64, want: f64| {
        eprintln!(
            "{what}: {got:?} ft, the acceptance harness's {want:?}, bits equal {}",
            got.to_bits() == want.to_bits()
        );
        assert!((got / want - 1.0).abs() < 1e-6, "{what}");
    };
    let fields = std::iter::once(Field::default()).chain(HELD_OUT_TAKEOFF.iter().map(|r| row(r.0, r.1)));
    for (field, (roll, over)) in fields.zip(ACCEPTANCE_TAKEOFF_FT) {
        let mut run = take_off_start(field, false, 4).unwrap();
        run.on_the_legacys_ground = true;
        let t = fly_take_off(run).unwrap();
        same(format!("take-off roll, {field:?}"), t.ground_roll_ft, roll);
        same(format!("over 50 ft, {field:?}"), t.over_50ft_ft, over);
    }
    let fields = std::iter::once(Field::default()).chain(HELD_OUT_LANDING.iter().map(|r| row(r.0, r.1)));
    for (field, roll) in fields.zip(ACCEPTANCE_LANDING_FT) {
        let mut run = landing_start(field, false).unwrap();
        run.on_the_legacys_ground = true;
        same(format!("landing roll, {field:?}"), fly_landing(&mut run).unwrap().ground_roll_ft, roll);
    }
}

/// Check V4 (docs/design/m7-stance-plan.md): the handbook's start puts every wheel of version 2 on the
/// ground. Version 1 is still the acceptance harness's copy, its nose wheel 0.22 m up and its mains
/// 0.04 m in.
#[test]
fn the_handbook_s_start_is_on_version_2_s_wheels() {
    let pressed_in = |wear: Wear| {
        let taxi = Taxi::handbook(wear, Field::default(), 0.0, 0.0).unwrap();
        crate::stance::depths(&taxi.aircraft, &taxi.legacy, &taxi.env)
    };
    let two = pressed_in(version_2);
    assert!(two.iter().all(|d| d.abs() < 1e-3), "{two:?}");
    let one = pressed_in(version_1);
    assert!(one.iter().zip([-0.22, 0.04, 0.04]).all(|(d, was)| (d - was).abs() < 0.005), "{one:?}");
}

/// The trainer without systems on the strips at check 7's start, its engine off, and the
/// controls that park it.
fn parked_taxi() -> (Taxi, Controls) {
    let mut taxi = check_7_taxi(true);
    taxi.legacy.rpm = 0.0;
    taxi.settle_strips(&neutral_controls()).unwrap();
    (taxi, Controls { brake_left: 1.0, brake_right: 1.0, ..neutral_controls() })
}

fn largest(v: &Vec3) -> f64 {
    v.iter().fold(0.0, |m, x| m.max(x.abs()))
}

/// Gate R2a: at exact rest with the engine off in still air, the strips' force and moment are
/// exactly zero: at the parked start, and at every state of a parked run's 2 s after its 5 s
/// settle on the brakes, each with its motion taken out. It replaces R2 as written, which asked
/// this of the moving states (run 02; the review, bus 681408b5).
#[test]
fn r2a_no_air_no_force_at_exact_rest() {
    let (mut taxi, parked) = parked_taxi();
    let Air::Strips(harness) = taxi.air.clone() else { panic!("on the strips") };
    let mut states = vec![taxi.legacy.clone()];
    for tick in 0..((STATIC_SETTLE_S + 2.0) * 120.0) as usize {
        taxi.tick(&parked).unwrap_or_else(|e| panic!("tick {tick}: {e:?}; {:?}", taxi.strips_failure()));
        if tick >= (STATIC_SETTLE_S * 120.0) as usize {
            states.push(taxi.legacy.clone());
        }
    }
    assert_eq!(states.len(), 241);
    let still = states.iter().filter(|s| norm(s.velocity) == 0.0).count();
    assert!(still < states.len(), "the settle leaves motion to take out");
    for s in &states {
        let f = harness.forces_at_rest(&taxi.env, s, &parked).expect("it evaluates at rest");
        assert_eq!((f.force, f.moment), ([0.0; 3], [0.0; 3]), "at {:.4} s", s.time);
    }
}

/// Gate R2b: parked on the brakes for 60 s, from 10 s on, every evaluation's force stays under
/// 1e-6 N and its moment under 1e-6 N m.
#[test]
fn r2b_parked_the_strips_stay_quiet() {
    let (mut taxi, parked) = parked_taxi();
    let mut peaks = [(0.0f64, 0.0f64); 60];
    for (second, peak) in peaks.iter_mut().enumerate() {
        AIR.set(Some(Vec::new()));
        for _ in 0..120 {
            taxi.tick(&parked).unwrap_or_else(|e| panic!("{second} s: {e:?}; {:?}", taxi.strips_failure()));
        }
        let records = AIR.take().unwrap();
        assert_eq!(records.len(), 480, "four evaluations a tick");
        for r in &records {
            *peak = (peak.0.max(largest(&r.force)), peak.1.max(largest(&r.moment)));
        }
    }
    for at in [0, 1, 5, 9, 10, 20, 40, 59] {
        eprintln!(
            "R2b: in second {at}, the largest component {:.2e} N and {:.2e} N m",
            peaks[at].0, peaks[at].1
        );
    }
    for (second, (force, moment)) in peaks.iter().enumerate().skip(10) {
        assert!(*force < 1e-6 && *moment < 1e-6, "second {second}: {force:e} N, {moment:e} N m");
    }
}

/// The propeller's torque factor (the fit's A7) reaches the engine's speed in a contact tick, as it
/// does in the air: a tick at full throttle on the brakes gains the RPM that factor leaves it.
#[test]
fn a_contact_tick_s_engine_takes_the_propeller_s_factor() {
    let (taxi, parked) = parked_taxi();
    let full = Controls { throttle: 1.0, ..parked };
    let start = SimulationState { rpm: 1500.0, ..taxi.legacy.clone() };
    let after = |factor: f64| {
        let mut taxi = taxi.clone();
        let memory = taxi.live.as_ref().unwrap().memory.clone();
        taxi.resume(start.clone(), memory).unwrap();
        let mut harness = Harness::with_profile(taxi.smooth.clone()).unwrap();
        harness.propeller.power_factor = factor;
        let rate = harness.split(&taxi.env, &start, &full).unwrap().rpm_derivative;
        taxi.air = Air::Strips(Arc::new(harness));
        assert!(!taxi.tick(&full).unwrap().is_empty(), "a contact tick");
        (taxi.legacy.rpm, rate)
    };
    let ((plain, rate), (less, rate_less)) = (after(1.0), after(0.85));
    let (gained, want) = (less - plain, (rate_less - rate) * PHYSICS_DT);
    assert!(want > 0.1, "the factor frees torque: {want} RPM");
    assert!((gained / want - 1.0).abs() < 0.01, "{gained} RPM in the tick, {want} by the rates");
}

/// Gate R3: checks 7's and 8's scripts on the strips. Every substep inside the residual gate,
/// nothing crashed, contact mode ending once on the take-off and beginning once and never
/// ending on the landing, and no failure (any is reported).
#[test]
fn r3_the_strips_take_off_and_land() {
    let (up, start) = check_7(true);
    let top = up.poses.iter().position(|p| p.height - start >= 15.24);
    let lift = up.poses.iter().position(|p| p.height - start > 0.3);
    eprintln!(
        "R3 take-off: lift-off (0.3 m) at {:?} s, 50 ft at {:?} s, {} ticks; contact runs {:?}; residual {:.1e} m/s; crashed {}; failure {:?}",
        lift.map(|i| (i + 1) as f64 / 120.0),
        top.map(|i| (i + 1) as f64 / 120.0),
        up.poses.len(),
        runs(&up.contact),
        up.residual,
        up.crashed,
        up.failure
    );
    let (down, touchdown) = check_8(true);
    let last = down.poses.last().copied();
    eprintln!(
        "R3 landing: touchdown {touchdown:?} s, {} ticks, final speed {:?} m/s; contact runs {:?}; residual {:.1e} m/s; crashed {}; failure {:?}",
        down.poses.len(),
        last.map(|p| p.speed),
        runs(&down.contact),
        down.residual,
        down.crashed,
        down.failure
    );
    assert!(up.failure.is_none() && down.failure.is_none());
    assert!(up.residual <= 1e-6 && down.residual <= 1e-6);
    assert!(!up.crashed && !down.crashed);
    assert!(matches!(runs(&up.contact)[..], [(true, _), (false, _)]), "the take-off's contact mode");
    assert!(matches!(runs(&down.contact)[..], [(false, _), (true, _)]), "the landing's contact mode");
}

/// Gate R4: the handbook-technique take-off at the handbook's sea-level row, at the contact
/// step and at half of it: the ground roll agrees to 0.5%, on each air.
#[test]
fn r4_the_contact_step_converges() {
    for strips in [false, true] {
        let [four, eight] = [4, 8].map(|n| take_off(Field::default(), strips, n));
        eprintln!(
            "R4 {}: 4 substeps {four:?}; 8 substeps {eight:?}",
            if strips { "strips" } else { "legacy" }
        );
        let (four, eight) = (four.unwrap(), eight.unwrap());
        let change = (eight.ground_roll_ft / four.ground_roll_ft - 1.0).abs();
        eprintln!(
            "R4 {}: the roll changes by {:.3}%",
            if strips { "strips" } else { "legacy" },
            100.0 * change
        );
        assert!(change < 0.005);
    }
}

/// R5's flights: checks 7's and 8's, every live tick traced, and how they and the sea-level rows
/// end, to the bit.
fn r5_flights(on: On) -> (Vec<String>, String) {
    TRACE.set(Some(Vec::new()));
    let (up, _) = check_7(on);
    let (down, touchdown) = check_8(on);
    let trace = TRACE.take().unwrap();
    let rows = format!(
        "{:?} {:?}",
        take_off(Field::default(), on, 4).map(|t| [t.ground_roll_ft, t.over_50ft_ft].map(f64::to_bits)),
        landing(Field::default(), on).map(|l| l.ground_roll_ft.to_bits())
    );
    (trace, format!("{:?} {:?} {touchdown:?} {rows}", up.failure, down.failure))
}

/// Gate R5: two runs give byte-identical outputs. The ground fit's gate GF2: so does its overlay
/// at the estimates.
#[test]
fn r5_deterministic() {
    let ((a, b), overlay) = std::thread::scope(|scope| {
        let twice = scope.spawn(|| (r5_flights(On::Strips), r5_flights(On::Strips)));
        let overlay = scope.spawn(|| r5_flights(On::Overlay(fit::Overlay::at_the_estimates())));
        (twice.join().expect("R5's flights"), overlay.join().expect("GF2's flights"))
    });
    let digest = |t: &[String]| {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for line in t {
            hash.update(line.as_bytes());
            hash.update(b"\n");
        }
        format!("{:x}", hash.finalize())
    };
    eprintln!("R5: {} live ticks, trace {}; {}", a.0.len(), digest(&a.0), a.1);
    for (name, other) in [("R5", b), ("GF2", overlay)] {
        assert_eq!(a.0, other.0, "{name}");
        assert_eq!(a.1, other.1, "{name}");
    }
}

/// Item 1's condition: the prototype decides contact mode by step 4's own function, so the
/// two agree at 2 m and 3 m, entering and leaving. On the strips, a taxi raised to just under
/// and just over each threshold ticks in contact mode (substeps) or out of it (none) as the
/// function says.
#[test]
fn one_contact_mode_decision_at_two_and_three_metres() {
    let taxi = check_7_taxi(true);
    let up = scale(ned_basis(40.0 * DEG, -75.0 * DEG)[2], -1.0);
    for (in_contact, height, expected) in
        [(false, 1.99, true), (false, 2.01, false), (true, 2.99, true), (true, 3.01, false)]
    {
        let mut t = taxi.clone();
        let mut public = t.legacy.clone();
        let geo = from_ecef(public.position);
        let ground = t.env.terrain.sample(geo.lat, geo.lon).height_ellipsoid;
        public.position = add(public.position, scale(up, height - (geo.altitude - ground)));
        public.contact_mode = in_contact;
        assert_eq!(flight::contact_mode(&t.env, &public), expected, "{in_contact} {height}");
        let memory = t.live.as_ref().unwrap().memory.clone();
        t.resume(public, memory).unwrap();
        t.settle_strips(&neutral_controls()).unwrap();
        let substeps = t.tick(&neutral_controls()).unwrap();
        assert_eq!(!substeps.is_empty(), expected, "{in_contact} {height}");
    }
}

/// The contact substeps apply the strips' force and moment, not only evaluate them. At 2.5 m the
/// contact-mode decision goes by the mode the flight is already in, and no wheel reaches the
/// ground, so a contact tick is a free body's under the air alone, and step 4's own airborne
/// tick from the same state is the reference. Their steps differ (four substeps against RK4),
/// by far less than the two airs do.
#[test]
fn a_contact_tick_applies_the_strips_force_and_moment() {
    let mut taxi = check_8_taxi(true);
    let up = scale(ned_basis(40.0 * DEG, -75.0 * DEG)[2], -1.0);
    let geo = from_ecef(taxi.legacy.position);
    let ground = taxi.env.terrain.sample(geo.lat, geo.lon).height_ellipsoid;
    let mut public = taxi.legacy.clone();
    public.position = add(public.position, scale(up, 2.5 - (geo.altitude - ground)));
    let mut controls = neutral_controls();
    (controls.elevator, controls.aileron, controls.rudder) = (0.3, 0.2, 0.2);
    let limits = taxi.aircraft.limits;
    public.surfaces = [
        controls.elevator * limits.elevator,
        controls.aileron * limits.aileron,
        controls.rudder * limits.rudder,
        0.0,
    ];
    let memory = taxi.live.as_ref().unwrap().memory.clone();
    let fly = |taxi: &Taxi, contact: bool| {
        let mut t = taxi.clone();
        t.resume(SimulationState { contact_mode: contact, ..public.clone() }, memory.clone()).unwrap();
        t.settle_strips(&controls).unwrap();
        assert_eq!(t.tick(&controls).unwrap().is_empty(), !contact);
        (sub(t.legacy.velocity, public.velocity), sub(t.legacy.omega, public.omega))
    };
    let (contact, airborne) = (fly(&taxi, true), fly(&taxi, false));
    taxi.air = Air::Legacy;
    taxi.live.as_mut().unwrap().strips = None;
    let legacy = fly(&taxi, true);
    let far = |a: (Vec3, Vec3), b: (Vec3, Vec3)| [norm(sub(a.0, b.0)), norm(sub(a.1, b.1))];
    let (steps, airs) = (far(contact, airborne), far(contact, legacy));
    eprintln!("the steps differ by {steps:?} m/s and rad/s in a tick, the airs by {airs:?}");
    for (step, air) in steps.into_iter().zip(airs) {
        assert!(step < 0.05 * air, "{step} against {air}");
    }
}

/// Item 7's rule: weight on the wheels is any one strut's load over 50 N, never their sum nor a
/// bare touch. And the contact step's halving (item 5) halves it: eight substeps a tick.
#[test]
fn weight_on_the_wheels_and_the_substeps_are_as_the_note_has_them() {
    let mut run = Run::new(check_7_taxi(true), neutral_controls());
    for (loads, expected) in
        [([0.0; 3], false), ([50.0; 3], false), ([0.0, 50.1, 0.0], true), ([4000.0, 0.0, 0.0], true)]
    {
        run.loads = loads;
        assert_eq!(run.sensors().weight_on_wheels, expected, "{loads:?}");
        assert_eq!(run.sensors().gear_loads, loads);
    }
    for n in [4, 8] {
        let mut taxi = check_7_taxi(true);
        taxi.substeps = n;
        assert_eq!(taxi.tick(&neutral_controls()).unwrap().len(), n);
    }
}

/// Item 4: a landing row's memory starts at its targets at the flare, with the flare's speed and
/// flaps, not at the pose the row was built from. Every training row starts.
#[test]
fn the_landing_rows_start_settled_at_the_flare() {
    let rows = HELD_OUT_LANDING.iter().map(|r| Field {
        pressure_altitude_ft: r.0,
        temperature_delta: oat_deviation(r.0, r.1),
        ..Field::default()
    });
    for field in std::iter::once(Field::default()).chain(rows) {
        let run = landing_start(field, true).unwrap();
        assert!(run.speed_mps() > 25.0 && run.controls.flaps == 1.0, "{field:?}");
        let Air::Strips(harness) = &run.taxi.air else { unreachable!() };
        let targets = harness
            .initial_memory(&run.taxi.env, &run.taxi.legacy, &run.controls, &mut harness.scratch())
            .unwrap();
        let memory = run.taxi.live.as_ref().unwrap().strips.clone().unwrap();
        assert_eq!(memory, targets, "{field:?}");
    }
}

/// The memory carries across the hand-over bit for bit, both ways: the tick that leaves
/// contact mode (check 7) and the one that enters it (check 8) read the memory the tick before
/// left, and leave the targets at their end advanced from it, as step 4's tick would.
#[test]
fn the_memory_carries_across_the_hand_over_both_ways() {
    let bits = |m: &StripAerodynamicsState| -> Vec<u64> {
        m.tail_downwash_mps.iter().chain(&m.fin_sidewash_mps).map(|v| v.to_bits()).collect()
    };
    for (name, mut taxi, leaving) in
        [("leaving", check_7_taxi(true), true), ("entering", check_8_taxi(true), false)]
    {
        let mut pilot = Pilot::default();
        let start = pose(&taxi.legacy, &taxi.env).height;
        let mut seen = false;
        for tick in 0..120 * 70 {
            let t = tick as f64 / 120.0;
            let p = pose(&taxi.legacy, &taxi.env);
            let controls = if leaving { pilot.take_off(&p, t) } else { pilot.land(&p, t) };
            let before = (taxi.legacy.clone(), taxi.live.as_ref().unwrap().strips.clone().unwrap());
            // Leaving: the last tick was in contact mode and this one isn't; entering, the
            // reverse.
            let decided = flight::contact_mode(&taxi.env, &before.0);
            let switches = before.0.contact_mode == leaving && decided != leaving;
            AIR.set(Some(Vec::new()));
            let substeps = taxi.tick(&controls).unwrap();
            let read = AIR.take().unwrap();
            let after = taxi.live.as_ref().unwrap().strips.clone().unwrap();
            if !switches {
                continue;
            }
            seen = true;
            let Air::Strips(harness) = &taxi.air else { unreachable!() };
            if leaving {
                // Out of contact mode: step 4's own tick from the same flight gives the same
                // state and memory.
                assert!(substeps.is_empty(), "{name}");
                let flight = flight::Flight { state: before.0.clone(), memory: before.1.clone() };
                let next =
                    harness.tick(&taxi.env, &flight, &controls, &mut harness.scratch(), PHYSICS_DT).unwrap();
                assert_eq!(bits(&next.memory), bits(&after), "{name}");
                assert_eq!(
                    crate::dynamics::pack(&next.state).map(f64::to_bits),
                    crate::dynamics::pack(&taxi.legacy).map(f64::to_bits),
                    "{name}"
                );
            } else {
                // Into contact mode: every substep read the tick's starting memory, and the
                // memory after is its update at the accepted state.
                assert!(!substeps.is_empty(), "{name}");
                assert_eq!(read.len(), substeps.len(), "{name}");
                assert!(read.iter().all(|r| bits(&r.memory) == bits(&before.1)), "{name}");
                let expected =
                    harness.advanced(&taxi.env, &taxi.legacy, &controls, &before.1, PHYSICS_DT).unwrap();
                assert_eq!(bits(&expected), bits(&after), "{name}");
            }
            eprintln!(
                "{name} contact mode at {t:.4} s ({} above the start): carried bit for bit",
                p.height - start
            );
            break;
        }
        assert!(seen, "{name}: no hand-over within 70 s");
    }
}

/// Item 8: a strips failure planted in a contact substep fails the tick with its text, and
/// leaves the public state, the ground memory and the strips' memory bit-identical to the
/// tick's start.
#[test]
fn a_planted_strips_failure_changes_nothing() {
    let mut taxi = check_7_taxi(true);
    let mut controls = neutral_controls();
    controls.throttle = crate::ground::pilot::FULL;
    for _ in 0..120 {
        taxi.tick(&controls).unwrap();
    }
    let snapshot = |t: &Taxi| {
        let live = t.live.as_ref().unwrap();
        let s = &t.legacy;
        let words: Vec<u64> = crate::dynamics::pack(s).iter().chain([&s.time]).map(|v| v.to_bits()).collect();
        let strips = live.strips.as_ref().unwrap();
        let memory: Vec<u64> =
            strips.tail_downwash_mps.iter().chain(&strips.fin_sidewash_mps).map(|v| v.to_bits()).collect();
        format!(
            "{words:x?} {} {} {:?} {memory:x?} {:?}",
            s.contact_mode,
            s.crashed,
            live.memory,
            t.state.velocity.map(f64::to_bits)
        )
    };
    let before = snapshot(&taxi);
    STRIPS_FAULT.set(Some(2));
    let result = taxi.tick(&controls);
    STRIPS_FAULT.set(None);
    let text = taxi.strips_failure();
    eprintln!("the planted failure: {result:?}; {text:?}");
    assert!(result.is_err());
    assert!(text.is_some_and(|t| t.contains("planted")));
    assert_eq!(snapshot(&taxi), before);
    // And the taxi flies on from there as if the failed tick hadn't been tried.
    let mut again = taxi.clone();
    again.tick(&controls).unwrap();
}

/// The training take-offs: the source, its conditions, the ground roll and the distance over 50 ft, ft.
fn take_off_rows() -> Vec<(String, Field, f64, f64)> {
    std::iter::once((
        "POH page iii, sea level ISA".to_owned(),
        Field::default(),
        TAKEOFF_GROUND_ROLL_FT,
        TAKEOFF_OVER_50FT_FT,
    ))
    .chain(HELD_OUT_TAKEOFF.iter().map(|&(alt, oat, roll, over)| {
        (
            format!("Fig. 5-4, {alt:.0} ft, {oat:.0} C"),
            Field {
                pressure_altitude_ft: alt,
                temperature_delta: oat_deviation(alt, oat),
                ..Field::default()
            },
            roll,
            over,
        )
    }))
    .collect()
}

/// The training landings: the source, its conditions and the ground roll, ft.
fn landing_rows() -> Vec<(String, Field, f64)> {
    std::iter::once(("POH page iii, sea level ISA".to_owned(), Field::default(), LANDING_GROUND_ROLL_FT))
        .chain(HELD_OUT_LANDING.iter().map(|&(alt, oat, roll)| {
            (
                format!("Section 5 table, {alt:.0} ft, {oat:.0} C"),
                Field {
                    pressure_altitude_ft: alt,
                    temperature_delta: oat_deviation(alt, oat),
                    ..Field::default()
                },
                roll,
            )
        }))
        .collect()
}

/// Gates ST5's and ST10's rolls (docs/design/m7-stance-plan.md): the 11 rows' flights on the strips, on
/// the wheels that this process flies, without the handbook's distances.
#[test]
#[ignore = "gates ST5 and ST10, the harness's rolls on the strips' wheels: by hand, in release"]
fn st10_the_rolls_keep_the_tail_up() {
    let version = worn(poh_aircraft()).version;
    let mut failures = Vec::new();
    let mut judge = |what: String, flown: Result<(String, Watch), String>| match flown {
        Ok((said, watch)) => {
            println!("ST10, version {version}, {what}: {said}; {watch}");
            if watch.clear[1] <= 0.0 || watch.clear[2] <= 0.0 {
                failures.push(format!("{what}: the tail touches"));
            }
        }
        Err(e) => {
            println!("ST10, version {version}, {what}: FAILED {e}");
            failures.push(format!("{what}: {e}"));
        }
    };
    let named = |f: &Field| format!("{:.0} ft, ISA {:+.1}", f.pressure_altitude_ft, f.temperature_delta);
    for (_, field, ..) in take_off_rows() {
        let flown = take_off(field, true, 4).map(|t| {
            let rolled = format!("rolls {:.0} ft, off at {:.1} KIAS", t.ground_roll_ft, t.lift_off_kias);
            (rolled, t.watch)
        });
        judge(format!("take-off, {}", named(&field)), flown);
    }
    for (_, field, _) in landing_rows() {
        let flown = landing(field, true).map(|l| {
            let down = format!("down at {:.1} KIAS, sinking {:.2} m/s", l.touchdown_kias, l.touchdown_sink);
            (format!("{down}, rolls {:.0} ft", l.ground_roll_ft), l.watch)
        });
        judge(format!("landing, {}", named(&field)), flown);
    }
    println!("fails: {failures:?}");
    assert!(failures.is_empty());
}

/// How long our tail's corner is under the ground in the six landing rolls, and at what speeds and
/// pitch (docs/design/m7-stance-plan.md, "ST10"). A report for the ground fit, without the handbook's
/// distances.
#[test]
#[ignore = "a report, the tail in the landing rolls on the strips' wheels: by hand, in release"]
fn the_tail_under_the_ground() {
    let version = worn(poh_aircraft()).version;
    for (_, field, _) in landing_rows() {
        let mut run = landing_start(field, true).expect("the start");
        run.moments = Some(vec![]);
        let l = fly_landing(&mut run).expect("the landing");
        let s = &run.taxi.legacy;
        let weight = mass_properties(&run.taxi.aircraft, s.fuel).mass * 9.80665;
        let all = run.moments.take().expect("the moments");
        // From the touchdown, whose distance to rest is the roll.
        let end = *all.last().expect("a moment");
        let down = all.iter().position(|m| end.gone - m.gone <= l.ground_roll_ft * FOOT).expect("the roll");
        let roll = &all[down..];
        let (t0, x0) = (roll[0].time, roll[0].gone);
        println!(
            "version {version}, {:.0} ft, ISA {:+.1}: down at {:.1} KIAS, rolls {:.0} ft in {:.1} s",
            field.pressure_altitude_ft,
            field.temperature_delta,
            l.touchdown_kias,
            l.ground_roll_ft,
            end.time - t0
        );
        let mean = |v: &[Moment]| v.iter().map(|m| m.mains).sum::<f64>() / v.len() as f64 / weight;
        for under in roll.chunk_by(|a, b| (a.tail < 0.0) == (b.tail < 0.0)) {
            let (a, b) = (under[0], under[under.len() - 1]);
            let highest = under.iter().map(|m| m.pitch).fold(f64::NEG_INFINITY, f64::max);
            let lowest = under.iter().map(|m| m.tail).fold(f64::INFINITY, f64::min);
            println!(
                "  the tail {}: {:.2} to {:.2} s, {:.1} to {:.1} KIAS, {:.0}% of the roll's length; pitch {:+.1}° \
                 to {:+.1}°, at the most {:+.1}°; its least height {lowest:+.3} m; the mains carry {:.2} of the weight",
                if a.tail < 0.0 { "UNDER" } else { "clear" },
                a.time - t0,
                b.time - t0,
                a.kias,
                b.kias,
                100.0 * (b.gone - a.gone) / (end.gone - x0),
                a.pitch.to_degrees(),
                b.pitch.to_degrees(),
                highest.to_degrees(),
                mean(under)
            );
        }
        println!("  over the whole roll the mains carry {:.2} of the weight", mean(roll));
    }
}

/// The reported rows (section 4, "Reported, not gated"): each training row's ground roll on both
/// airs beside the handbook's, at the estimates. Run once, its output committed before it's read.
#[test]
#[ignore = "the reported run: m7-calibration-ground-harness.md"]
fn ground_rows_at_the_estimates() {
    for (name, field, roll, over) in &take_off_rows() {
        for strips in [false, true] {
            let air = if strips { "strips" } else { "legacy" };
            match take_off(*field, strips, 4) {
                Ok(t) => println!(
                    "take-off | {name} | {air} | roll {:.0} ft (handbook {roll:.0}, {:+.1}%) | over 50 ft {:.0} ft (handbook {over:.0}, {:+.1}%) | lift-off {:.1} KIAS | 50 ft {:.1} KIAS | residual {:.1e} m/s",
                    t.ground_roll_ft,
                    100.0 * (t.ground_roll_ft / roll - 1.0),
                    t.over_50ft_ft,
                    100.0 * (t.over_50ft_ft / over - 1.0),
                    t.lift_off_kias,
                    t.at_50ft_kias,
                    t.residual
                ),
                Err(e) => println!("take-off | {name} | {air} | failed: {e}"),
            }
        }
    }
    for (name, field, roll) in &landing_rows() {
        for strips in [false, true] {
            let air = if strips { "strips" } else { "legacy" };
            match landing(*field, strips) {
                Ok(l) => println!(
                    "landing | {name} | {air} | roll {:.0} ft (handbook {roll:.0}, {:+.1}%) | touchdown {:.1} KIAS, sink {:.2} m/s | at rest at {:.2} s | residual {:.1e} m/s",
                    l.ground_roll_ft,
                    100.0 * (l.ground_roll_ft / roll - 1.0),
                    l.touchdown_kias,
                    l.touchdown_sink,
                    l.at_rest_s,
                    l.residual
                ),
                Err(e) => println!("landing | {name} | {air} | failed: {e}"),
            }
        }
    }
}

/// R2's and R4's failures, looked into before the as-run (m7-calibration-ground-harness.md,
/// "As run"): R2's records, the motion the settle leaves and the forces without the airframe;
/// where the handbook start's wing solve fails closed, by the shaft's speed, the pose and the
/// aircraft. Its output is `docs/design/m7-calibration-runs/01-r2-r4-diagnosis.txt`.
#[test]
#[ignore = "a diagnosis run: m7-calibration-ground-harness.md"]
fn r2_r4_diagnosis() {
    let mut taxi = check_7_taxi(true);
    taxi.legacy.rpm = 0.0;
    taxi.settle_strips(&neutral_controls()).unwrap();
    let mut parked = neutral_controls();
    (parked.brake_left, parked.brake_right) = (1.0, 1.0);
    AIR.set(Some(Vec::new()));
    for _ in 0..(STATIC_SETTLE_S * 120.0) as usize + 240 {
        taxi.tick(&parked).unwrap();
    }
    let r = AIR.take().unwrap();
    for k in [0, 1, 4, 100, 2399, 2400, r.len() - 1] {
        println!("R2 evaluation {k}: force {:?} N, moment {:?} N m", r[k].force, r[k].moment);
    }
    let s = &taxi.legacy;
    println!(
        "R2 at the end: {} rpm, velocity {:?} m/s, rates {:?} rad/s",
        s.rpm,
        s.velocity,
        sub(s.omega, unrotate(s.attitude, EARTH_RATE))
    );
    let without =
        evaluate_forces_without_airframe(&taxi.probe(&taxi.state), &parked, &taxi.env, &taxi.smooth).unwrap();
    println!(
        "R2 at the end, the forces without the airframe: {:?} N, {:?} N m",
        without.force, without.moment
    );

    let at = |t: &Taxi| {
        let p = pose(&t.legacy, &t.env);
        (p.pitch / DEG, p.height, mass_properties(&t.aircraft, t.legacy.fuel).mass)
    };
    let handbook = Taxi::handbook(worn, Field::default(), 0.0, 0.0).unwrap();
    let check_7 = Taxi::new_on(worn, 0.0, 144.0, [0.0; 2]).unwrap();
    println!("R4's start (handbook, sea level ISA): pitch, CG height, mass {:?}", at(&handbook));
    println!("check 7's start: pitch, CG height, mass {:?}", at(&check_7));
    let memory = |t: &Taxi, rpm: f64| {
        let s = SimulationState { rpm, ..t.legacy.clone() };
        let h = Harness::with_profile(t.smooth.clone()).unwrap();
        h.initial_memory(&t.env, &s, &neutral_controls(), &mut h.scratch())
            .map(|_| "converges")
            .map_err(|e| e.to_string())
    };
    for rpm in [0.0, 100.0, 300.0, 500.0, 700.0, 1000.0, 1500.0, 2400.0] {
        println!(
            "at {rpm} rpm: R4's start {:?}; check 7's start {:?}",
            memory(&handbook, rpm),
            memory(&check_7, rpm)
        );
    }
    let mut mixed = check_7.clone();
    (mixed.legacy.attitude, mixed.legacy.position, mixed.env) =
        (handbook.legacy.attitude, handbook.legacy.position, handbook.env.clone());
    println!("check 7's trainer at R4's pose, 700 rpm: {:?}", memory(&mixed, 700.0));
    let mut level = handbook.clone();
    level.legacy.attitude = check_7.legacy.attitude;
    println!(
        "R4's aircraft at check 7's attitude (level, heading 000), 700 rpm: {:?}",
        memory(&level, 700.0)
    );
    for drop in [0.05, 0.1, 0.2, 0.4] {
        let t = Taxi::handbook(worn, Field::default(), drop, 0.0).unwrap();
        println!("R4's start raised {drop} m, 700 rpm: {:?}", memory(&t, 700.0));
    }
}

/// Slice 2 step 5's gate S5 (docs/design/m7-strip-step5.md): the strips' contact ticks through the
/// production branch are the ground-roll harness's, to the bit, at every tick: the public state,
/// the ground memory, the strips' memory and the contact tick's mean force.
mod through_production {
    use super::*;
    use crate::ground::taxi::tests::the_same_through_production;

    /// The two traces' ticks both in contact mode and out of it, so the hand-over is in them.
    fn both_modes(contact: &[bool]) {
        assert!(contact.contains(&true) && contact.contains(&false), "{:?}", runs(contact));
    }

    fn handbook_take_off() {
        let t = take_off(Field::default(), true, 4).unwrap();
        assert!(t.over_50ft_ft > t.ground_roll_ft && t.ground_roll_ft > 0.0, "it rolls and it climbs");
    }

    fn handbook_landing() {
        assert!(landing(Field::default(), true).unwrap().ground_roll_ft > 0.0);
    }

    /// Check 7's start on the systems trainer, its systems running, on the strips.
    fn systems_taxi() -> Taxi {
        let taxi = Taxi::live_on(worn, 0.0, 144.0, [0.0; 2]).unwrap();
        taxi.with_strips_and_systems(&neutral_controls()).unwrap()
    }

    fn check_7_with_systems() {
        let mut taxi = systems_taxi();
        let start = pose(&taxi.legacy, &taxi.env).height;
        let mut pilot = Pilot::default();
        let up = scripted(&mut taxi, 70.0, |p, t| pilot.take_off(p, t), |p, _| p.height - start >= 15.24);
        assert!(up.failure.is_none() && !up.crashed, "{:?}", up.failure);
        assert!(up.poses.last().unwrap().height - start >= 15.24, "it reaches 50 ft");
        both_modes(&up.contact);
    }

    /// Check 8's start: the strips' trim at 55 kt, 30 m up, with the systems running.
    fn landing_with_systems() -> Taxi {
        let mut taxi = systems_taxi();
        let trimmed = check_8_taxi(true);
        let systems = taxi.legacy.systems.clone();
        let live = taxi.live.as_ref().unwrap();
        let (memory, running) = (live.memory.clone(), live.running);
        taxi.resume(SimulationState { systems, ..trimmed.legacy }, memory).unwrap();
        taxi.settle_strips(&Controls { systems: running, ..neutral_controls() }).unwrap();
        taxi
    }

    fn check_8_with_systems() {
        let mut taxi = landing_with_systems();
        let mut pilot = Pilot::default();
        let down =
            scripted(&mut taxi, 120.0, |p, t| pilot.land(p, t), |p: &Pose, t| t > 5.0 && p.speed < 0.3);
        assert!(down.failure.is_none() && !down.crashed, "{:?}", down.failure);
        assert!(down.poses.last().unwrap().speed < 0.3, "it comes to rest");
        both_modes(&down.contact);
    }

    /// Gate S7 in the landing roll: from the public state and its memories alone, through JSON, one
    /// second after the wheels take the weight, the next 20 s are the uninterrupted flight's at every
    /// tick. The air's is in strips/gate_s.rs.
    #[test]
    fn s7_a_landing_roll_resumes_from_its_state_and_memory_to_the_bit() {
        PRODUCTION.set(true);
        let mut taxi = landing_with_systems();
        let running = taxi.live.as_ref().unwrap().running;
        let mut pilot = Pilot::default();
        let mut fly = |taxi: &mut Taxi, tick: usize| {
            let controls = pilot.land(&pose(&taxi.legacy, &taxi.env), tick as f64 / 120.0);
            taxi.tick(&controls).unwrap_or_else(|e| panic!("tick {tick}: {e:?}"));
            checked_controls(&Controls { systems: running, ..controls }).unwrap()
        };
        let (mut tick, mut rolling) = (0, 0);
        while rolling < 120 {
            fly(&mut taxi, tick);
            tick += 1;
            rolling += usize::from(taxi.legacy.contact_mode && wheels_turn(&taxi));
            assert!(tick < 120 * 60, "it lands");
        }
        let (env, _, installation, public) = taxi.production().unwrap();
        let speed = norm(public.velocity);
        assert!(public.contact_mode && speed > 5.0, "still rolling, at {speed} m/s");
        let json = serde_json::to_string(&public).unwrap();
        let mut resumed: SimulationState = serde_json::from_str(&json).unwrap();
        for k in 1..=2400 {
            let controls = fly(&mut taxi, tick);
            tick += 1;
            let (_, _, _, straight) = taxi.production().unwrap();
            let admit = crate::strips::live::Admit::new();
            resumed = crate::dynamics::advance(&resumed, &controls, &env, &installation, PHYSICS_DT).unwrap();
            drop(admit);
            assert_eq!(format!("{resumed:?}"), format!("{straight:?}"), "tick {k}");
        }
        eprintln!("S7: 2400 ticks identical from {speed:.1} m/s in the landing roll");
        PRODUCTION.set(false);
    }

    /// Whether the wheels turn, as they do from the touchdown.
    fn wheels_turn(taxi: &Taxi) -> bool {
        taxi.legacy.wheels.iter().any(|w| w.abs() > 1.0)
    }

    #[test]
    fn s5_the_handbook_take_off_and_landing_are_the_harness_s() {
        the_same_through_production(&[
            ("the handbook take-off", handbook_take_off),
            ("the handbook landing", handbook_landing),
        ]);
    }

    #[test]
    fn s5_checks_7_and_8_with_systems_are_the_harness_s() {
        the_same_through_production(&[
            ("check 7 with systems", check_7_with_systems),
            ("check 8 with systems", check_8_with_systems),
        ]);
    }
}
