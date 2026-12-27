//! The pilot's view from the left seat: the cockpit model with live instruments, and the flight
//! controls worked with the mouse.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use vfs_avionics::{CockpitAvionicsAtlas, Knob, cockpit_panel_uv_rects};
use vfs_core::systems::SystemsDefinition;
use vfs_core::types::{AircraftDefinition, Controls, SimulationSnapshot};
use vfs_input::{Channel, Input, MAGNETOS, magneto_named};
use vfs_model::{
    AircraftModelPass, BODY_TO_MODEL_DMAT3, BodyTransform, Detent, GlbAsset, Interaction, InteractionMap,
    JointValues, MODEL_TO_BODY_DMAT3, ModelController, Ray, Visibility,
};
use vfs_render::glam::DVec3;
use vfs_render::{Exposure, FrameInputs, Gpu};

use crate::autopilot::{self, Press};
use crate::panel::{self, Panel};
use crate::sun;

/// The left seat's design eye point in model metres (+X forward, +Y up, +Z right).
pub const EYE: DVec3 = DVec3::new(0.02, 0.56, -0.27);
pub const FOV_DEG: f32 = 50.0;
const LOOK_RADIANS_PER_PIXEL: f64 = 0.003;
/// Exterior parts hidden from inside: its own cabin, which the cockpit model replaces, and the
/// fuselage skin. The skin is double-sided with no openings at the side windows, so from inside it
/// would be a wall where the windows are.
const EXTERIOR_CABIN: [&str; 5] = ["cabin_", "seat_", "yoke", "fuselage_lining", "fuselage_skin"];

/// The cockpit model `assets-src` builds: `trainer180/trainer180_cockpit.glb` in the authored
/// assets (`crate::locations`).
pub fn path() -> Option<PathBuf> {
    let path = crate::locations::get().assets.as_ref()?.join("trainer180").join("trainer180_cockpit.glb");
    path.exists().then_some(path)
}

/// What of the exterior is drawn. From inside, its cabin parts would sit in the cockpit model;
/// its canopy glass stays on, as the cockpit model carries only instrument lenses and visors, not
/// the windshield or side windows.
pub fn exterior_visibility(from_cockpit: bool) -> Visibility {
    if from_cockpit {
        Visibility { hidden_prefixes: EXTERIOR_CABIN.map(str::to_owned).to_vec(), ..Visibility::default() }
    } else {
        Visibility::default()
    }
}

/// What of the cockpit is drawn: all of it, glass included, and only from inside. Glass is drawn
/// over the lit frame, so the windshield shows the world through it.
pub fn cockpit_visibility(from_cockpit: bool) -> Visibility {
    Visibility { drawn: from_cockpit, ..Visibility::default() }
}

/// Where the pilot looks, relative to the nose, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// Right of the nose.
    pub yaw: f64,
    /// Above the nose.
    pub pitch: f64,
    /// Where the head has moved from the design eye point, model metres ([`HeadMotion`]).
    pub head: DVec3,
}

/// The pilot's head moving with the aircraft's accelerations: a damped spring on the seat, so a
/// pull-up's g sinks the head HEAD_PER_G for each g past one, and a push to one side leaves it to
/// the other, settling in about a second, at most HEAD_TRAVEL_M from the design eye. Only the
/// vertical and side forces the sensors give (load factor and the slip ball); none fore and aft.
/// Estimates, for the feel of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeadMotion {
    offset: DVec3,
    rate: DVec3,
}

const HEAD_PER_G: f64 = 0.025;
const HEAD_TRAVEL_M: f64 = 0.05;
const HEAD_HZ: f64 = 1.6;
const HEAD_DAMPING: f64 = 0.6;

impl HeadMotion {
    /// Steps the head `dt` seconds (at most a quarter of a second) towards where `snapshot`'s
    /// accelerations hold it, and returns where it is from the design eye, model metres.
    pub fn step(&mut self, snapshot: &SimulationSnapshot, dt: f64) -> DVec3 {
        self.step_with(snapshot.sensors.load_factor, snapshot.sensors.slip, dt)
    }

    /// [`Self::step`] under `load_factor` (g along the aircraft's up) and `slip` (the side force's
    /// angle from the aircraft's up, radians, positive pushing the airframe to the right, as right
    /// rudder does). The head lags against it, as the slip ball does: to the left.
    ///
    /// The sensors give slip as `atan2(F_y, max(1 N, -F_z))`, so its tangent times the load factor
    /// is the side force in g while the load factor is positive. Pushed past zero g the divisor is
    /// held at a newton and that product means nothing (its sign turns over with the load factor),
    /// so the head then takes no sway from it.
    fn step_with(&mut self, load_factor: f64, slip: f64, dt: f64) -> DVec3 {
        let g = if load_factor.is_finite() { load_factor } else { 1.0 };
        let side = if slip.is_finite() { slip.tan() * g.max(0.0) } else { 0.0 };
        // Model axes are forward, up and right.
        let held = (DVec3::new(0.0, -(g - 1.0), -side) * HEAD_PER_G).clamp_length_max(HEAD_TRAVEL_M);
        let omega = std::f64::consts::TAU * HEAD_HZ;
        let mut left = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
        while left > 0.0 {
            let h = left.min(1.0 / 240.0);
            let pull = (held - self.offset) * omega * omega - self.rate * 2.0 * HEAD_DAMPING * omega;
            self.rate += pull * h;
            self.offset += self.rate * h;
            left -= h;
        }
        self.offset = self.offset.clamp_length_max(HEAD_TRAVEL_M);
        self.offset
    }
}

impl Look {
    /// Where the eye is, model metres.
    fn eye(self) -> DVec3 {
        EYE + self.head
    }

    /// The view's forward, right and up in body axes (forward, right, down).
    fn axes(self) -> (DVec3, DVec3, DVec3) {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let forward = DVec3::new(cos_pitch * cos_yaw, cos_pitch * sin_yaw, -sin_pitch);
        let right = DVec3::new(-sin_yaw, cos_yaw, 0.0);
        (forward, right, right.cross(forward))
    }

    /// Turns the view by a mouse movement of `dx`, `dy` pixels.
    pub fn turn(&mut self, dx: f64, dy: f64) {
        self.yaw = (self.yaw + dx * LOOK_RADIANS_PER_PIXEL).clamp(-2.6, 2.6);
        self.pitch = (self.pitch - dy * LOOK_RADIANS_PER_PIXEL).clamp(-1.2, 1.2);
    }

    /// The camera at the eye point, turned with the aircraft.
    pub fn inputs(self, snapshot: &SimulationSnapshot, dt: f32) -> FrameInputs {
        self.inputs_at(snapshot, snapshot.sensors.utc, dt)
    }

