//! The pilot's view from the left seat: the cockpit model with live instruments, and the flight
//! controls worked with the mouse.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use vfs_avionics::{CockpitAvionicsAtlas, cockpit_panel_uv_rects};
use vfs_core::types::{Controls, SimulationSnapshot};
use vfs_input::{Channel, Input};
use vfs_model::{
    AircraftModelPass, BODY_TO_MODEL_DMAT3, BodyTransform, GlbAsset, Interaction, InteractionMap,
    JointValues, MODEL_TO_BODY_DMAT3, ModelController, Ray, Visibility,
};
use vfs_render::glam::DVec3;
use vfs_render::{Exposure, FrameInputs, Gpu};

use crate::sun;

/// The left seat's design eye point in model metres (+X forward, +Y up, +Z right).
pub const EYE: DVec3 = DVec3::new(0.02, 0.56, -0.27);
pub const FOV_DEG: f32 = 50.0;
const LOOK_RADIANS_PER_PIXEL: f64 = 0.003;
/// Exterior parts hidden from inside: its own cabin, which the cockpit model replaces, and the
/// fuselage skin. The skin is double-sided with no openings at the side windows, so from inside it
/// would be a wall where the windows are.
const EXTERIOR_CABIN: [&str; 5] = ["cabin_", "seat_", "yoke", "fuselage_lining", "fuselage_skin"];

/// The cockpit model `assets-src` builds: `VFS_ASSETS_OUT/trainer180/trainer180_cockpit.glb`.
pub fn path() -> Option<PathBuf> {
    let path =
        PathBuf::from(std::env::var_os("VFS_ASSETS_OUT")?).join("trainer180").join("trainer180_cockpit.glb");
    path.exists().then_some(path)
}

/// What of the exterior is drawn. From inside, its cabin parts would sit in the cockpit model, and
/// its glass, which the G-buffer can only draw opaque, would hide the outside.
pub fn exterior_visibility(from_cockpit: bool) -> Visibility {
    if from_cockpit {
        Visibility {
            glass: false,
            hidden_prefixes: EXTERIOR_CABIN.map(str::to_owned).to_vec(),
            ..Visibility::default()
        }
    } else {
        Visibility::default()
    }
}

/// What of the cockpit is drawn: all of it but its glass, and only from inside.
pub fn cockpit_visibility(from_cockpit: bool) -> Visibility {
    Visibility { drawn: from_cockpit, glass: false, ..Visibility::default() }
}

/// Where the pilot looks, relative to the nose, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// Right of the nose.
    pub yaw: f64,
    /// Above the nose.
    pub pitch: f64,
}

impl Look {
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
        let pose = BodyTransform::from_snapshot(snapshot);
        let (forward, _, up) = self.axes();
        FrameInputs {
            eye_ecef: pose.position_ecef + pose.body_to_ecef * (MODEL_TO_BODY_DMAT3 * EYE),
            forward: (pose.body_to_ecef * forward).as_vec3(),
            up: (pose.body_to_ecef * up).as_vec3(),
            fov_y: FOV_DEG.to_radians(),
            sun: DVec3::from(sun::direction_ecef(snapshot.sensors.utc)).as_vec3(),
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
        Ray { origin: EYE.as_vec3(), direction: (BODY_TO_MODEL_DMAT3 * body).as_vec3() }
    }

    /// Where model-space `point` appears in a `width` × `height` view, or `None` behind the eye.
    pub fn pixel(self, point: DVec3, (width, height): (f64, f64)) -> Option<(f64, f64)> {
        let (forward, right, up) = self.axes();
        let body = MODEL_TO_BODY_DMAT3 * (point - EYE);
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
}

impl Follow {
    fn of(interaction: &Interaction) -> Option<Self> {
        Some(match interaction.gesture.as_str() {
            "drag_fore_aft" => Self::ForeAft,
            "drag_vertical" | "wheel_or_drag" => Self::Down,
            "drag_horizontal" => Self::Right,
            "yoke_2d" => Self::Yoke,
            "hold_rocker" => Self::Rocker { rate: interaction.rate_per_sec? },
            _ => return None,
        })
    }

