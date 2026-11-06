//! Keyboard and controller input, bindings and response curves.
//!
//! Bindings, rates and the axis curve follow the web build's `InputManager`: arrow keys fly the
//! yoke, A and D the rudder, W and S move the throttle, Q and E the trim, B holds the brakes.
//! Controllers are read on their own thread in the standard gamepad layout.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use gilrs::{Axis, Button, Gilrs};
use vfs_core::systems::{LIGHT_DIMMER_COUNT, MagnetoPosition, SystemsDefinition};
use vfs_core::types::Controls;

const POLL_INTERVAL: Duration = Duration::from_millis(8);
const THROTTLE_RATE: f64 = 0.3;
const PAD_THROTTLE_RATE: f64 = 0.25;
const TRIM_RATE: f64 = 0.12;

/// Keys with a flight binding. The shell maps its window system's key codes onto these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    RudderLeft,
    RudderRight,
    ThrottleUp,
    ThrottleDown,
    TrimDown,
    TrimUp,
    Brakes,
    Pause,
    Camera,
    Panel,
    Flaps,
}

/// One-shot commands, sent on the first press of a key rather than while it is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Pause,
    Camera,
    Panel,
    Flaps,
}

/// Which controller axis drives each control, with the shared dead zone and response curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisMapping {
    pub roll: usize,
    pub pitch: usize,
    pub yaw: usize,
    pub throttle: usize,
    pub deadzone: f64,
    pub curve: f64,
    pub absolute_throttle: bool,
}

impl Default for AxisMapping {
    fn default() -> Self {
        Self { roll: 0, pitch: 1, yaw: 2, throttle: 3, deadzone: 0.06, curve: 1.35, absolute_throttle: false }
    }
}

impl AxisMapping {
    /// Clamps the dead zone and curve to the ranges the settings allow.
    pub fn checked(self) -> Self {
        Self { deadzone: self.deadzone.clamp(0.0, 0.4), curve: self.curve.clamp(0.5, 3.0), ..self }
    }

    /// Removes the dead zone, rescales the rest to the full range and applies the curve.
    pub fn shape(&self, value: f64) -> f64 {
        let magnitude = value.abs();
        if magnitude < self.deadzone {
            return 0.0;
        }
        value.signum() * ((magnitude - self.deadzone) / (1.0 - self.deadzone)).powf(self.curve)
    }
}

/// A controller in the standard gamepad layout: axes are left x, left y, right x, right y, left z
/// and right z, with up negative; buttons are values from 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Pad {
    pub name: String,
    pub axes: [f64; 6],
    pub buttons: [f64; 17],
}

/// Index order matches the standard gamepad mapping, so button 6 and 7 are the triggers.
const BUTTONS: [Button; 17] = [
    Button::South,
    Button::East,
    Button::West,
    Button::North,
    Button::LeftTrigger,
    Button::RightTrigger,
    Button::LeftTrigger2,
    Button::RightTrigger2,
    Button::Select,
    Button::Start,
    Button::LeftThumb,
    Button::RightThumb,
    Button::DPadUp,
    Button::DPadDown,
    Button::DPadLeft,
    Button::DPadRight,
    Button::Mode,
];

/// A control a cockpit lever, wheel, pedal, knob or switch can work with the mouse, by its
/// interaction-map channel. Values are numbers: switches are 0 or 1, and a knob's value is the
/// simulator's for that position, such as a magneto switch position or a fuel selector slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    Elevator,
    Aileron,
    Rudder,
    Throttle,
    Trim,
    Flaps,
    BrakeLeft,
    BrakeRight,
    /// `engine.mixture`: 0 idle cut-off to 1 full rich.
    Mixture,
    /// `engine.magnetos`: the switch's position in [`MAGNETOS`] order, OFF 0 to START 4. START
    /// springs back to BOTH when let go.
    Magnetos,
    /// `fuel.selector`: the slot of the selector position the aircraft defines.
    FuelSelector,
    /// `fuel.shutoff`: 1 while the firewall valve is pushed in and fuel can flow, 0 pulled shut,
    /// as the interaction map has it. The simulator's `shutoff` is the opposite: true when shut.
    FuelValve,
    /// `fuel.aux_pump`.
    FuelPump,
    /// `elec.master_bat`.
    MasterBattery,
    /// `elec.master_alt`.
    MasterAlternator,
    /// `elec.avionics_master`.
    AvionicsMaster,
    /// `elec.pitot_heat`.
    PitotHeat,
    /// `brakes.parking`: 1 while set.
    ParkingBrake,
    /// `pitot_static.alt_static`: 1 while the alternate static source is open.
    AlternateStatic,
    /// `lights.<id>`: the switch the aircraft's lighting gives that id, by its slot.
    LightSwitch(u8),
    /// `lights.<id>_dimmer`: the dimmer the aircraft's lighting gives that id, by its index, 0 to 1.
    Dimmer(u8),
    /// `elec.breaker.<id>`: the breaker of the circuit the aircraft gives that id, by its slot. 1
    /// while pushed in, commanding the circuit closed; a tripped breaker can still be pushed in.
    Breaker(u8),
}