    /// The camera at the eye point using `utc_ms` for solar direction.
    pub fn inputs_at(self, snapshot: &SimulationSnapshot, utc_ms: f64, dt: f32) -> FrameInputs {
        let pose = BodyTransform::from_snapshot(snapshot);
        let (forward, _, up) = self.axes();
        FrameInputs {
            eye_ecef: pose.position_ecef + pose.body_to_ecef * (MODEL_TO_BODY_DMAT3 * self.eye()),
            forward: (pose.body_to_ecef * forward).as_vec3(),
            up: (pose.body_to_ecef * up).as_vec3(),
            fov_y: FOV_DEG.to_radians(),
            sun: DVec3::from(sun::direction_ecef(utc_ms)).as_vec3(),
            exposure: Exposure::Auto { compensation_ev: 0.0 },
            dt,
        }
    }

    /// The ray in model space from the eye through window point `(x, y)` of a `width` × `height`
    /// view.
    pub fn ray(self, (x, y): (f64, f64), (width, height): (f64, f64)) -> Ray {
        let (forward, right, up) = self.axes();
        let tan = f64::from(FOV_DEG.to_radians() / 2.0).tan();
        let across = (2.0 * x / width - 1.0) * tan * width / height;
        let along = (1.0 - 2.0 * y / height) * tan;
        let body = (forward + right * across + up * along).normalize();
        Ray { origin: self.eye().as_vec3(), direction: (BODY_TO_MODEL_DMAT3 * body).as_vec3() }
    }

    /// Where model-space `point` appears in a `width` × `height` view, or `None` behind the eye.
    pub fn pixel(self, point: DVec3, (width, height): (f64, f64)) -> Option<(f64, f64)> {
        let (forward, right, up) = self.axes();
        let body = MODEL_TO_BODY_DMAT3 * (point - self.eye());
        let depth = body.dot(forward);
        if depth <= 0.0 {
            return None;
        }
        let tan = f64::from(FOV_DEG.to_radians() / 2.0).tan();
        let across = body.dot(right) / depth / (tan * width / height);
        let along = body.dot(up) / depth / tan;
        Some(((across + 1.0) * width / 2.0, (1.0 - along) * height / 2.0))
    }
}

/// The throttle's knob pushed fully in, model metres.
pub const THROTTLE_KNOB: DVec3 = DVec3::new(0.9, 0.07, -0.03);

/// The share of the window's height a drag crosses to move a control through its whole range.
const FULL_DRAG: f64 = 0.45;
/// How much finer a drag or wheel notch is with Shift held.
const FINE: f64 = 0.2;
/// How far, in pixels, a rocker switch is pushed before it runs.
const ROCKER_DEADBAND: f64 = 6.0;

/// How a held control follows the mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Follow {
    /// Moving up pushes it forward, like the throttle.
    ForeAft,
    /// Moving down moves it down, like the flap lever and toe brakes, or rolls a wheel's top
    /// towards the pilot, like the trim wheel.
    Down,
    /// Moving right moves it right.
    Right,
    /// Right rolls, down pulls.
    Yoke,
    /// Pushed below or above where it was pressed, it runs the value up or down at `rate` per
    /// second.
    Rocker { rate: f64 },
    /// A knob turned through its named positions: moving right turns it clockwise, to the next.
    Knob,
    /// A switch or push-pull control that changes over when pressed.
    Toggle,
}

impl Follow {
    fn of(interaction: &Interaction) -> Option<Self> {
        Some(match interaction.gesture.as_str() {
            "drag_fore_aft" => Self::ForeAft,
            "wheel_or_drag" if !interaction.named_detents().is_empty() => Self::Knob,
            // A vernier slides in and out like the throttle.
            "wheel_or_drag" if interaction.motion == "translate" => Self::ForeAft,
            // A panel knob turned about the fore-aft axis, like a dimmer, turns clockwise to the
            // right; a wheel turned about the lateral axis, like the trim wheel, rolls with down.
            "wheel_or_drag" if interaction.motion == "rotate" && interaction.axis[0].abs() > 0.5 => {
                Self::Right
            }
            "drag_vertical" | "wheel_or_drag" => Self::Down,
            "drag_horizontal" => Self::Right,
            "yoke_2d" => Self::Yoke,
            "hold_rocker" => Self::Rocker { rate: interaction.rate_per_sec? },
            "click_toggle" => Self::Toggle,
            _ => return None,
        })
    }

    /// Which way a wheel notch up moves the value: the way moving the mouse up does.
    fn wheel_sign(self) -> Option<f64> {
        match self {
            Self::ForeAft | Self::Right | Self::Knob => Some(1.0),
            Self::Down => Some(-1.0),
            Self::Yoke | Self::Rocker { .. } | Self::Toggle => None,
        }
    }
}

/// What the cockpit needs of the aircraft to work its systems' controls: the systems definition,
/// which names the fuel selector's slots and the light, dimmer and breaker ids, and which breakers
/// have tripped.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wiring<'a> {
    pub systems: Option<&'a SystemsDefinition>,
    /// Tripped breakers by circuit slot. A tripped breaker sits popped out, whatever its command.
    pub tripped: u64,
}

impl<'a> Wiring<'a> {
    /// `aircraft`'s wiring, with the breakers `snapshot` reports tripped.
    pub fn of(aircraft: &'a AircraftDefinition, snapshot: Option<&SimulationSnapshot>) -> Self {
        let circuits = snapshot.and_then(|s| s.systems.as_ref()).and_then(|s| s.electrical.circuits.as_ref());
        Self { systems: aircraft.systems.as_ref(), tripped: circuits.map_or(0, |c| c.tripped) }
    }

    /// The channel `interaction` works on this aircraft.
    fn channel(self, interaction: &Interaction) -> Option<Channel> {
        Channel::resolve(&interaction.channel, self.systems)
    }

    /// Whether `channel` is a breaker that has tripped.
    fn tripped(self, channel: Channel) -> bool {
        matches!(channel, Channel::Breaker(slot) if self.tripped.checked_shr(u32::from(slot)).is_some_and(|m| m & 1 == 1))
    }
}

/// The channel values a knob's named positions stand for, in the interaction map's order: the
/// magneto switch's positions, or the slots `systems` gives the fuel selector's. `None` for a
/// control without named positions, or one the aircraft cannot set them all on.
fn positions(
    interaction: &Interaction,
    channel: Channel,
    systems: Option<&SystemsDefinition>,
) -> Option<Vec<f64>> {
    let names = interaction.named_detents();
    if names.is_empty() {
        return None;
    }
    names
        .into_iter()
        .map(|name| match channel {
            Channel::Magnetos => {
                let position = magneto_named(name)?;
                MAGNETOS.iter().position(|&m| m == position).map(|index| index as f64)
            }
            Channel::FuelSelector => {
                let selectors = &systems?.fuel.selectors;
                selectors.iter().find(|s| s.id == name).map(|s| f64::from(s.slot))
            }
            _ => None,
        })
        .collect()
}