    /// Which way a wheel notch up moves the value: the way moving the mouse up does.
    fn wheel_sign(self) -> Option<f64> {
        match self {
            Self::ForeAft | Self::Right => Some(1.0),
            Self::Down => Some(-1.0),
            Self::Yoke | Self::Rocker { .. } => None,
        }
    }
}

/// A flight control held with the left button.
#[derive(Clone, Debug)]
pub struct Grip {
    interaction: Interaction,
    channel: Channel,
    follow: Follow,
    /// The value the mouse has moved it to, before it settles into a detent.
    value: f64,
    /// The yoke's roll, worked alongside its pitch.
    roll: f64,
    detents: Vec<f64>,
    pressed_at: (f64, f64),
    cursor: (f64, f64),
}

impl Grip {
    /// Takes hold of `interaction`'s control at window point `at`, if it is a flight control the
    /// simulation flies.
    pub fn take(interaction: &Interaction, input: &Input, at: (f64, f64)) -> Option<Self> {
        let follow = Follow::of(interaction)?;
        let channel = match follow {
            Follow::Yoke => Channel::Elevator,
            _ => Channel::named(&interaction.channel)?,
        };
        Some(Self {
            interaction: interaction.clone(),
            channel,
            follow,
            value: input.held(channel),
            roll: input.held(Channel::Aileron),
            detents: interaction.numeric_detents(),
            pressed_at: at,
            cursor: at,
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
        let (low, high) = self.channel.range();
        let per_pixel = (high - low) / (FULL_DRAG * height.max(1.0)) * if fine { FINE } else { 1.0 };
        let moved = match self.follow {
            Follow::ForeAft => -dy,
            Follow::Down | Follow::Yoke => dy,
            Follow::Right => dx,
            Follow::Rocker { .. } => return,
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

    /// Lets go: the yoke, pedals and brakes spring back, the rest stay where they were left.
    pub fn release(self, input: &mut Input) {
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

/// Turns `interaction`'s control by `notches` of the mouse wheel, positive up, finer with `fine`.
/// Only controls that stay where they are left turn; a lever with detents moves to the next one.
pub fn scroll(interaction: &Interaction, notches: f64, fine: bool, input: &mut Input) {
    let (Some(sign), Some(channel)) =
        (Follow::of(interaction).and_then(Follow::wheel_sign), Channel::named(&interaction.channel))
    else {
        return;
    };
    if !channel.persists() || notches == 0.0 || !notches.is_finite() {
        return;
    }
    let now = input.held(channel);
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

/// What the tooltip says about a control set to `controls`: its name and, for a lever, wheel or
/// brake, where it is. Flaps read in degrees of `flap_limit_rad` deflection.
pub fn describe(interaction: &Interaction, controls: &Controls, flap_limit_rad: f64) -> String {
    let Some(channel) = Channel::named(&interaction.channel) else { return interaction.label.clone() };
    let value = channel.of(controls);
    match channel {
        Channel::Throttle | Channel::BrakeLeft | Channel::BrakeRight => {
            format!("{}: {:.0}%", interaction.label, value * 100.0)
        }
        Channel::Trim => format!("{}: {:+.0}%", interaction.label, value * 100.0),
        Channel::Flaps => format!("{}: {:.0}°", interaction.label, (value * flap_limit_rad).to_degrees()),
        Channel::Elevator | Channel::Aileron | Channel::Rudder => interaction.label.clone(),
    }
}

/// The cockpit model, its live instrument atlas and the controls it can pick.
pub struct Cockpit {
    asset: Arc<GlbAsset>,
    pub controller: ModelController,
    atlas: CockpitAvionicsAtlas,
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
        Ok(Some((Self { asset, controller, atlas, map, posed: JointValues::default() }, pass)))
    }

    /// Poses the cockpit with the exterior and, while it is shown, steps and redraws its
    /// instruments.
    pub fn update(
        &mut self,
        gpu: &Gpu,
        snapshot: &SimulationSnapshot,
        joints: &JointValues,
        dt: f64,
        shown: bool,
    ) {
        self.controller.set_pose(BodyTransform::from_snapshot(snapshot));
        self.posed = posed(&self.map, joints, &snapshot.controls);
        self.controller.set_joints(self.posed.clone());
        self.controller.set_visibility(cockpit_visibility(shown));
        if shown && let Err(error) = self.atlas.update_and_render(gpu, Some(snapshot), dt) {
            log::error!("cockpit instruments did not draw: {error:#}");
        }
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
}

/// `joints` with every lever, wheel and pedal moved to where `controls` puts it.
fn posed(map: &InteractionMap, joints: &JointValues, controls: &Controls) -> JointValues {
    let mut posed = joints.clone();
    map.pose(&mut posed, |channel| Channel::named(channel).map(|channel| channel.of(controls)));
    posed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_and_its_rays_turn_with_the_look() {
        let close = |a: DVec3, b: DVec3| (a - b).length() < 1e-9;
        let ahead = Look::default().axes();
        assert!(close(ahead.0, DVec3::X) && close(ahead.1, DVec3::Y) && close(ahead.2, -DVec3::Z));
        let left_and_down = Look { yaw: -90_f64.to_radians(), pitch: -30_f64.to_radians() }.axes();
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
        assert_eq!(look, Look { yaw: 2.6, pitch: 1.2 });

        // A point's pixel and the ray through that pixel agree.
        let look = Look { yaw: 0.3, pitch: -0.4 };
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
        let joints = posed(&map, &JointValues::default(), &full);
        let look = Look { yaw: 0.12, pitch: -0.4 };
        let pixel = look.pixel(THROTTLE_KNOB, size).unwrap();
        let (_, control) =
            map.pick(&asset, &joints, look.ray(pixel, size)).expect("nothing under the throttle");
        assert_eq!(control.channel, "controls.throttle", "{pixel:?} is on {}", control.label);

        // Pulled to idle, the plunger slides 75 mm aft, and the knob is picked where it went.
        let idle = posed(&map, &JointValues::default(), &Controls::default());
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

        let mut throttle = Grip::take(&control("plunger_throttle"), &input, (800.0, 450.0)).unwrap();
        throttle.drag((800.0, 450.0 - full * 0.25), height, false, &mut input);
        assert!((input.held(Channel::Throttle) - 0.75).abs() < 1e-9, "moving up pushes it in");
        throttle.drag((800.0, 450.0), height, true, &mut input);
        assert!((input.held(Channel::Throttle) - 0.7).abs() < 1e-9, "Shift moves it a fifth as far");
        throttle.release(&mut input);
        assert!((input.poll(0.0, None).throttle - 0.7).abs() < 1e-9, "and it stays");

        let mut flaps = Grip::take(&control("lever_flaps"), &input, (0.0, 0.0)).unwrap();
        flaps.drag((0.0, full * 0.2), height, false, &mut input);
        assert_eq!(input.held(Channel::Flaps), 1.0 / 3.0, "a fifth of the way down catches the first gate");
        flaps.drag((0.0, full * 0.6), height, false, &mut input);
        assert_eq!(input.held(Channel::Flaps), 1.0 / 3.0, "three fifths is still nearer it than full");
        flaps.drag((0.0, full * 0.7), height, false, &mut input);
        assert_eq!(input.held(Channel::Flaps), 1.0);

        let mut brake = Grip::take(&control("pedal_brake_left"), &input, (0.0, 0.0)).unwrap();
        brake.drag((0.0, 2.0 * full), height, false, &mut input);
        assert_eq!(input.poll(0.0, None).brake_left, 1.0);
        brake.release(&mut input);
        assert_eq!(input.poll(0.0, None).brake_left, 0.0, "toe brakes spring back");

        let mut yoke = Grip::take(&control("yoke"), &input, (0.0, 0.0)).unwrap();
        yoke.drag((full * 0.25, full * 0.1), height, false, &mut input);
        let c = input.poll(0.0, None);
        assert!(
            (c.aileron - 0.5).abs() < 1e-9 && (c.elevator - 0.2).abs() < 1e-9,
            "right rolls, down pulls: {c:?}"
        );
        yoke.release(&mut input);
        let c = input.poll(0.0, None);
        assert_eq!((c.aileron, c.elevator), (0.0, 0.0), "the yoke recentres");

        let mut rocker = Grip::take(&control("sw_yoke_trim_left"), &input, (0.0, 100.0)).unwrap();
        rocker.tick(1.0, &mut input);
        assert_eq!(input.held(Channel::Trim), 0.0, "pressed but not pushed");
        rocker.drag((0.0, 120.0), height, false, &mut input);
        rocker.tick(0.5, &mut input);
        assert!((input.held(Channel::Trim) - 0.09).abs() < 1e-9, "pushed down it runs nose up at 0.18/s");
        rocker.release(&mut input);
        assert!((input.held(Channel::Trim) - 0.09).abs() < 1e-9);

        assert!(Grip::take(&control("switch_ignition_key"), &input, (0.0, 0.0)).is_none(), "not flown yet");
        assert!(Grip::take(&control("pedal_copilot_left"), &input, (0.0, 0.0)).is_none(), "a follower");
    }

    #[test]
    fn the_wheel_steps_levers_through_their_detents_and_wheels_by_their_step() {
        let mut input = Input::default();
        let flaps = control("lever_flaps");
        scroll(&flaps, -1.0, false, &mut input);
        assert_eq!(input.held(Channel::Flaps), 1.0 / 3.0, "a notch down lowers them a gate");
        scroll(&flaps, -1.0, false, &mut input);
        scroll(&flaps, -1.0, false, &mut input);
        assert_eq!(input.held(Channel::Flaps), 1.0);
        scroll(&flaps, 2.0, false, &mut input);
        assert_eq!(input.held(Channel::Flaps), 1.0 / 3.0, "one gate per scroll event");

        let trim = control("wheel_elevator_trim");
        scroll(&trim, -3.0, false, &mut input);
        assert!((input.held(Channel::Trim) - 0.06).abs() < 1e-9, "rolling the wheel back trims nose up");
        scroll(&trim, 1.0, true, &mut input);
        assert!((input.held(Channel::Trim) - 0.055).abs() < 1e-9, "Shift uses the fine step");
        scroll(&control("plunger_throttle"), 5.0, false, &mut input);
        assert!((input.held(Channel::Throttle) - 0.1).abs() < 1e-9);

        scroll(&control("pedal_brake_left"), -5.0, false, &mut input);
        assert_eq!(input.poll(0.0, None).brake_left, 0.0, "springing controls do not scroll");
    }

    #[test]
    fn the_tooltip_says_where_levers_are() {
        let controls = Controls { throttle: 0.64, trim: -0.12, flaps: 1.0 / 3.0, ..Controls::default() };
        let limit = 30_f64.to_radians();
        assert_eq!(describe(&control("plunger_throttle"), &controls, limit), "Throttle control: 64%");
        assert_eq!(describe(&control("wheel_elevator_trim"), &controls, limit), "Elevator trim wheel: -12%");
        assert_eq!(describe(&control("lever_flaps"), &controls, limit), "Wing flap selector lever: 10°");
        assert_eq!(describe(&control("yoke"), &controls, limit), control("yoke").label);
        assert_eq!(
            describe(&control("switch_ignition_key"), &controls, limit),
            control("switch_ignition_key").label
        );
    }

    #[test]
    fn from_inside_the_exterior_hides_its_cabin_and_glass_and_the_cockpit_shows() {
        assert_eq!(exterior_visibility(false), Visibility::default());
        let inside = exterior_visibility(true);
        assert!(inside.drawn && !inside.glass);
        assert!(inside.hidden_prefixes.iter().any(|p| "seat_front_left_back".starts_with(p.as_str())));
        assert!(!cockpit_visibility(false).drawn);
        assert!(cockpit_visibility(true).drawn && !cockpit_visibility(true).glass);
    }
}
