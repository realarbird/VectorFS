//! The pilot's view from the left seat: the cockpit model with live instruments, and the control
//! under the mouse.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use vfs_avionics::{CockpitAvionicsAtlas, cockpit_panel_uv_rects};
use vfs_core::types::SimulationSnapshot;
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

/// Just aft of the throttle's pivot on the panel, model metres: its knob.
pub const THROTTLE_KNOB: DVec3 = DVec3::new(0.9, 0.07, -0.03);

/// The cockpit model, its live instrument atlas and the controls it can pick.
pub struct Cockpit {
    asset: Arc<GlbAsset>,
    pub controller: ModelController,
    atlas: CockpitAvionicsAtlas,
    map: InteractionMap,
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
        Ok(Some((Self { asset, controller, atlas, map: InteractionMap::trainer180() }, pass)))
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
        self.controller.set_joints(joints.clone());
        self.controller.set_visibility(cockpit_visibility(shown));
        if shown && let Err(error) = self.atlas.update_and_render(gpu, Some(snapshot), dt) {
            log::error!("cockpit instruments did not draw: {error:#}");
        }
    }

    /// The control under window point `cursor` of a `size` view looking along `look`.
    pub fn control_at(
        &self,
        look: Look,
        cursor: (f64, f64),
        size: (f64, f64),
        joints: &JointValues,
    ) -> Option<&Interaction> {
        self.map.pick(&self.asset, joints, look.ray(cursor, size)).map(|(_, interaction)| interaction)
    }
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
    fn the_throttle_is_named_where_it_is_drawn() {
        let Some(path) = path() else {
            eprintln!("Skipping: the cockpit model is not built");
            return;
        };
        let asset = GlbAsset::load_from_path(&path).unwrap();
        let (map, joints, size) = (InteractionMap::trainer180(), JointValues::default(), (1600.0, 900.0));
        let look = Look { yaw: 0.12, pitch: -0.4 };
        let pixel = look.pixel(THROTTLE_KNOB, size).unwrap();
        let (_, control) =
            map.pick(&asset, &joints, look.ray(pixel, size)).expect("nothing under the throttle");
        assert_eq!(control.channel, "controls.throttle", "{pixel:?} is on {}", control.label);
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