/// Which of `positions` `value` is at.
fn position_of(positions: &[f64], value: f64) -> Option<usize> {
    positions.iter().position(|&p| p == value)
}

/// A cockpit control held with the left button.
#[derive(Clone, Debug)]
pub struct Grip {
    interaction: Interaction,
    channel: Channel,
    follow: Follow,
    /// The value the mouse has moved it to, before it settles into a detent. For a knob, how far
    /// through its positions it is turned.
    value: f64,
    /// A knob's positions, as channel values; empty for other controls.
    positions: Vec<f64>,
    /// The yoke's roll, worked alongside its pitch.
    roll: f64,
    detents: Vec<f64>,
    pressed_at: (f64, f64),
    cursor: (f64, f64),
    /// A tripped breaker being reset: held pulled while pressed, pushed in when let go.
    resetting: bool,
}

impl Grip {
    /// Takes hold of `interaction`'s control at window point `at`, if the simulation flies it on
    /// an aircraft wired as `wiring` says. A switch changes over as it is taken. A tripped breaker
    /// that is still pushed in is pulled while held and pushed in again when let go, the fresh
    /// close that resets it once it has cooled.
    pub fn take(
        interaction: &Interaction,
        input: &mut Input,
        at: (f64, f64),
        wiring: Wiring,
    ) -> Option<Self> {
        let follow = Follow::of(interaction)?;
        let channel = match follow {
            Follow::Yoke => Channel::Elevator,
            _ => wiring.channel(interaction)?,
        };
        let now = channel.of(&input.controls)?;
        let positions = if follow == Follow::Knob {
            positions(interaction, channel, wiring.systems)?
        } else {
            Vec::new()
        };
        let resetting = follow == Follow::Toggle && wiring.tripped(channel) && now >= 0.5;
        let value = match follow {
            Follow::Knob => position_of(&positions, now).unwrap_or(0) as f64,
            Follow::Toggle => {
                let next = if resetting { 0.0 } else { 1.0 - now };
                input.hold(channel, next);
                next
            }
            _ => input.held(channel),
        };
        Some(Self {
            interaction: interaction.clone(),
            channel,
            follow,
            value,
            positions,
            roll: input.held(Channel::Aileron),
            detents: interaction.numeric_detents(),
            pressed_at: at,
            cursor: at,
            resetting,
        })
    }

    /// The control held.
    pub fn interaction(&self) -> &Interaction {
        &self.interaction
    }

    /// Follows the pointer to `to` in a window `height` pixels tall, finer with `fine`.
    pub fn drag(&mut self, to: (f64, f64), height: f64, fine: bool, input: &mut Input) {
        let (dx, dy) = (to.0 - self.cursor.0, to.1 - self.cursor.1);
        self.cursor = to;
        let scale = 1.0 / (FULL_DRAG * height.max(1.0)) * if fine { FINE } else { 1.0 };
        if self.follow == Follow::Knob {
            let last = self.positions.len().saturating_sub(1) as f64;
            self.value = (self.value + dx * last * scale).clamp(0.0, last);
            input.hold(self.channel, self.positions[self.value.round() as usize]);
            return;
        }
        let (low, high) = self.channel.range();
        let per_pixel = (high - low) * scale;
        let moved = match self.follow {
            Follow::ForeAft => -dy,
            Follow::Down | Follow::Yoke => dy,
            Follow::Right => dx,
            Follow::Rocker { .. } | Follow::Knob | Follow::Toggle => return,
        };
        self.value = (self.value + moved * per_pixel).clamp(low, high);
        input.hold(self.channel, settle(self.value, &self.detents));
        if self.follow == Follow::Yoke {
            self.roll = (self.roll + dx * per_pixel).clamp(-1.0, 1.0);
            input.hold(Channel::Aileron, self.roll);
        }
    }

    /// Runs a held rocker switch for `dt` seconds.
    pub fn tick(&mut self, dt: f64, input: &mut Input) {
        let Follow::Rocker { rate } = self.follow else { return };
        let pushed = self.cursor.1 - self.pressed_at.1;
        if pushed.abs() > ROCKER_DEADBAND {
            let (low, high) = self.channel.range();
            self.value = (input.held(self.channel) + pushed.signum() * rate * dt).clamp(low, high);
            input.hold(self.channel, self.value);
        }
    }

    /// Lets go: the yoke, pedals, brakes and the key held at START spring back, the rest stay where
    /// they were left.
    pub fn release(self, input: &mut Input) {
        if self.resetting {
            input.hold(self.channel, 1.0);
        }
        input.let_go(self.channel);
        if self.follow == Follow::Yoke {
            input.let_go(Channel::Aileron);
        }
    }
}

/// The nearest of `detents` to `value`, or `value` when there are none.
fn settle(value: f64, detents: &[f64]) -> f64 {
    detents.iter().copied().min_by(|a, b| (a - value).abs().total_cmp(&(b - value).abs())).unwrap_or(value)
}

/// Turns `interaction`'s control by `notches` of the mouse wheel, positive up, finer with `fine`,
/// on an aircraft wired as `wiring` says. Only controls that stay where they are left turn; a lever
/// with detents or a knob moves to the next one, but never into a position it springs back from.
pub fn scroll(interaction: &Interaction, notches: f64, fine: bool, input: &mut Input, wiring: Wiring) {
    let (Some(follow), Some(channel)) = (Follow::of(interaction), wiring.channel(interaction)) else {
        return;
    };
    let Some(sign) = follow.wheel_sign() else { return };
    if !channel.persists() || notches == 0.0 || !notches.is_finite() {
        return;
    }
    let Some(now) = channel.of(&input.controls) else { return };
    if follow == Follow::Knob {
        let Some(positions) = positions(interaction, channel, wiring.systems) else { return };
        let springs = |index: usize| match &interaction.spring_from {
            Some(Detent::Named(name)) => interaction.named_detents().get(index) == Some(&name.as_str()),
            _ => false,
        };
        let Some(at) = position_of(&positions, now) else { return };
        let next = if notches > 0.0 { at.checked_add(1) } else { at.checked_sub(1) };
        if let Some(next) = next.filter(|&next| next < positions.len() && !springs(next)) {
            input.hold(channel, positions[next]);
        }
        return;
    }
    let up = notches * sign > 0.0;
    let detents = interaction.numeric_detents();
    let next = if detents.is_empty() {
        let step = if fine {
            interaction.fine_step.or(interaction.step.map(|s| s * FINE))
        } else {
            interaction.step
        };
        let (low, high) = channel.range();
        now + notches * sign * step.unwrap_or((high - low) / 50.0)
    } else if up {
        detents.iter().copied().find(|&d| d > now + 1e-9).unwrap_or(now)
    } else {
        detents.iter().copied().rev().find(|&d| d < now - 1e-9).unwrap_or(now)
    };
    input.hold(channel, next);
}