/// The magneto switch's positions in its detent order, which [`Channel::Magnetos`] counts.
pub const MAGNETOS: [MagnetoPosition; 5] = [
    MagnetoPosition::Off,
    MagnetoPosition::Right,
    MagnetoPosition::Left,
    MagnetoPosition::Both,
    MagnetoPosition::Start,
];

/// The magneto position an interaction map's detent names, such as `both`.
pub fn magneto_named(name: &str) -> Option<MagnetoPosition> {
    Some(match name {
        "off" => MagnetoPosition::Off,
        "right" => MagnetoPosition::Right,
        "left" => MagnetoPosition::Left,
        "both" => MagnetoPosition::Both,
        "start" => MagnetoPosition::Start,
        _ => return None,
    })
}

impl Channel {
    /// The channel an interaction map names, such as `controls.throttle` or `engine.mixture`.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "controls.elevator" => Self::Elevator,
            "controls.aileron" => Self::Aileron,
            "controls.rudder" => Self::Rudder,
            "controls.throttle" => Self::Throttle,
            "controls.trim" => Self::Trim,
            "controls.flaps" => Self::Flaps,
            "controls.brake_left" => Self::BrakeLeft,
            "controls.brake_right" => Self::BrakeRight,
            "engine.mixture" => Self::Mixture,
            "engine.magnetos" => Self::Magnetos,
            "fuel.selector" => Self::FuelSelector,
            "fuel.shutoff" => Self::FuelValve,
            "fuel.aux_pump" => Self::FuelPump,
            "elec.master_bat" => Self::MasterBattery,
            "elec.master_alt" => Self::MasterAlternator,
            "elec.avionics_master" => Self::AvionicsMaster,
            "elec.pitot_heat" => Self::PitotHeat,
            "brakes.parking" => Self::ParkingBrake,
            "pitot_static.alt_static" => Self::AlternateStatic,
            _ => return None,
        })
    }

    /// The channel an interaction map names on an aircraft with `systems`: [`Channel::named`]'s,
    /// or a light switch, dimmer or breaker the aircraft defines with that id.
    pub fn resolve(name: &str, systems: Option<&SystemsDefinition>) -> Option<Self> {
        if let Some(channel) = Self::named(name) {
            return Some(channel);
        }
        let systems = systems?;
        if let Some(id) = name.strip_prefix("elec.breaker.") {
            let circuit = systems.electrical.circuits.iter().find(|c| c.id == id)?;
            return (circuit.slot < 64).then_some(Self::Breaker(circuit.slot));
        }
        let lighting = systems.lighting.as_ref()?;
        let id = name.strip_prefix("lights.")?;
        if let Some(dimmer) = id.strip_suffix("_dimmer") {
            let dimmer = lighting.dimmers.iter().find(|d| d.id == dimmer)?;
            return (usize::from(dimmer.index) < LIGHT_DIMMER_COUNT).then_some(Self::Dimmer(dimmer.index));
        }
        let switch = lighting.switches.iter().find(|s| s.id == id)?;
        (switch.slot < 64).then_some(Self::LightSwitch(switch.slot))
    }

    /// Whether it stays where it is left, like the throttle, rather than springing back, like the
    /// yoke and the brakes.
    pub fn persists(self) -> bool {
        !matches!(self, Self::Elevator | Self::Aileron | Self::Rudder | Self::BrakeLeft | Self::BrakeRight)
    }

    /// Whether it is one of the aircraft's systems, which only an aircraft that has them flies.
    pub fn is_system(self) -> bool {
        matches!(
            self,
            Self::Mixture
                | Self::Magnetos
                | Self::FuelSelector
                | Self::FuelValve
                | Self::FuelPump
                | Self::MasterBattery
                | Self::MasterAlternator
                | Self::AvionicsMaster
                | Self::PitotHeat
                | Self::ParkingBrake
                | Self::AlternateStatic
                | Self::LightSwitch(_)
                | Self::Dimmer(_)
                | Self::Breaker(_)
        )
    }

    /// Its lowest and highest values.
    pub fn range(self) -> (f64, f64) {
        match self {
            Self::Elevator | Self::Aileron | Self::Rudder | Self::Trim => (-1.0, 1.0),
            Self::Magnetos => (0.0, (MAGNETOS.len() - 1) as f64),
            Self::FuelSelector => (0.0, f64::from(u8::MAX)),
            _ => (0.0, 1.0),
        }
    }

    /// Its value in `controls`, or `None` for a system `controls` does not carry.
    pub fn of(self, controls: &Controls) -> Option<f64> {
        let flag = |on: bool| if on { 1.0 } else { 0.0 };
        let flight = |c: Controls| match self {
            Self::Elevator => Some(c.elevator),
            Self::Aileron => Some(c.aileron),
            Self::Rudder => Some(c.rudder),
            Self::Throttle => Some(c.throttle),
            Self::Trim => Some(c.trim),
            Self::Flaps => Some(c.flaps),
            Self::BrakeLeft => Some(c.brake_left),
            Self::BrakeRight => Some(c.brake_right),
            _ => None,
        };
        if !self.is_system() {
            return flight(*controls);
        }
        let s = controls.systems?;
        Some(match self {
            Self::Mixture => s.engine.mixture,
            Self::Magnetos => MAGNETOS.iter().position(|&m| m == s.engine.magnetos)? as f64,
            Self::FuelSelector => f64::from(s.fuel.selector),
            Self::FuelValve => flag(!s.fuel.shutoff),
            Self::FuelPump => flag(s.fuel.auxiliary_pump),
            Self::MasterBattery => flag(s.electrical.master_battery),
            Self::MasterAlternator => flag(s.electrical.master_alternator),
            Self::AvionicsMaster => flag(s.electrical.avionics_master),
            Self::PitotHeat => flag(s.electrical.pitot_heat),
            Self::ParkingBrake => flag(s.parking_brake),
            Self::AlternateStatic => flag(s.alternate_static),
            Self::LightSwitch(slot) => flag(s.lights.switches_on & bit(slot)? != 0),
            Self::Dimmer(index) => *s.lights.dimmers.get(usize::from(index))?,
            Self::Breaker(slot) => flag(s.electrical.breakers_closed & bit(slot)? != 0),
            _ => return None,
        })
    }

    /// Sets it to `value`, already in its range, in `controls`. A system `controls` does not
    /// carry is left alone.
    fn set(self, controls: &mut Controls, value: f64) {
        let on = value >= 0.5;
        let systems = controls.systems.as_mut();
        match (self, systems) {
            (Self::Elevator, _) => controls.elevator = value,
            (Self::Aileron, _) => controls.aileron = value,
            (Self::Rudder, _) => controls.rudder = value,
            (Self::Throttle, _) => controls.throttle = value,
            (Self::Trim, _) => controls.trim = value,
            (Self::Flaps, _) => controls.flaps = value,
            (Self::BrakeLeft, _) => controls.brake_left = value,
            (Self::BrakeRight, _) => controls.brake_right = value,
            (_, None) => {}
            (Self::Mixture, Some(s)) => s.engine.mixture = value,
            (Self::Magnetos, Some(s)) => s.engine.magnetos = MAGNETOS[value.round() as usize],
            (Self::FuelSelector, Some(s)) => s.fuel.selector = value.round() as u8,
            (Self::FuelValve, Some(s)) => s.fuel.shutoff = !on,
            (Self::FuelPump, Some(s)) => s.fuel.auxiliary_pump = on,
            (Self::MasterBattery, Some(s)) => s.electrical.master_battery = on,
            (Self::MasterAlternator, Some(s)) => s.electrical.master_alternator = on,
            (Self::AvionicsMaster, Some(s)) => s.electrical.avionics_master = on,
            (Self::PitotHeat, Some(s)) => s.electrical.pitot_heat = on,
            (Self::ParkingBrake, Some(s)) => s.parking_brake = on,
            (Self::AlternateStatic, Some(s)) => s.alternate_static = on,
            (Self::LightSwitch(slot), Some(s)) => set_bit(&mut s.lights.switches_on, slot, on),
            (Self::Dimmer(index), Some(s)) => {
                if let Some(dimmer) = s.lights.dimmers.get_mut(usize::from(index)) {
                    *dimmer = value;
                }
            }
            (Self::Breaker(slot), Some(s)) => set_bit(&mut s.electrical.breakers_closed, slot, on),
        }
    }
}

