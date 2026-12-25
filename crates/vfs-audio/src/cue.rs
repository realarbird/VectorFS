//! What the synthesizer hears about the aircraft: a small Copy value the app sets once a frame.

use vfs_core::systems::{ElectricalLoadKind, MagnetoPosition, SystemsDefinition, SystemsFrame};
use vfs_core::types::{AircraftDefinition, SimulationSnapshot};

use crate::radio::Radio;

/// Where the listener is. The cabin hears the airframe-borne engine, the panel and the
/// electrics; outside hears the propeller and exhaust directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Listener {
    #[default]
    Cabin,
    Exterior,
}

/// Bits of [`Cue::toggles`].
pub mod toggle {
    pub const MASTER_BATTERY: u64 = 1 << 0;
    pub const MASTER_ALTERNATOR: u64 = 1 << 1;
    pub const AVIONICS_MASTER: u64 = 1 << 2;
    pub const PITOT_HEAT: u64 = 1 << 3;
    pub const AUX_PUMP: u64 = 1 << 4;
    pub const PARKING_BRAKE: u64 = 1 << 5;
    pub const ALTERNATE_STATIC: u64 = 1 << 6;
    pub const FUEL_SHUTOFF: u64 = 1 << 7;
    /// Light switch `n` is bit `LIGHTS + n`.
    pub const LIGHTS: u32 = 8;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cue {
    /// Simulation time; the synthesizer looks for edges (touchdowns, flap travel) only when it
    /// moves.
    pub time: f64,
    pub listener: Listener,
    /// False while paused, held or waiting for terrain: everything fades out.
    pub active: bool,
    pub crashed: bool,
    pub rpm: f32,
    pub combusting: bool,
    /// Manifold pressure as a share of the power range, 0 at closed throttle, 1 at full.
    pub load: f32,
    /// 0 smooth to 1 very rough: a single magneto, a lean cut-off, fuel starvation.
    pub roughness: f32,
    /// Starter motor drive, 0 off to 1 at a full-voltage bus.
    pub starter: f32,
    /// Helical propeller tip Mach number.
    pub tip_mach: f32,
    /// Indicated airspeed, m/s.
    pub airspeed: f32,
    /// Sideslip, rad.
    pub sideslip: f32,
    /// Flap extension, 0 up to 1 full.
    pub flaps: f32,
    pub flap_motor_powered: bool,
    /// The flight model's stall factor, 0 attached to 1 fully stalled.
    pub stall: f32,
    pub ground_speed: f32,
    /// Sink rate, m/s, positive descending.
    pub sink: f32,
    /// Nose, left and right gear normal loads, N.
    pub gear_loads: [f32; 3],
    pub gyro_powered: bool,
    pub avionics_powered: bool,
    pub fuel_pump_running: bool,
    /// Two-position switches and pull knobs, see [`toggle`].
    pub toggles: u64,
    pub breakers_closed: u64,
    /// Ignition key detent index, OFF 0 to START 4.
    pub key: u8,
    pub fuel_selector: u8,
    /// What the navigation radios are heard to say, which the app sets from its panel.
    pub radio: Radio,
}

impl Cue {
    /// Nothing at all: the state before the first frame.
    pub fn silent() -> Self {
        Self {
            time: 0.0,
            listener: Listener::Cabin,
            active: false,
            crashed: false,
            rpm: 0.0,
            combusting: false,
            load: 0.0,
            roughness: 0.0,
            starter: 0.0,
            tip_mach: 0.0,
            airspeed: 0.0,
            sideslip: 0.0,
            flaps: 0.0,
            flap_motor_powered: false,
            stall: 0.0,
            ground_speed: 0.0,
            sink: 0.0,
            gear_loads: [0.0; 3],
            gyro_powered: false,
            avionics_powered: false,
            fuel_pump_running: false,
            toggles: 0,
            breakers_closed: 0,
            key: 0,
            fuel_selector: 0,
            radio: Radio::default(),
        }
    }

    /// Reads a snapshot. Without systems (the legacy aircraft) the engine runs whenever it turns
    /// and the throttle stands in for manifold pressure.
    pub fn from_snapshot(
        snapshot: &SimulationSnapshot,
        aircraft: &AircraftDefinition,
        listener: Listener,
        active: bool,
    ) -> Self {
        let prop_diameter = aircraft.prop_diameter;
        let s = &snapshot.sensors;
        let speed_of_sound = if s.mach > 0.01 { s.tas / s.mach } else { 340.3 };
        let tip = std::f64::consts::PI * prop_diameter * s.rpm.max(0.0) / 60.0;
        let tip_mach = tip.hypot(s.tas.max(0.0)) / speed_of_sound;
        let mut cue = Self {
            time: s.time,
            listener,
            active,
            crashed: s.crashed,
            rpm: s.rpm as f32,
            combusting: s.rpm > 300.0 && !s.crashed,
            load: s.throttle as f32,
            tip_mach: tip_mach as f32,
            airspeed: s.ias as f32,
            sideslip: s.beta as f32,
            flaps: s.flaps as f32,
            flap_motor_powered: true,
            stall: s.stall as f32,
            ground_speed: s.ground_speed as f32,
            sink: (-s.vertical_speed) as f32,
            gear_loads: s.gear_loads.map(|load| load as f32),
            ..Self::silent()
        };
        if let Some(systems) = &snapshot.systems {
            cue.read_systems(systems, aircraft.systems.as_ref());
            let faults = snapshot.state.systems.as_ref().map(|state| state.faults);
            if faults.is_some_and(|f| f.auxiliary_fuel_pump_failed) {
                cue.fuel_pump_running = false;
            }
        }
        cue.sanitized()
    }