/// What the tooltip says about a control set to `controls` on an aircraft wired as `wiring` says:
/// its name and, for a lever, wheel, brake, knob or switch, where it is. Flaps read in degrees of
/// their `flaps_rad` full deflection.
pub fn describe(interaction: &Interaction, controls: &Controls, flaps_rad: f64, wiring: Wiring) -> String {
    let label = &interaction.label;
    let Some((channel, value)) =
        wiring.channel(interaction).and_then(|channel| Some((channel, channel.of(controls)?)))
    else {
        return label.clone();
    };
    let on = value >= 0.5;
    let named = || {
        let positions = positions(interaction, channel, wiring.systems)?;
        let name = interaction.named_detents()[position_of(&positions, value)?];
        let mut letters = name.chars();
        letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>())
    };
    match channel {
        Channel::Throttle | Channel::BrakeLeft | Channel::BrakeRight => {
            format!("{label}: {:.0}%", value * 100.0)
        }
        Channel::Trim => format!("{label}: {:+.0}%", value * 100.0),
        Channel::Flaps => format!("{label}: {:.0}°", (value * flaps_rad).to_degrees()),
        Channel::Elevator | Channel::Aileron | Channel::Rudder => label.clone(),
        Channel::Mixture if value <= 0.0 => format!("{label}: idle cut-off"),
        Channel::Mixture if value >= 1.0 => format!("{label}: full rich"),
        Channel::Mixture => format!("{label}: {:.0}%", value * 100.0),
        Channel::Magnetos | Channel::FuelSelector => {
            named().map_or(label.clone(), |name| format!("{label}: {name}"))
        }
        Channel::FuelValve => format!("{label}: {}", if on { "open" } else { "shut" }),
        Channel::FuelPump
        | Channel::MasterBattery
        | Channel::MasterAlternator
        | Channel::AvionicsMaster
        | Channel::PitotHeat
        | Channel::LightSwitch(_) => format!("{label}: {}", if on { "on" } else { "off" }),
        Channel::ParkingBrake => format!("{label}: {}", if on { "set" } else { "released" }),
        Channel::AlternateStatic => format!("{label}: {}", if on { "open" } else { "closed" }),
        Channel::Dimmer(_) if value <= 0.0 => format!("{label}: off"),
        Channel::Dimmer(_) => format!("{label}: {:.0}%", value * 100.0),
        Channel::Breaker(_) if wiring.tripped(channel) => format!("{label}: tripped"),
        Channel::Breaker(_) => format!("{label}: {}", if on { "in" } else { "pulled" }),
    }
}

/// The cockpit model, its live instrument atlas and the controls it can pick.
pub struct Cockpit {
    asset: Arc<GlbAsset>,
    pub controller: ModelController,
    pub(crate) atlas: CockpitAvionicsAtlas,
    pub(crate) panel: Panel,
    map: InteractionMap,
    /// The joints it was last drawn with, its levers and wheels moved to the flight controls.
    posed: JointValues,
}

impl Cockpit {
    /// The cockpit and its pass, hidden until shown, or `None` when the model is not built.
    pub fn new(gpu: &Gpu, layout: &wgpu::BindGroupLayout) -> Result<Option<(Self, AircraftModelPass)>> {
        let Some(path) = path() else {
            log::warn!("no cockpit view: build the cockpit with assets-src and set VFS_ASSETS_OUT");
            return Ok(None);
        };
        let asset =
            Arc::new(GlbAsset::load_from_path(&path).with_context(|| format!("loading {}", path.display()))?);
        let pass = AircraftModelPass::try_from_asset(gpu, layout, Arc::clone(&asset))?;
        let controller = pass.controller();
        let atlas = CockpitAvionicsAtlas::new(gpu)?;
        controller.set_panel(atlas.view().clone(), cockpit_panel_uv_rects());
        controller.set_visibility(cockpit_visibility(false));
        let map = InteractionMap::trainer180();
        Ok(Some((
            Self { asset, controller, atlas, panel: Panel::default(), map, posed: JointValues::default() },
            pass,
        )))
    }

    /// Poses the cockpit with the exterior and `aircraft`'s controls and, while it is shown, steps
    /// and redraws its instruments.
    pub fn update(
        &mut self,
        gpu: &Gpu,
        snapshot: &SimulationSnapshot,
        aircraft: &AircraftDefinition,
        joints: &JointValues,
        dt: f64,
        shown: bool,
    ) -> Vec<Press> {
        self.controller.set_pose(BodyTransform::from_snapshot(snapshot));
        let controls = crate::flight::canonical(snapshot.controls, aircraft);
        self.posed = posed(&self.map, joints, &controls, Wiring::of(aircraft, Some(snapshot)));
        let avionics = &self.atlas.avionics;
        self.map.pose(&mut self.posed, |channel| {
            autopilot::stands(channel, &snapshot.autopilot)
                .or_else(|| Knob::of(channel, None)?.stands(avionics))
        });
        let asked = self.watch_autopilot(snapshot, aircraft.systems.as_ref(), dt);
        self.controller.set_joints(self.posed.clone());
        self.controller.set_visibility(cockpit_visibility(shown));
        self.controller.set_emission(crate::lights::cockpit(snapshot));
        if shown {
            panel::listen(&mut self.panel, &mut self.atlas, snapshot);
        }
        if shown
            && let Err(error) =
                self.atlas.update_and_render(gpu, Some(snapshot), aircraft.systems.as_ref(), dt)
        {
            log::error!("cockpit instruments did not draw: {error:#}");
        }
        asked
    }

    /// The control under window point `cursor` of a `size` view looking along `look`, as last
    /// drawn.
    pub fn control_at(&self, look: Look, cursor: (f64, f64), size: (f64, f64)) -> Option<&Interaction> {
        self.map.pick(&self.asset, &self.posed, look.ray(cursor, size)).map(|(_, interaction)| interaction)
    }
}