/// The mask of bit `slot`, or `None` past the 64 a mask holds.
fn bit(slot: u8) -> Option<u64> {
    1_u64.checked_shl(u32::from(slot))
}

fn set_bit(mask: &mut u64, slot: u8, on: bool) {
    if let Some(bit) = bit(slot) {
        if on { *mask |= bit } else { *mask &= !bit }
    }
}

/// Turns held keys, the first connected controller and cockpit controls held with the mouse into
/// flight controls.
#[derive(Debug, Clone, Default)]
pub struct Input {
    /// Trim, throttle and flaps persist here; stick deflections are added on top every poll.
    pub controls: Controls,
    pub mapping: AxisMapping,
    /// The controller name, or "Keyboard".
    pub device: String,
    keys: HashSet<Key>,
    /// Yoke and pedal deflections and brake pressure the mouse holds, added like a stick's.
    held: Controls,
}

impl Input {
    /// Starts from trimmed controls, such as those the simulator settles on at spawn.
    pub fn set_base(&mut self, controls: Controls) {
        self.controls = controls;
    }

    /// Records a key change and returns the action a fresh press triggers.
    pub fn key(&mut self, key: Key, pressed: bool, repeat: bool) -> Option<Action> {
        if !pressed {
            self.keys.remove(&key);
            return None;
        }
        self.keys.insert(key);
        if repeat {
            return None;
        }
        let action = match key {
            Key::Pause => Action::Pause,
            Key::Camera => Action::Camera,
            Key::Panel => Action::Panel,
            Key::Flaps => Action::Flaps,
            _ => return None,
        };
        if action == Action::Flaps {
            self.cycle_flaps();
        }
        Some(action)
    }

