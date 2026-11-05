//! Aircraft articulation joints (`JointName`), joint value maps, and camera-relative
//! body-to-ECEF / model-to-ECEF coordinate transforms.
//!
//! Coordinate frames:
//! - **Model space** (`trainer180_exterior.glb`): `+X` forward, `+Y` up, `+Z` right.
//! - **Physics Body space** (FRD): `+X` forward, `+Y` right, `+Z` down.
//! - **World space** (`vfs-render`): ECEF axes translated so the camera eye is at the origin, in metres.

use std::collections::BTreeMap;

use glam::{DMat3, DQuat, DVec3, Mat3, Mat4, Vec3};
use serde::{Deserialize, Serialize};
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::{DEG, q_euler, qmul};
use vfs_core::types::{AircraftDefinition, GearDefinition, SimulationSnapshot};

/// Pure rotation matrix (`det = +1`) mapping VectorFS Model space (`+X` forward, `+Y` up, `+Z` right)
/// into Physics Body FRD space (`+X` forward, `+Y` right, `+Z` down):
/// `(bx, by, bz) = (mx, mz, -my)`.
pub const MODEL_TO_BODY_DMAT3: DMat3 =
    DMat3::from_cols(DVec3::new(1.0, 0.0, 0.0), DVec3::new(0.0, 0.0, -1.0), DVec3::new(0.0, 1.0, 0.0));

/// Pure rotation matrix (`det = +1`) mapping Physics Body FRD (`+X` forward, `+Y` right, `+Z` down)
/// into VectorFS Model space (`+X` forward, `+Y` up, `+Z` right):
/// `(mx, my, mz) = (bx, -bz, by)`.
pub const BODY_TO_MODEL_DMAT3: DMat3 =
    DMat3::from_cols(DVec3::new(1.0, 0.0, 0.0), DVec3::new(0.0, 0.0, 1.0), DVec3::new(0.0, -1.0, 0.0));

/// The 16 articulated node names required on any Trainer 180 exterior glTF asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum JointName {
    AileronLeft,
    AileronRight,
    FlapLeft,
    FlapRight,
    Elevator,
    TrimTab,
    Rudder,
    Propeller,
    WheelNose,
    WheelLeft,
    WheelRight,
    NoseSteer,
    GearLeft,
    GearRight,
    NoseOleo,
    Yoke,
}

impl JointName {
    /// All 16 canonical aircraft joint names in deterministic order.
    pub const ALL: [Self; 16] = [
        Self::AileronLeft,
        Self::AileronRight,
        Self::FlapLeft,
        Self::FlapRight,
        Self::Elevator,
        Self::TrimTab,
        Self::Rudder,
        Self::Propeller,
        Self::WheelNose,
        Self::WheelLeft,
        Self::WheelRight,
        Self::NoseSteer,
        Self::GearLeft,
        Self::GearRight,
        Self::NoseOleo,
        Self::Yoke,
    ];