impl Cockpit {
    /// Where the throttle's knob is with the throttle at `controls.throttle`, model metres.
    pub fn throttle_knob(&self, controls: &Controls) -> DVec3 {
        let slid =
            self.map.nodes.get("plunger_throttle").and_then(|throttle| throttle.pose(controls.throttle));
        THROTTLE_KNOB + slid.map_or(DVec3::ZERO, |pose| pose.axis.as_dvec3() * f64::from(pose.amount))
    }

    /// The centre of the glareshield's LED strip, Model space, where the model has one.
    pub fn glareshield_strip(&self) -> Option<vfs_render::glam::Vec3> {
        self.controller.centre_of(crate::lights::GLARESHIELD_STRIP)
    }
}

/// `joints` with every lever, wheel, pedal, knob and switch moved to where `controls` puts it on
/// an aircraft wired as `wiring` says. A knob is posed at the named position its value stands for,
/// and a tripped breaker popped out.
fn posed(map: &InteractionMap, joints: &JointValues, controls: &Controls, wiring: Wiring) -> JointValues {
    let knobs: Vec<(&str, Vec<f64>)> = map
        .nodes
        .values()
        .filter_map(|interaction| {
            let channel = wiring.channel(interaction)?;
            Some((interaction.channel.as_str(), positions(interaction, channel, wiring.systems)?))
        })
        .collect();
    let mut posed = joints.clone();
    map.pose(&mut posed, |name| {
        let channel = Channel::resolve(name, wiring.systems)?;
        let value = if wiring.tripped(channel) { 0.0 } else { channel.of(controls)? };
        match knobs.iter().find(|(knob, _)| *knob == name) {
            Some((_, positions)) => position_of(positions, value).map(|index| index as f64),
            None => Some(value),
        }
    });
    posed
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_core::systems::MagnetoPosition;

    #[test]
    fn the_view_and_its_rays_turn_with_the_look() {
        let close = |a: DVec3, b: DVec3| (a - b).length() < 1e-9;
        let ahead = Look::default().axes();
        assert!(close(ahead.0, DVec3::X) && close(ahead.1, DVec3::Y) && close(ahead.2, -DVec3::Z));
        let left_and_down =
            Look { yaw: -90_f64.to_radians(), pitch: -30_f64.to_radians(), ..Look::default() }.axes();
        assert!(close(left_and_down.0, DVec3::new(0.0, -0.75_f64.sqrt(), 0.5)), "{left_and_down:?}");
        assert!((left_and_down.2.dot(left_and_down.0)).abs() < 1e-12 && left_and_down.2.z < 0.0);

        // The centre of the window looks straight ahead: model +X. The top edge is half the field
        // of view above it.
        let size = (1600.0, 900.0);
        let centre = Look::default().ray((800.0, 450.0), size);
        assert_eq!(centre.origin, EYE.as_vec3());
        assert!((centre.direction - vfs_render::glam::Vec3::X).length() < 1e-6, "{centre:?}");
        let top = Look::default().ray((800.0, 0.0), size).direction;
        assert!((top.y.atan2(top.x) - FOV_DEG.to_radians() / 2.0).abs() < 1e-5, "{top:?}");
        let right = Look::default().ray((1600.0, 450.0), size).direction;
        assert!(right.z > 0.0, "the right edge looks to the right wing: {right:?}");

        let mut look = Look::default();
        look.turn(1e6, -1e6);
        assert_eq!(look, Look { yaw: 2.6, pitch: 1.2, ..Look::default() });

        // A point's pixel and the ray through that pixel agree.
        let look = Look { yaw: 0.3, pitch: -0.4, ..Look::default() };
        let point = DVec3::new(0.9, 0.2, 0.1);
        let pixel = look.pixel(point, size).unwrap();
        let ray = look.ray(pixel, size).direction.as_dvec3();
        assert!((ray - (point - EYE).normalize()).length() < 1e-6, "{pixel:?}");
        assert_eq!(look.pixel(EYE - DVec3::X, size), None);
    }

    #[test]
    fn the_throttle_is_named_where_it_is_drawn_and_follows_its_control() {
        let Some(path) = path() else {
            eprintln!("Skipping: the cockpit model is not built");
            return;
        };
        let asset = GlbAsset::load_from_path(&path).unwrap();
        let (map, size) = (InteractionMap::trainer180(), (1600.0, 900.0));
        let full = Controls { throttle: 1.0, ..Controls::default() };
        let joints = posed(&map, &JointValues::default(), &full, Wiring::default());
        let look = Look { yaw: 0.12, pitch: -0.4, ..Look::default() };
        let pixel = look.pixel(THROTTLE_KNOB, size).unwrap();
        let (_, control) =
            map.pick(&asset, &joints, look.ray(pixel, size)).expect("nothing under the throttle");
        assert_eq!(control.channel, "controls.throttle", "{pixel:?} is on {}", control.label);

        // Pulled to idle, the plunger slides 75 mm aft, and the knob is picked where it went.
        let idle = posed(&map, &JointValues::default(), &Controls::default(), Wiring::default());
        let node = asset.nodes.iter().position(|node| node.name == "plunger_throttle").unwrap();
        let at = |joints: &JointValues| asset.evaluate_node_matrices(joints)[node].w_axis.truncate();
        let moved = at(&joints) - at(&idle);
        assert!((moved - vfs_render::glam::Vec3::new(0.075, 0.0, 0.0)).length() < 1e-4, "{moved:?}");
        let pulled = look.pixel(THROTTLE_KNOB - DVec3::new(0.075, 0.0, 0.0), size).unwrap();
        let (_, control) = map.pick(&asset, &idle, look.ray(pulled, size)).expect("nothing under the knob");
        assert_eq!(control.channel, "controls.throttle", "{pulled:?} is on {}", control.label);
    }

    fn control(name: &str) -> Interaction {
        InteractionMap::trainer180().nodes[name].clone()
    }

    #[test]
    fn dragging_moves_levers_the_way_the_hand_would_and_detents_catch_the_flaps() {
        let height = 900.0;
        let full = FULL_DRAG * height;
        let mut input = Input::default();
        input.set_base(Controls { throttle: 0.5, ..Controls::default() });

        let mut throttle =
            Grip::take(&control("plunger_throttle"), &mut input, (800.0, 450.0), Wiring::default()).unwrap();
        throttle.drag((800.0, 450.0 - full * 0.25), height, false, &mut input);
        assert!((input.held(Channel::Throttle) - 0.75).abs() < 1e-9, "moving up pushes it in");
        throttle.drag((800.0, 450.0), height, true, &mut input);
        assert!((input.held(Channel::Throttle) - 0.7).abs() < 1e-9, "Shift moves it a fifth as far");
        throttle.release(&mut input);
        assert!((input.poll(0.0, None).throttle - 0.7).abs() < 1e-9, "and it stays");

        let mut flaps =
            Grip::take(&control("lever_flaps"), &mut input, (0.0, 0.0), Wiring::default()).unwrap();
        flaps.drag((0.0, full * 0.2), height, false, &mut input);
        assert_eq!(input.held(Channel::Flaps), 1.0 / 3.0, "a fifth of the way down catches the first gate");
        flaps.drag((0.0, full * 0.6), height, false, &mut input);
        assert_eq!(input.held(Channel::Flaps), 1.0 / 3.0, "three fifths is still nearer it than full");
        flaps.drag((0.0, full * 0.7), height, false, &mut input);
        assert_eq!(input.held(Channel::Flaps), 1.0);

        let mut brake =
            Grip::take(&control("pedal_brake_left"), &mut input, (0.0, 0.0), Wiring::default()).unwrap();
        brake.drag((0.0, 2.0 * full), height, false, &mut input);
        assert_eq!(input.poll(0.0, None).brake_left, 1.0);
        brake.release(&mut input);
        assert_eq!(input.poll(0.0, None).brake_left, 0.0, "toe brakes spring back");

        let mut yoke = Grip::take(&control("yoke"), &mut input, (0.0, 0.0), Wiring::default()).unwrap();
        yoke.drag((full * 0.25, full * 0.1), height, false, &mut input);
        let c = input.poll(0.0, None);
        assert!(
            (c.aileron - 0.5).abs() < 1e-9 && (c.elevator - 0.2).abs() < 1e-9,
            "right rolls, down pulls: {c:?}"
        );
        yoke.release(&mut input);
        let c = input.poll(0.0, None);
        assert_eq!((c.aileron, c.elevator), (0.0, 0.0), "the yoke recentres");

        let mut rocker =
            Grip::take(&control("sw_yoke_trim_left"), &mut input, (0.0, 100.0), Wiring::default()).unwrap();
        rocker.tick(1.0, &mut input);
        assert_eq!(input.held(Channel::Trim), 0.0, "pressed but not pushed");
        rocker.drag((0.0, 120.0), height, false, &mut input);
        rocker.tick(0.5, &mut input);
        assert!((input.held(Channel::Trim) - 0.09).abs() < 1e-9, "pushed down it runs nose up at 0.18/s");
        rocker.release(&mut input);
        assert!((input.held(Channel::Trim) - 0.09).abs() < 1e-9);

        let key = Grip::take(&control("switch_ignition_key"), &mut input, (0.0, 0.0), Wiring::default());
        assert!(key.is_none(), "an aircraft without systems has no key to turn");
        assert!(
            Grip::take(&control("pedal_copilot_left"), &mut input, (0.0, 0.0), Wiring::default()).is_none(),
            "a follower"
        );
    }

    #[test]
    fn the_wheel_steps_levers_through_their_detents_and_wheels_by_their_step() {
        let mut input = Input::default();
        let flaps = control("lever_flaps");
        scroll(&flaps, -1.0, false, &mut input, Wiring::default());
        assert_eq!(input.held(Channel::Flaps), 1.0 / 3.0, "a notch down lowers them a gate");
        scroll(&flaps, -1.0, false, &mut input, Wiring::default());
        scroll(&flaps, -1.0, false, &mut input, Wiring::default());
        assert_eq!(input.held(Channel::Flaps), 1.0);
        scroll(&flaps, 2.0, false, &mut input, Wiring::default());
        assert_eq!(input.held(Channel::Flaps), 1.0 / 3.0, "one gate per scroll event");

        let trim = control("wheel_elevator_trim");
        scroll(&trim, -3.0, false, &mut input, Wiring::default());
        assert!((input.held(Channel::Trim) - 0.06).abs() < 1e-9, "rolling the wheel back trims nose up");
        scroll(&trim, 1.0, true, &mut input, Wiring::default());
        assert!((input.held(Channel::Trim) - 0.055).abs() < 1e-9, "Shift uses the fine step");
        scroll(&control("plunger_throttle"), 5.0, false, &mut input, Wiring::default());
        assert!((input.held(Channel::Throttle) - 0.1).abs() < 1e-9);

        scroll(&control("pedal_brake_left"), -5.0, false, &mut input, Wiring::default());
        assert_eq!(input.poll(0.0, None).brake_left, 0.0, "springing controls do not scroll");
    }

    #[test]
    fn the_tooltip_says_where_levers_knobs_and_switches_are() {
        let mut aircraft = vfs_sim::aircraft::trainer_with_systems();
        aircraft.limits.flaps = 30_f64.to_radians();
        let mut controls = Controls { throttle: 0.64, trim: -0.12, flaps: 1.0 / 3.0, ..Controls::default() };
        let say = |name: &str, controls: &Controls| {
            describe(&control(name), controls, aircraft.limits.flaps, Wiring::of(&aircraft, None))
        };
        assert_eq!(say("plunger_throttle", &controls), "Throttle control: 64%");
        assert_eq!(say("wheel_elevator_trim", &controls), "Elevator trim wheel: -12%");
        assert_eq!(say("lever_flaps", &controls), "Wing flap selector lever: 10°");
        assert_eq!(say("yoke", &controls), control("yoke").label);
        let key = control("switch_ignition_key").label;
        assert_eq!(say("switch_ignition_key", &controls), key, "no systems, no position");

        let mut systems = aircraft.systems.as_ref().unwrap().running_controls;
        controls.systems = Some(systems);
        assert_eq!(say("switch_ignition_key", &controls), format!("{key}: Both"));
        assert_eq!(say("selector_fuel_tank", &controls), "Fuel tank selector valve: Both");
        assert_eq!(say("pull_fuel_shutoff", &controls), "Firewall fuel shutoff valve: open");
        assert_eq!(say("rocker_master_bat", &controls), "Master battery switch: on");
        assert_eq!(say("rocker_fuel_pump", &controls), "Auxiliary electric fuel pump: off");
        assert_eq!(say("plunger_mixture", &controls), "Mixture vernier control: full rich");
        systems.engine.mixture = 0.0;
        systems.fuel.shutoff = true;
        systems.fuel.selector = 3;
        controls.systems = Some(systems);
        assert_eq!(say("plunger_mixture", &controls), "Mixture vernier control: idle cut-off");
        assert_eq!(say("pull_fuel_shutoff", &controls), "Firewall fuel shutoff valve: shut");
        assert_eq!(
            say("selector_fuel_tank", &controls),
            control("selector_fuel_tank").label,
            "OFF is not a position on this selector"
        );
    }

    #[test]
    fn the_key_selector_and_switches_set_the_engine_s_controls_and_pose_its_parts() {
        let aircraft = vfs_sim::aircraft::trainer_with_systems();
        let wiring = Wiring::of(&aircraft, None);
        let (height, map) = (900.0, InteractionMap::trainer180());
        let step = FULL_DRAG * height / 4.0;
        let mut input = Input::default();
        input.set_base(Controls {
            systems: Some(wiring.systems.unwrap().running_controls),
            ..Controls::default()
        });
        let at = |input: &Input| input.controls.systems.unwrap();

        // Turned right from BOTH the key reaches START, cranks while held and springs back.
        let mut key = Grip::take(&control("switch_ignition_key"), &mut input, (0.0, 0.0), wiring).unwrap();
        key.drag((step * 0.6, 0.0), height, false, &mut input);
        assert_eq!(at(&input).engine.magnetos, MagnetoPosition::Start);
        key.release(&mut input);
        assert_eq!(at(&input).engine.magnetos, MagnetoPosition::Both);
        let mut key = Grip::take(&control("switch_ignition_key"), &mut input, (0.0, 0.0), wiring).unwrap();
        key.drag((-step * 3.0, 0.0), height, false, &mut input);
        key.release(&mut input);
        assert_eq!(at(&input).engine.magnetos, MagnetoPosition::Off);
        for _ in 0..6 {
            scroll(&control("switch_ignition_key"), 1.0, false, &mut input, wiring);
        }
        assert_eq!(at(&input).engine.magnetos, MagnetoPosition::Both, "the wheel never parks it at START");

        // The selector reads left, both, right; the aircraft says which slot each is.
        let selector = control("selector_fuel_tank");
        scroll(&selector, 1.0, false, &mut input, wiring);
        scroll(&selector, 1.0, false, &mut input, wiring);
        assert_eq!(at(&input).fuel.selector, 2, "right");
        let mut turned = Grip::take(&selector, &mut input, (0.0, 0.0), wiring).unwrap();
        turned.drag((-step * 4.0, 0.0), height, false, &mut input);
        turned.release(&mut input);
        assert_eq!(at(&input).fuel.selector, 1, "left");

        // Pressing a switch or the shutoff changes it over.
        Grip::take(&control("pull_fuel_shutoff"), &mut input, (0.0, 0.0), wiring)
            .unwrap()
            .release(&mut input);
        Grip::take(&control("rocker_master_bat"), &mut input, (0.0, 0.0), wiring)
            .unwrap()
            .release(&mut input);
        Grip::take(&control("rocker_fuel_pump"), &mut input, (0.0, 0.0), wiring).unwrap().release(&mut input);
        let s = at(&input);
        assert!(s.fuel.shutoff && !s.electrical.master_battery && s.fuel.auxiliary_pump, "{s:?}");
        Grip::take(&control("pull_alt_static"), &mut input, (0.0, 0.0), wiring).unwrap().release(&mut input);
        assert!(at(&input).alternate_static, "pulled open");
        let disconnect = Grip::take(&control("btn_yoke_ap_disc"), &mut input, (0.0, 0.0), wiring);
        assert!(disconnect.is_none(), "the autopilot's controls are the panel's, not a grip's");

        // The mixture slides like the throttle: up pushes it in, the wheel moves it by its step.
        let mut mixture = Grip::take(&control("plunger_mixture"), &mut input, (0.0, 0.0), wiring).unwrap();
        mixture.drag((0.0, FULL_DRAG * height / 2.0), height, false, &mut input);
        mixture.release(&mut input);
        assert!((at(&input).engine.mixture - 0.5).abs() < 1e-9, "pulled halfway out");
        scroll(&control("plunger_mixture"), 2.0, false, &mut input, wiring);
        assert!((at(&input).engine.mixture - 0.55).abs() < 1e-9);

        // Each part is drawn where its control is.
        let joints = posed(&map, &JointValues::default(), &input.poll(0.0, None), wiring);
        let amount = |name: &str| joints.part(name).unwrap().amount;
        assert!((amount("switch_ignition_key") - std::f32::consts::FRAC_PI_2).abs() < 1e-6, "BOTH");
        assert!((amount("selector_fuel_tank") + std::f32::consts::FRAC_PI_2).abs() < 1e-6, "LEFT");
        assert!((amount("pull_fuel_shutoff") - 0.04).abs() < 1e-6, "pulled out");
        assert!(amount("rocker_master_bat") < 0.0 && amount("rocker_fuel_pump") > 0.0);
        assert!((amount("plunger_mixture") + 0.075 * 0.45).abs() < 1e-6);
        let plain = posed(&map, &JointValues::default(), &Controls::default(), Wiring::default());
        assert_eq!(plain.part("switch_ignition_key"), None, "no systems, no pose");
    }

    #[test]
    fn lights_dimmers_breakers_heat_and_the_parking_brake_work_by_the_aircraft_s_ids() {
        let aircraft = vfs_sim::aircraft::trainer_with_systems();
        let wiring = Wiring::of(&aircraft, None);
        let definition = wiring.systems.unwrap();
        let slot = |id: &str| definition.electrical.circuits.iter().find(|c| c.id == id).unwrap().slot;
        let (height, map) = (900.0, InteractionMap::trainer180());
        let mut input = Input::default();
        input.set_base(Controls { systems: Some(definition.running_controls), ..Controls::default() });
        let at = |input: &Input| input.controls.systems.unwrap();
        let click = |name: &str, input: &mut Input, wiring: Wiring| {
            Grip::take(&control(name), input, (0.0, 0.0), wiring).expect(name).release(input);
        };

        // The map's ids resolve through the aircraft's own lighting and circuits.
        let resolved = |name: &str| wiring.channel(&control(name));
        assert_eq!(resolved("rocker_light_landing"), Some(Channel::LightSwitch(1)));
        assert_eq!(resolved("knob_dimmer_radios"), Some(Channel::Dimmer(2)));
        assert_eq!(resolved("cb_flaps"), Some(Channel::Breaker(slot("flaps"))));
        assert_eq!(Wiring::default().channel(&control("cb_flaps")), None, "no systems, no breakers");

        for name in [
            "rocker_light_beacon",
            "rocker_light_nav",
            "handle_parking_brake",
            "rocker_pitot_heat",
            "cb_flaps",
        ] {
            click(name, &mut input, wiring);
        }
        let s = at(&input);
        assert_eq!(s.lights.switches_on, 1 << 0 | 1 << 3, "beacon and nav");
        assert!(s.parking_brake && s.electrical.pitot_heat);
        assert_eq!(s.electrical.breakers_closed & 1 << slot("flaps"), 0, "the flap breaker pulled");

        // A dimmer turns clockwise to the right and brightens a step per wheel notch up.
        let mut panel = Grip::take(&control("knob_dimmer_panel"), &mut input, (0.0, 0.0), wiring).unwrap();
        panel.drag((FULL_DRAG * height * 0.4, 0.0), height, false, &mut input);
        panel.release(&mut input);
        assert!((at(&input).lights.dimmers[0] - 0.4).abs() < 1e-9);
        scroll(&control("knob_dimmer_radios"), 1.0, false, &mut input, wiring);
        assert!((at(&input).lights.dimmers[2] - 0.8).abs() < 1e-9, "0.75 and a 0.05 step");

        // A tripped breaker still pushed in is pulled while pressed and pushed back in on release:
        // the fresh close that resets it.
        let avionics = slot("avionics");
        let tripped = Wiring { tripped: 1 << avionics, ..wiring };
        let reset = Grip::take(&control("cb_avionics_bus"), &mut input, (0.0, 0.0), tripped).unwrap();
        assert_eq!(at(&input).electrical.breakers_closed & 1 << avionics, 0, "pulled while held");
        reset.release(&mut input);
        assert_ne!(at(&input).electrical.breakers_closed & 1 << avionics, 0, "pushed in on release");

        // Tooltips, and the parts drawn where their controls are: a tripped breaker pops out.
        let controls = input.poll(0.0, None);
        let say = |name: &str, wiring: Wiring| describe(&control(name), &controls, 0.5, wiring);
        assert_eq!(say("cb_avionics_bus", tripped), format!("{}: tripped", control("cb_avionics_bus").label));
        assert_eq!(say("cb_avionics_bus", wiring), format!("{}: in", control("cb_avionics_bus").label));
        assert_eq!(say("cb_flaps", wiring), format!("{}: pulled", control("cb_flaps").label));
        assert_eq!(say("handle_parking_brake", wiring), "Parking brake handle: set");
        assert_eq!(say("knob_dimmer_panel", wiring), format!("{}: 40%", control("knob_dimmer_panel").label));
        assert_eq!(
            say("knob_dimmer_glareshield", wiring),
            format!("{}: off", control("knob_dimmer_glareshield").label)
        );
        assert_eq!(
            say("rocker_light_beacon", wiring),
            format!("{}: on", control("rocker_light_beacon").label)
        );
        let joints = posed(&map, &JointValues::default(), &controls, tripped);
        let amount = |name: &str| joints.part(name).unwrap().amount;
        assert!((amount("cb_avionics_bus") - 0.007).abs() < 1e-6, "popped out");
        assert!(
            (amount("cb_flaps") - 0.007).abs() < 1e-6 && amount("cb_xpdr").abs() < 1e-6,
            "pulled, and in"
        );
        assert!((amount("handle_parking_brake") - 0.045).abs() < 1e-6, "pulled out to set");
        assert!(amount("rocker_light_beacon") > 0.0 && amount("rocker_light_landing") < 0.0);
        assert!((amount("knob_dimmer_panel") - 0.4 * 4.712_389).abs() < 1e-5);
    }

    #[test]
    fn from_inside_the_exterior_hides_its_cabin_and_keeps_its_glass_and_the_cockpit_shows() {
        assert_eq!(exterior_visibility(false), Visibility::default());
        let inside = exterior_visibility(true);
        assert!(inside.drawn && inside.glass);
        assert!(inside.hidden_prefixes.iter().any(|p| "seat_front_left_back".starts_with(p.as_str())));
        assert!(!cockpit_visibility(false).drawn);
        assert!(cockpit_visibility(true).drawn && cockpit_visibility(true).glass);
    }
}

