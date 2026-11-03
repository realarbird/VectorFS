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

/// Turns held keys and the first connected controller into flight controls.
#[derive(Debug, Clone, Default)]
pub struct Input {
    /// Trim, throttle and flaps persist here; stick deflections are added on top every poll.
    pub controls: Controls,
    pub mapping: AxisMapping,
    /// The controller name, or "Keyboard".
    pub device: String,
    keys: HashSet<Key>,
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

    /// Forgets held keys, for when the window loses focus.
    pub fn release_all(&mut self) {
        self.keys.clear();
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
        c.brake_left = held(Key::Brakes);
        c.brake_right = held(Key::Brakes);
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
        c.aileron = (c.aileron + roll * 0.7).clamp(-1.0, 1.0);
        c.elevator = (c.elevator + pitch * 0.6).clamp(-1.0, 1.0);
        c.rudder = (c.rudder + yaw * 0.7).clamp(-1.0, 1.0);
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