    /// Exact glTF node name string corresponding to this joint.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AileronLeft => "aileronLeft",
            Self::AileronRight => "aileronRight",
            Self::FlapLeft => "flapLeft",
            Self::FlapRight => "flapRight",
            Self::Elevator => "elevator",
            Self::TrimTab => "trimTab",
            Self::Rudder => "rudder",
            Self::Propeller => "propeller",
            Self::WheelNose => "wheelNose",
            Self::WheelLeft => "wheelLeft",
            Self::WheelRight => "wheelRight",
            Self::NoseSteer => "noseSteer",
            Self::GearLeft => "gearLeft",
            Self::GearRight => "gearRight",
            Self::NoseOleo => "noseOleo",
            Self::Yoke => "yoke",
        }
    }

    /// Resolves a glTF node name to a [`JointName`], if it is one of the 16 articulated pivots.
    pub fn from_node_name(name: &str) -> Option<Self> {
        match name {
            "aileronLeft" => Some(Self::AileronLeft),
            "aileronRight" => Some(Self::AileronRight),
            "flapLeft" => Some(Self::FlapLeft),
            "flapRight" => Some(Self::FlapRight),
            "elevator" => Some(Self::Elevator),
            "trimTab" => Some(Self::TrimTab),
            "rudder" => Some(Self::Rudder),
            "propeller" => Some(Self::Propeller),
            "wheelNose" => Some(Self::WheelNose),
            "wheelLeft" => Some(Self::WheelLeft),
            "wheelRight" => Some(Self::WheelRight),
            "noseSteer" => Some(Self::NoseSteer),
            "gearLeft" => Some(Self::GearLeft),
            "gearRight" => Some(Self::GearRight),
            "noseOleo" => Some(Self::NoseOleo),
            "yoke" => Some(Self::Yoke),
            _ => None,
        }
    }

    /// Fallback Model-space unit axis (`+X` forward, `+Y` up, `+Z` right) used when a glTF node
    /// does not embed `extras.vfs_axis`.
    pub fn default_axis(self) -> Vec3 {
        match self {
            Self::AileronLeft => Vec3::new(-0.086_948_63, -0.026_077_81, 0.995_871_4),
            Self::AileronRight => Vec3::new(0.086_948_63, 0.026_077_81, 0.995_871_4),
            Self::FlapLeft => Vec3::new(0.0, -0.026_176_95, 0.999_657_3),
            Self::FlapRight => Vec3::new(0.0, 0.026_176_95, 0.999_657_3),
            Self::Elevator | Self::TrimTab | Self::WheelNose | Self::WheelLeft | Self::WheelRight => Vec3::Z,
            Self::Rudder => Vec3::new(-0.302_558, 0.953_131, 0.0),
            Self::Propeller | Self::GearLeft | Self::GearRight | Self::Yoke => Vec3::X,
            Self::NoseSteer | Self::NoseOleo => Vec3::Y,
        }
    }

    /// Fallback [`JointKind`] used when a glTF node does not embed `extras.vfs_joint_kind`.
    pub const fn default_kind(self) -> JointKind {
        match self {
            Self::NoseOleo => JointKind::Prismatic { max_travel_m: 0.22 },
            Self::Yoke => JointKind::Compound,
            _ => JointKind::Revolute,
        }
    }
}

/// How a joint value drives its node's local transform in Model space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JointKind {
    /// Rotates around the joint's local unit axis by `value` radians.
    Revolute,
    /// Translates along the joint's local unit axis by `value.clamp(0.0, max_travel_m)` metres.
    Prismatic { max_travel_m: f32 },
    /// Rotates around the joint's local unit axis by `value` radians and translates along `+X` by
    /// `yoke_pitch_offset` metres.
    Compound,
}

/// A part moved by its cockpit control: turned `amount` radians about `axis`, or slid `amount`
/// metres along it when `slide`, in its parent's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartPose {
    pub slide: bool,
    pub axis: Vec3,
    pub amount: f32,
}

/// Articulation state for the 16 [`JointName`] nodes, and for cockpit parts by node name.
///
/// Angles are in radians for revolute/compound joints, and travel is in metres for `NoseOleo`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JointValues {
    values: BTreeMap<JointName, f32>,
    yoke_pitch_offset_m: f32,
    parts: BTreeMap<String, PartPose>,
}

impl JointValues {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_map(values: BTreeMap<JointName, f32>) -> Self {
        Self { values, ..Self::default() }
    }

    /// Poses the part named `node`. A node with a [`JointName`] joint follows the joint instead.
    pub fn set_part(&mut self, node: &str, pose: PartPose) {
        match self.parts.get_mut(node) {
            Some(existing) => *existing = pose,
            None => {
                self.parts.insert(node.to_owned(), pose);
            }
        }
    }

    pub fn part(&self, node: &str) -> Option<PartPose> {
        self.parts.get(node).copied()
    }

    pub fn set(&mut self, joint: JointName, value: f32) {
        self.values.insert(joint, value);
    }

    pub fn get(&self, joint: JointName) -> f32 {
        self.values.get(&joint).copied().unwrap_or(0.0)
    }

    pub fn as_map(&self) -> &BTreeMap<JointName, f32> {
        &self.values
    }