#[cfg(test)]
mod head_tests {
    use super::*;

    /// Level flight leaves the head at the design eye; a 2 g pull sinks it 2.5 cm within about a
    /// second, without overshooting far; a push to the right leaves it to the left, and under
    /// negative g, where slip no longer measures the side force, not at all; and nothing it reads
    /// moves it past 5 cm.
    #[test]
    fn the_head_sinks_under_g_sways_from_side_forces_and_settles() {
        let mut head = HeadMotion::default();
        for _ in 0..60 {
            assert_eq!(head.step_with(1.0, 0.0, 1.0 / 60.0), DVec3::ZERO);
        }
        let (mut lowest, mut at_a_second) = (0.0_f64, DVec3::ZERO);
        for frame in 0..180 {
            let at = head.step_with(2.0, 0.0, 1.0 / 60.0);
            lowest = lowest.min(at.y);
            if frame == 59 {
                at_a_second = at;
            }
        }
        assert!((at_a_second.y + 0.025).abs() < 0.004, "a second into 2 g: {at_a_second}");
        assert!(lowest > -0.025 * 1.2, "it overshoots to {lowest}");
        assert!(at_a_second.x == 0.0 && at_a_second.z.abs() < 1e-12);
        let mut side = HeadMotion::default();
        let at = (0..120).map(|_| side.step_with(1.0, 0.2, 1.0 / 60.0)).last().unwrap();
        assert!(at.z < -0.004 && at.y.abs() < 1e-9, "pushed right, it stays left: {at}");
        let mut over = HeadMotion::default();
        let at = (0..120).map(|_| over.step_with(-1.0, 0.2, 1.0 / 60.0)).last().unwrap();
        assert!(at.z == 0.0 && at.y > 0.04, "at -1 g it rises, with no sway from the slip: {at}");
        let mut wild = HeadMotion::default();
        for _ in 0..600 {
            let at = wild.step_with(9.0, 1.4, 0.25);
            assert!(at.length() <= HEAD_TRAVEL_M + 1e-12, "{at}");
        }
        assert!(wild.step_with(f64::NAN, f64::NAN, f64::NAN).is_finite());
    }

    /// The view, the pick ray and the pixel of a point all move with the head together.
    #[test]
    fn the_head_moves_the_eye_the_ray_and_the_pixels_alike() {
        let still = Look::default();
        let moved = Look { head: DVec3::new(0.0, -0.03, 0.01), ..still };
        assert_eq!(moved.ray((800.0, 450.0), (1600.0, 900.0)).origin, (EYE + moved.head).as_vec3());
        let ahead = EYE + DVec3::new(1.0, 0.0, 0.0);
        let (x, y) = moved.pixel(ahead + moved.head, (1600.0, 900.0)).unwrap();
        let (sx, sy) = still.pixel(ahead, (1600.0, 900.0)).unwrap();
        assert!((x - sx).abs() < 1e-9 && (y - sy).abs() < 1e-9);
    }
}