    /// Forgets held keys and lets go of whatever the mouse holds, for when the window loses focus.
    pub fn release_all(&mut self) {
        self.keys.clear();
        self.held = Controls::default();
        self.let_go(Channel::Magnetos);
    }

    /// Moves `channel` to `value`, clamped to its range, as a hand on the cockpit control would.
    /// A control that persists stays there; the yoke, pedals and brakes hold `value` as a
    /// deflection until [`Input::let_go`].
    pub fn hold(&mut self, channel: Channel, value: f64) {
        let (low, high) = channel.range();
        let value = if value.is_finite() { value.clamp(low, high) } else { 0.0 };
        let controls = if channel.persists() { &mut self.controls } else { &mut self.held };
        channel.set(controls, value);
    }

    /// Lets go of `channel`: the yoke, pedals and brakes spring back, and so does the magneto
    /// switch from START to BOTH; the rest stay put.
    pub fn let_go(&mut self, channel: Channel) {
        if !channel.persists() {
            channel.set(&mut self.held, 0.0);
        }
        if channel == Channel::Magnetos
            && let Some(systems) = self.controls.systems.as_mut()
            && systems.engine.magnetos == MagnetoPosition::Start
        {
            systems.engine.magnetos = MagnetoPosition::Both;
        }
    }

    /// Where `channel` was last put: a persistent control's value, or the deflection the mouse
    /// holds on a springing one. A system the aircraft does not have reads 0.
    pub fn held(&self, channel: Channel) -> f64 {
        channel.of(if channel.persists() { &self.controls } else { &self.held }).unwrap_or(0.0)
    }

    /// Steps the flaps a third of their travel, wrapping from full back to up.
    pub fn cycle_flaps(&mut self) {
        let next = self.controls.flaps + 1.0 / 3.0;
        self.controls.flaps = if next > 1.01 { 0.0 } else { next.min(1.0) };
    }