    /// Sets the fore-aft yoke column translation (`+X` Model axis, in metres).
    pub fn set_yoke_pitch_offset(&mut self, meters: f32) {
        self.yoke_pitch_offset_m = meters;
    }

    pub fn yoke_pitch_offset(&self) -> f32 {
        self.yoke_pitch_offset_m
    }

    /// Updates all 16 joints from a [`SimulationSnapshot`] and [`AircraftDefinition`], integrating
    /// propeller and wheel spin angles over `dt` seconds.
    pub fn step_from_snapshot(
        &mut self,
        snapshot: &SimulationSnapshot,
        aircraft: &AircraftDefinition,
        dt: f32,
        prop_angle_rad: &mut f32,
        wheel_angles_rad: &mut [f32; 3],
    ) {
        let tau = std::f32::consts::TAU;
        *prop_angle_rad = (*prop_angle_rad + (snapshot.state.rpm as f32 / 60.0) * tau * dt).rem_euclid(tau);
        for (idx, speed) in snapshot.state.wheels.iter().enumerate() {
            wheel_angles_rad[idx] = (wheel_angles_rad[idx] - (*speed as f32) * dt).rem_euclid(tau);
        }
        *self = Self::from_snapshot(snapshot, aircraft, *prop_angle_rad, *wheel_angles_rad);
    }

    /// Computes all 16 joint values from a [`SimulationSnapshot`] and explicit propeller/wheel angles.
    pub fn from_snapshot(
        snapshot: &SimulationSnapshot,
        aircraft: &AircraftDefinition,
        prop_angle_rad: f32,
        wheel_angles_rad: [f32; 3],
    ) -> Self {
        let [elevator, aileron, rudder, flaps] = snapshot.state.surfaces.map(|v| v as f32);
        let mut joints = Self::new();
        joints.set(JointName::Elevator, -elevator);
        joints.set(JointName::AileronRight, -aileron);
        joints.set(JointName::AileronLeft, aileron);
        joints.set(JointName::FlapRight, flaps);
        joints.set(JointName::FlapLeft, flaps);
        joints.set(JointName::Rudder, rudder);
        joints.set(JointName::TrimTab, (snapshot.controls.trim * aircraft.limits.trim * 2.0) as f32);
        joints.set(JointName::NoseSteer, -rudder * 0.75);
        joints.set(JointName::Propeller, prop_angle_rad);
        joints.set(JointName::WheelNose, wheel_angles_rad[0]);
        joints.set(JointName::WheelLeft, wheel_angles_rad[1]);
        joints.set(JointName::WheelRight, wheel_angles_rad[2]);

        if let [nose, left, right, ..] = aircraft.gear.as_slice() {
            let nose_travel = gear_travel(nose, snapshot.sensors.gear_loads[0]);
            let left_travel = gear_travel(left, snapshot.sensors.gear_loads[1]);
            let right_travel = gear_travel(right, snapshot.sensors.gear_loads[2]);
            let left_arm = (left.position[1].abs() - 0.4).max(0.1);
            let right_arm = (right.position[1].abs() - 0.4).max(0.1);
            joints.set(JointName::NoseOleo, nose_travel as f32);
            joints.set(JointName::GearLeft, -(left_travel.atan2(left_arm) as f32));
            joints.set(JointName::GearRight, right_travel.atan2(right_arm) as f32);
        }

        joints.set(JointName::Yoke, (snapshot.controls.aileron * 45.0 * DEG) as f32);
        joints.set_yoke_pitch_offset((-snapshot.controls.elevator * 0.07) as f32);
        joints
    }
}

fn gear_travel(gear: &GearDefinition, normal_load_n: f64) -> f64 {
    if gear.stiffness <= 0.0 {
        return 0.0;
    }
    (normal_load_n / gear.stiffness).clamp(0.0, gear.max_travel)
}

/// Rigid-body transform placing the aircraft's Physics Body frame (`+X` forward, `+Y` right, `+Z` down)
/// into WGS84 ECEF coordinates.
///
/// Subtraction of the camera eye (`eye_ecef`) is performed in `f64` before casting to `f32`,
/// preserving sub-millimetre precision anywhere on Earth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyTransform {
    /// Aircraft reference point in ECEF metres (`f64`).
    pub position_ecef: DVec3,
    /// Rotation matrix mapping Physics Body FRD vectors into ECEF axes.
    pub body_to_ecef: DMat3,
}