    fn read_systems(&mut self, systems: &SystemsFrame, definition: Option<&SystemsDefinition>) {
        let engine = &systems.engine;
        let electrical = &systems.electrical;
        let controls = &systems.controls;
        let bus = electrical.main_bus_v as f32;
        let live = bus > 10.0;
        self.combusting = engine.combusting && !self.crashed;
        self.load = ((engine.manifold_pressure_pa as f32 - 25_000.0) / 75_000.0).clamp(0.0, 1.0);
        let single = matches!(controls.engine.magnetos, MagnetoPosition::Left | MagnetoPosition::Right);
        let lean = 1.0 - (controls.engine.mixture as f32 / 0.2).clamp(0.0, 1.0);
        let starved = if systems.fuel.starved { 0.7 } else { 0.0 };
        self.roughness = (if single { 0.25 } else { 0.0 } + lean * 0.6 + starved).min(1.0);
        self.starter = if engine.starter_engaged { (bus / 24.0).clamp(0.0, 1.2) } else { 0.0 };
        let circuits = electrical.circuits;
        self.gyro_powered = circuits.map_or(live, |c| c.turn_coordinator_powered);
        self.flap_motor_powered = circuits.map_or(live, |c| c.flap_motor_powered);
        self.avionics_powered = match electrical.avionics_bus_v {
            Some(volts) => volts > 10.0,
            None => live && controls.electrical.avionics_master,
        };
        // With circuits, a load runs only while its own breaker and bus feed it.
        self.fuel_pump_running = match (circuits, definition) {
            (Some(circuits), Some(definition)) => definition
                .electrical
                .loads
                .iter()
                .filter(|load| matches!(load.consumer, ElectricalLoadKind::AuxiliaryFuelPump { .. }))
                .any(|load| {
                    1u64.checked_shl(u32::from(load.slot))
                        .is_some_and(|bit| circuits.powered_loads & bit != 0)
                }),
            _ => live && controls.fuel.auxiliary_pump,
        };
        let flag = |on: bool, bit: u64| if on { bit } else { 0 };
        let e = &controls.electrical;
        self.toggles = flag(e.master_battery, toggle::MASTER_BATTERY)
            | flag(e.master_alternator, toggle::MASTER_ALTERNATOR)
            | flag(e.avionics_master, toggle::AVIONICS_MASTER)
            | flag(e.pitot_heat, toggle::PITOT_HEAT)
            | flag(controls.fuel.auxiliary_pump, toggle::AUX_PUMP)
            | flag(controls.parking_brake, toggle::PARKING_BRAKE)
            | flag(controls.alternate_static, toggle::ALTERNATE_STATIC)
            | flag(controls.fuel.shutoff, toggle::FUEL_SHUTOFF)
            | controls.lights.switches_on << toggle::LIGHTS;
        self.breakers_closed = e.breakers_closed;
        self.key = controls.engine.magnetos as u8;
        self.fuel_selector = controls.fuel.selector;
    }

    /// Replaces anything non-finite and clamps every level to a range the voices are tuned for.
    pub fn sanitized(mut self) -> Self {
        fn clean(value: f32, low: f32, high: f32) -> f32 {
            if value.is_finite() { value.clamp(low, high) } else { 0.0 }
        }
        self.rpm = clean(self.rpm, 0.0, 4_000.0);
        self.load = clean(self.load, 0.0, 1.0);
        self.roughness = clean(self.roughness, 0.0, 1.0);
        self.starter = clean(self.starter, 0.0, 1.2);
        self.tip_mach = clean(self.tip_mach, 0.0, 1.2);
        self.airspeed = clean(self.airspeed, 0.0, 150.0);
        self.sideslip = clean(self.sideslip, -1.0, 1.0);
        self.flaps = clean(self.flaps, 0.0, 1.0);
        self.stall = clean(self.stall, 0.0, 1.0);
        self.ground_speed = clean(self.ground_speed, 0.0, 150.0);
        self.sink = clean(self.sink, -50.0, 50.0);
        self.gear_loads = self.gear_loads.map(|load| clean(load, 0.0, 1e6));
        if !self.time.is_finite() {
            self.time = 0.0;
        }
        self
    }
}