    /// The controls to fly this frame, `dt` seconds after the last poll.
    pub fn poll(&mut self, dt: f64, pad: Option<&Pad>) -> Controls {
        let held = |key: Key| if self.keys.contains(&key) { 1.0 } else { 0.0 };
        let mut c = self.controls;
        let mut roll = held(Key::Right) - held(Key::Left);
        let mut pitch = held(Key::Down) - held(Key::Up);
        let mut yaw = held(Key::RudderRight) - held(Key::RudderLeft);
        c.throttle = (c.throttle + (held(Key::ThrottleUp) - held(Key::ThrottleDown)) * dt * THROTTLE_RATE)
            .clamp(0.0, 1.0);
        c.trim = (c.trim + (held(Key::TrimUp) - held(Key::TrimDown)) * dt * TRIM_RATE).clamp(-1.0, 1.0);
        c.brake_left = held(Key::Brakes).max(self.held.brake_left);
        c.brake_right = held(Key::Brakes).max(self.held.brake_right);
        self.device = pad.map_or_else(|| "Keyboard".to_owned(), |pad| pad.name.clone());
        if let Some(pad) = pad {
            let m = self.mapping;
            let axis = |index: usize| pad.axes.get(index).copied().unwrap_or(0.0);
            roll += m.shape(axis(m.roll));
            pitch += m.shape(axis(m.pitch));
            yaw += m.shape(axis(m.yaw));
            c.throttle = if m.absolute_throttle {
                ((1.0 - pad.axes.get(m.throttle).copied().unwrap_or(1.0)) / 2.0).clamp(0.0, 1.0)
            } else {
                (c.throttle - m.shape(axis(m.throttle)) * dt * PAD_THROTTLE_RATE).clamp(0.0, 1.0)
            };
            c.brake_left = c.brake_left.max(pad.buttons[6]);
            c.brake_right = c.brake_right.max(pad.buttons[7]);
        }
        c.aileron = (c.aileron + roll * 0.7 + self.held.aileron).clamp(-1.0, 1.0);
        c.elevator = (c.elevator + pitch * 0.6 + self.held.elevator).clamp(-1.0, 1.0);
        c.rudder = (c.rudder + yaw * 0.7 + self.held.rudder).clamp(-1.0, 1.0);
        self.controls.throttle = c.throttle;
        self.controls.trim = c.trim;
        c
    }
}

/// Reads controllers on a background thread. Without a controller subsystem it reports none.
pub struct Controllers {
    latest: Arc<Mutex<Option<Pad>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Controllers {
    pub fn start() -> Self {
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopping) = (latest.clone(), stop.clone());
        // Gilrs is not Send, so it is created on the thread that polls it.
        let thread = std::thread::Builder::new()
            .name("vectorfs-controllers".to_owned())
            .spawn(move || match Gilrs::new() {
                Ok(gilrs) => poll(gilrs, &shared, &stopping),
                Err(error) => log::warn!("controllers unavailable: {error}"),
            })
            .map_err(|error| log::warn!("controller thread failed to start: {error}"))
            .ok();
        Self { latest, stop, thread }
    }