impl Default for BodyTransform {
    fn default() -> Self {
        Self { position_ecef: DVec3::ZERO, body_to_ecef: DMat3::IDENTITY }
    }
}

impl BodyTransform {
    pub fn new(position_ecef: DVec3, body_to_ecef: DMat3) -> Self {
        Self { position_ecef, body_to_ecef }
    }

    /// Constructs a [`BodyTransform`] from `SimulationState::position` (ECEF metres) and
    /// `SimulationState::attitude` (`[w, x, y, z]` quaternion rotating Body FRD -> ECEF).
    pub fn from_position_attitude(position_ecef: [f64; 3], attitude_wxyz: [f64; 4]) -> Self {
        let [w, x, y, z] = attitude_wxyz;
        let quat = DQuat::from_xyzw(x, y, z, w).normalize();
        Self { position_ecef: DVec3::from_array(position_ecef), body_to_ecef: DMat3::from_quat(quat) }
    }

    /// Constructs a [`BodyTransform`] directly from a [`SimulationSnapshot`].
    pub fn from_snapshot(snapshot: &SimulationSnapshot) -> Self {
        Self::from_position_attitude(snapshot.state.position, snapshot.state.attitude)
    }

    /// Places the aircraft at geodetic `(lat_rad, lon_rad, height_ellipsoid_m)` with Euler attitude
    /// `(heading_rad, pitch_rad, roll_rad)` relative to local North-East-Down (`NED`).
    pub fn from_geodetic(
        lat_rad: f64,
        lon_rad: f64,
        height_ellipsoid_m: f64,
        heading_rad: f64,
        pitch_rad: f64,
        roll_rad: f64,
    ) -> Self {
        let position_ecef = DVec3::from_array(to_ecef(lat_rad, lon_rad, height_ellipsoid_m));
        let [north, east, down] = ned_basis(lat_rad, lon_rad);
        let ned_to_ecef =
            DMat3::from_cols(DVec3::from_array(north), DVec3::from_array(east), DVec3::from_array(down));
        let q_ned = q_euler(roll_rad, pitch_rad, heading_rad);
        let body_to_ned = DMat3::from_quat(DQuat::from_xyzw(q_ned[1], q_ned[2], q_ned[3], q_ned[0]));
        let _ = qmul; // Keep parity with vfs-core conventions
        Self { position_ecef, body_to_ecef: ned_to_ecef * body_to_ned }
    }

    /// Returns the `f32` 4x4 matrix mapping Physics Body FRD (`+X` forward, `+Y` right, `+Z` down)
    /// into camera-relative ECEF metres (`position_ecef - eye_ecef` computed in `f64`).
    pub fn body_to_camera_ecef(&self, eye_ecef: DVec3) -> Mat4 {
        let rel_translation = (self.position_ecef - eye_ecef).as_vec3();
        let rot = self.body_to_ecef.as_mat3();
        Mat4::from_cols(
            rot.x_axis.extend(0.0),
            rot.y_axis.extend(0.0),
            rot.z_axis.extend(0.0),
            rel_translation.extend(1.0),
        )
    }

    /// Returns the `f32` 4x4 matrix mapping VectorFS Model space (`+X` forward, `+Y` up, `+Z` right)
    /// into camera-relative ECEF metres (`position_ecef - eye_ecef` computed in `f64`).
    pub fn model_to_camera_ecef(&self, eye_ecef: DVec3) -> Mat4 {
        let rel_translation = (self.position_ecef - eye_ecef).as_vec3();
        let model_to_ecef: Mat3 = (self.body_to_ecef * MODEL_TO_BODY_DMAT3).as_mat3();
        Mat4::from_cols(
            model_to_ecef.x_axis.extend(0.0),
            model_to_ecef.y_axis.extend(0.0),
            model_to_ecef.z_axis.extend(0.0),
            rel_translation.extend(1.0),
        )
    }
}