    /// The first connected controller, as of its last poll.
    pub fn pad(&self) -> Option<Pad> {
        self.latest.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

impl Drop for Controllers {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn poll(mut gilrs: Gilrs, latest: &Mutex<Option<Pad>>, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        while gilrs.next_event().is_some() {}
        let pad = gilrs.gamepads().next().map(|(id, gamepad)| Pad {
            name: format!("{} ({id})", gamepad.name()),
            // gilrs reports up as positive; the standard layout reports it as negative.
            axes: [
                gamepad.value(Axis::LeftStickX),
                -gamepad.value(Axis::LeftStickY),
                gamepad.value(Axis::RightStickX),
                -gamepad.value(Axis::RightStickY),
                gamepad.value(Axis::LeftZ),
                gamepad.value(Axis::RightZ),
            ]
            .map(f64::from),
            buttons: BUTTONS
                .map(|button| f64::from(gamepad.button_data(button).map_or(0.0, |data| data.value()))),
        });
        *latest.lock().unwrap_or_else(|p| p.into_inner()) = pad;
        std::thread::sleep(POLL_INTERVAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_removes_dead_zone_and_keeps_sign() {
        let m = AxisMapping::default();
        assert_eq!(m.shape(0.05), 0.0);
        assert_eq!(m.shape(1.0), 1.0);
        assert_eq!(m.shape(-1.0), -1.0);
        let half = m.shape(0.53);
        assert!((half - 0.5_f64.powf(1.35)).abs() < 1e-12);
        assert_eq!(AxisMapping { deadzone: 0.9, curve: 9.0, ..m }.checked().deadzone, 0.4);
    }

    #[test]
    fn cockpit_controls_held_with_the_mouse_persist_or_spring_back() {
        assert_eq!(Channel::named("controls.brake_left"), Some(Channel::BrakeLeft));
        assert_eq!(Channel::named("engine.mixture"), Some(Channel::Mixture));
        assert_eq!(Channel::named("lights.beacon"), None, "not flown until its stage lands");
        assert_eq!(Channel::named("throttle"), None);

        let mut input = Input::default();
        input.set_base(Controls { elevator: -0.1, throttle: 0.5, ..Controls::default() });
        input.hold(Channel::Throttle, 0.8);
        input.hold(Channel::Flaps, 2.0);
        input.hold(Channel::Trim, f64::NAN);
        input.hold(Channel::Elevator, 0.3);
        input.hold(Channel::BrakeLeft, 0.6);
        input.key(Key::Up, true, false);
        let c = input.poll(0.0, None);
        assert_eq!((c.throttle, c.flaps, c.trim), (0.8, 1.0, 0.0), "clamped, and not a number is zero");
        assert!((c.elevator - (-0.1 + 0.3 - 0.6)).abs() < 1e-12, "mouse and keys both deflect: {c:?}");
        assert_eq!((c.brake_left, c.brake_right), (0.6, 0.0));
        assert_eq!((input.held(Channel::Elevator), input.held(Channel::Throttle)), (0.3, 0.8));

        for channel in [Channel::Throttle, Channel::Elevator, Channel::BrakeLeft] {
            input.let_go(channel);
        }
        input.key(Key::Up, false, false);
        let c = input.poll(0.0, None);
        assert_eq!((c.throttle, c.elevator, c.brake_left), (0.8, -0.1, 0.0), "only the throttle stays");

        input.hold(Channel::Rudder, -0.4);
        input.release_all();
        assert_eq!(input.poll(0.0, None).rudder, 0.0, "losing focus lets go");
    }

    /// Running controls like the trainer's: full rich on both magnetos, fuel on, both masters on.
    fn running() -> Controls {
        use vfs_core::systems::*;
        let systems = SystemsControls {
            engine: EngineControls { mixture: 1.0, magnetos: MagnetoPosition::Both, carb_heat: 0.0 },
            fuel: FuelControls { selector: 0, shutoff: false, auxiliary_pump: false },
            electrical: ElectricalControls {
                master_battery: true,
                master_alternator: true,
                avionics_master: true,
                pitot_heat: false,
                breakers_closed: 0,
            },
            lights: LightingControls { switches_on: 0, dimmers: [0.0; 4] },
            alternate_static: false,
            parking_brake: false,
        };
        Controls { systems: Some(systems), ..Controls::default() }
    }

    #[test]
    fn systems_switches_and_knobs_set_the_simulator_s_values() {
        let mut input = Input::default();
        input.set_base(running());
        input.hold(Channel::Mixture, 0.4);
        input.hold(Channel::FuelSelector, 2.0);
        input.hold(Channel::FuelValve, 0.0);
        input.hold(Channel::FuelPump, 1.0);
        input.hold(Channel::MasterAlternator, 0.0);
        input.hold(Channel::Magnetos, 1.0);
        let s = input.poll(0.0, None).systems.expect("systems");
        assert_eq!(s.engine.mixture, 0.4);
        assert_eq!((s.fuel.selector, s.fuel.shutoff, s.fuel.auxiliary_pump), (2, true, true));
        assert!(s.electrical.master_battery && !s.electrical.master_alternator);
        assert_eq!(s.engine.magnetos, MagnetoPosition::Right);
        assert_eq!(input.held(Channel::FuelValve), 0.0, "pulled out is shut");
        assert_eq!(Channel::FuelValve.of(&running()), Some(1.0), "running, the valve is pushed in");

        // The key is held at START to crank and springs back to BOTH when let go.
        input.hold(Channel::Magnetos, 4.0);
        assert_eq!(input.poll(0.0, None).systems.unwrap().engine.magnetos, MagnetoPosition::Start);
        input.let_go(Channel::Magnetos);
        assert_eq!(input.poll(0.0, None).systems.unwrap().engine.magnetos, MagnetoPosition::Both);
        input.hold(Channel::Magnetos, 4.0);
        input.release_all();
        assert_eq!(input.held(Channel::Magnetos), 3.0, "losing focus lets go of the key");
        input.hold(Channel::Magnetos, 2.0);
        input.let_go(Channel::Magnetos);
        assert_eq!(input.held(Channel::Magnetos), 2.0, "LEFT stays");

        // An aircraft without systems has none to work.
        let mut plain = Input::default();
        plain.hold(Channel::MasterBattery, 1.0);
        assert_eq!(plain.poll(0.0, None).systems, None);
        assert_eq!((Channel::Mixture.of(&Controls::default()), plain.held(Channel::Mixture)), (None, 0.0));
        assert_eq!(MAGNETOS.map(|m| magneto_named(&format!("{m:?}").to_lowercase())), MAGNETOS.map(Some));
    }

    #[test]
    fn lights_dimmers_breakers_heat_and_the_parking_brake_set_their_bits() {
        let mut input = Input::default();
        let mut base = running();
        base.systems.as_mut().unwrap().electrical.breakers_closed = 0b111;
        input.set_base(base);
        input.hold(Channel::LightSwitch(1), 1.0);
        input.hold(Channel::LightSwitch(4), 1.0);
        input.hold(Channel::LightSwitch(1), 0.0);
        input.hold(Channel::Dimmer(2), 0.4);
        input.hold(Channel::Dimmer(9), 1.0);
        input.hold(Channel::Breaker(1), 0.0);
        input.hold(Channel::Breaker(63), 1.0);
        input.hold(Channel::ParkingBrake, 1.0);
        input.hold(Channel::PitotHeat, 1.0);
        input.hold(Channel::AlternateStatic, 1.0);
        let s = input.poll(0.0, None).systems.unwrap();
        assert_eq!(s.lights.switches_on, 0b10000);
        assert_eq!(s.lights.dimmers, [0.0, 0.0, 0.4, 0.0], "a dimmer past the four is ignored");
        assert_eq!(s.electrical.breakers_closed, 0b101 | 1 << 63);
        assert!(s.parking_brake && s.electrical.pitot_heat && s.alternate_static);
        assert_eq!((input.held(Channel::Breaker(1)), input.held(Channel::Breaker(2))), (0.0, 1.0));
        assert_eq!(Channel::Dimmer(9).of(&input.controls), None);
        assert_eq!(Channel::named("brakes.parking"), Some(Channel::ParkingBrake));
        assert_eq!(Channel::resolve("elec.breaker.flaps", None), None, "no systems, no breakers");
    }

    #[test]
    fn keys_deflect_around_trimmed_controls() {
        let mut input = Input::default();
        input.set_base(Controls { elevator: -0.1, throttle: 0.5, ..Controls::default() });
        input.key(Key::Down, true, false);
        input.key(Key::ThrottleUp, true, false);
        let c = input.poll(1.0, None);
        assert!((c.elevator - 0.5).abs() < 1e-12);
        assert!((c.throttle - 0.8).abs() < 1e-12);
        input.key(Key::Down, false, false);
        input.key(Key::ThrottleUp, false, false);
        let c = input.poll(1.0, None);
        assert!((c.elevator + 0.1).abs() < 1e-12, "the stick recentres on release");
        assert!((c.throttle - 0.8).abs() < 1e-12, "the throttle stays where it was moved");
        assert_eq!(input.device, "Keyboard");
    }

    #[test]
    fn flaps_cycle_in_thirds_and_wrap() {
        let mut input = Input::default();
        let mut seen = Vec::new();
        for _ in 0..4 {
            assert_eq!(input.key(Key::Flaps, true, false), Some(Action::Flaps));
            assert_eq!(input.key(Key::Flaps, true, true), None, "a repeat does not step again");
            input.key(Key::Flaps, false, false);
            seen.push((input.controls.flaps * 3.0).round());
        }
        assert_eq!(seen, [1.0, 2.0, 3.0, 0.0]);
    }

    #[test]
    fn pad_triggers_brake_and_axes_add_to_keys() {
        let mut input = Input::default();
        let mut pad =
            Pad { name: "Test pad".to_owned(), axes: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0], buttons: [0.0; 17] };
        pad.buttons[7] = 0.75;
        let c = input.poll(0.1, Some(&pad));
        assert!((c.aileron - 0.7).abs() < 1e-12);
        assert_eq!((c.brake_left, c.brake_right), (0.0, 0.75));
        assert_eq!(input.device, "Test pad");
    }
}
