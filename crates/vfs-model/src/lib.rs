//! Native glTF 2.0 (`.glb`) aircraft & scenery model loader, 16-[`JointName`] articulation,
//! and deferred G-buffer [`vfs_render::GeometryPass`] implementation.

pub mod glb;
pub mod joints;
pub mod pass;

pub use glb::{
    AlphaMode, DecodedImage, GlbAsset, ModelError, ModelMaterial, ModelMesh, ModelNode, ModelPrimitive,
    ModelVertex, NodeJoint,
};
pub use joints::{
    BODY_TO_MODEL_DMAT3, BodyTransform, JointKind, JointName, JointValues, MODEL_TO_BODY_DMAT3,
};
pub use pass::{AircraftModelPass, ModelController};

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::BufWriter;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use glam::{DVec3, Vec4};
    use vfs_core::geodesy::ned_basis;
    use vfs_core::math::DEG;
    use vfs_render::{Capture, Exposure, FrameInputs};

    use super::{AircraftModelPass, BodyTransform, GlbAsset, JointName, JointValues, MODEL_TO_BODY_DMAT3};

    fn resolve_trainer180_glb() -> Option<PathBuf> {
        if let Ok(assets_out) = std::env::var("VFS_ASSETS_OUT") {
            let candidate = Path::new(&assets_out).join("trainer180").join("trainer180_exterior.glb");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let fallback = Path::new("/Volumes/VectorFS/assets-out/trainer180/trainer180_exterior.glb");
        if fallback.is_file() {
            return Some(fallback.to_path_buf());
        }
        None
    }

    fn resolve_model_captures_dir() -> PathBuf {
        if let Ok(assets_out) = std::env::var("VFS_ASSETS_OUT") {
            return Path::new(&assets_out).join("model-captures");
        }
        PathBuf::from("/Volumes/VectorFS/assets-out/model-captures")
    }

    fn write_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create capture parent directory");
        }
        let file = File::create(path).expect("create PNG file");
        let writer = BufWriter::new(file);
        let mut encoder = png::Encoder::new(writer, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut png_writer = encoder.write_header().expect("write PNG header");
        png_writer.write_image_data(rgba).expect("write PNG image data");
    }

    #[test]
    fn joint_names_and_model_to_body_transform_are_consistent() {
        assert_eq!(JointName::ALL.len(), 16);
        for joint in JointName::ALL {
            let name = joint.as_str();
            assert_eq!(JointName::from_node_name(name), Some(joint));
        }
        assert_eq!(JointName::from_node_name("nonexistentJoint"), None);

        // Determinant of MODEL_TO_BODY_DMAT3 must be +1.0 (right-handed rotation).
        assert!((MODEL_TO_BODY_DMAT3.determinant() - 1.0).abs() < 1e-12);

        // Model (+X forward, +Y up, +Z right) -> Body FRD (+X forward, +Y right, +Z down).
        let fwd_body = MODEL_TO_BODY_DMAT3 * DVec3::X;
        let up_body = MODEL_TO_BODY_DMAT3 * DVec3::Y;
        let right_body = MODEL_TO_BODY_DMAT3 * DVec3::Z;
        assert!((fwd_body - DVec3::X).length() < 1e-12);
        assert!((up_body - (-DVec3::Z)).length() < 1e-12);
        assert!((right_body - DVec3::Y).length() < 1e-12);

        // At KJAC heading due north (0), pitch 0, roll 0:
        // Model +X -> local North, Model +Y -> local Up (-Down), Model +Z -> local East.
        let lat = 43.6073 * DEG;
        let lon = -110.7377 * DEG;
        let pose = BodyTransform::from_geodetic(lat, lon, 1.36, 0.0, 0.0, 0.0);
        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;

        let eye = pose.position_ecef + north * -10.0 + up * 2.0;
        let mat = pose.model_to_camera_ecef(eye);

        let origin_cam = (mat * Vec4::new(0.0, 0.0, 0.0, 1.0)).truncate();
        let expected_origin = (pose.position_ecef - eye).as_vec3();
        assert!((origin_cam - expected_origin).length() < 1e-4);

        let x_ecef = (mat * Vec4::new(1.0, 0.0, 0.0, 0.0)).truncate();
        let y_ecef = (mat * Vec4::new(0.0, 1.0, 0.0, 0.0)).truncate();
        let z_ecef = (mat * Vec4::new(0.0, 0.0, 1.0, 0.0)).truncate();
        assert!((x_ecef - north.as_vec3()).length() < 1e-5);
        assert!((y_ecef - up.as_vec3()).length() < 1e-5);
        assert!((z_ecef - east.as_vec3()).length() < 1e-5);
    }

    #[test]
    fn loads_trainer180_glb_and_drives_all_16_joints() {
        let Some(glb_path) = resolve_trainer180_glb() else {
            eprintln!(
                "Skipping trainer180_exterior.glb articulation test: GLB not found in $VFS_ASSETS_OUT/trainer180/"
            );
            return;
        };

        let asset = GlbAsset::load_from_path(&glb_path).expect("parse trainer180_exterior.glb");
        assert!(asset.total_triangles() > 1_000);
        assert!(!asset.images.is_empty());

        for joint in JointName::ALL {
            assert!(
                asset.joints.contains_key(&joint),
                "trainer180_exterior.glb is missing required JointName node '{}'",
                joint.as_str()
            );
        }

        let rest_matrices = asset.evaluate_node_matrices(&JointValues::default());
        for joint in JointName::ALL {
            let mut active = JointValues::new();
            active.set(joint, 0.18);
            if joint == JointName::Yoke {
                active.set_yoke_pitch_offset(-0.04);
            }
            let moved_matrices = asset.evaluate_node_matrices(&active);
            let node_idx = asset.joints[&joint];
            let diff = (moved_matrices[node_idx] - rest_matrices[node_idx])
                .to_cols_array()
                .into_iter()
                .map(f32::abs)
                .fold(0.0f32, f32::max);
            assert!(diff > 1e-4, "Joint '{}' node transform did not change when driven", joint.as_str());
        }
    }

    #[test]
    fn captures_trainer180_on_reference_ground_at_kjac() {
        let Some(glb_path) = resolve_trainer180_glb() else {
            eprintln!(
                "Skipping trainer180 KJAC capture test: trainer180_exterior.glb not found in $VFS_ASSETS_OUT/trainer180/"
            );
            return;
        };

        let asset = Arc::new(GlbAsset::load_from_path(&glb_path).expect("parse trainer180_exterior.glb"));

        // Deflect control surfaces on CPU first so articulation is always verified even on software adapters.
        let mut joints = JointValues::new();
        joints.set(JointName::FlapLeft, 12.0 * DEG as f32);
        joints.set(JointName::FlapRight, 12.0 * DEG as f32);
        joints.set(JointName::AileronLeft, 10.0 * DEG as f32);
        joints.set(JointName::AileronRight, -10.0 * DEG as f32);
        joints.set(JointName::Elevator, -10.0 * DEG as f32);
        joints.set(JointName::TrimTab, 6.0 * DEG as f32);
        joints.set(JointName::Rudder, 11.0 * DEG as f32);
        joints.set(JointName::NoseSteer, -8.5 * DEG as f32);
        joints.set(JointName::Propeller, 28.0 * DEG as f32);
        joints.set(JointName::NoseOleo, 0.02);
        joints.set(JointName::GearLeft, -0.012);
        joints.set(JointName::GearRight, 0.012);
        joints.set(JointName::Yoke, 15.0 * DEG as f32);
        joints.set_yoke_pitch_offset(-0.025);
        let evaluated = asset.evaluate_node_matrices(&joints);
        assert_eq!(evaluated.len(), asset.nodes.len());

        let (width, height) = (1280, 720);
        let Ok(mut capture) = Capture::new(width, height) else {
            eprintln!("Skipping trainer180 KJAC capture test: no headless GPU adapter available");
            return;
        };
        if capture.gpu().adapter.get_info().device_type == wgpu::DeviceType::Cpu {
            eprintln!(
                "Skipping trainer180 KJAC GPU capture on software adapter ({}): CPU GLB and joint checks passed",
                capture.adapter()
            );
            return;
        }

        capture.add_reference_ground();
        let view_layout = capture.renderer_mut().view_layout().clone();
        let model_pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        assert!(model_pass.draw_count() > 10);
        let controller = model_pass.controller();
        capture.renderer_mut().add_pass(Box::new(model_pass));

        // KJAC (Jackson Hole, WY) Runway 19 coordinates on ReferenceGround (WGS84 height 0.0 m).
        let lat = 43.6073 * DEG;
        let lon = -110.7377 * DEG;
        let heading = 195.0 * DEG;
        let ground_pitch = 4.2 * DEG;
        let pose = BodyTransform::from_geodetic(lat, lon, 1.35, heading, ground_pitch, 0.0);
        controller.set_pose(pose);
        controller.set_joints(joints);

        let [_north, _east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up_d = -down;
        let up = up_d.as_vec3();

        // Aircraft forward/right axes in ECEF for framing camera angles around the Trainer 180.
        let ac_fwd = pose.body_to_ecef * DVec3::X;
        let ac_right = pose.body_to_ecef * DVec3::Y;

        // Warm afternoon sun illuminating the starboard-front flank, upper wing, and fuselage stripe.
        let sun = (ac_fwd.as_vec3() * 0.45 + ac_right.as_vec3() * 0.58 + up * 0.68).normalize();

        let out_dir = resolve_model_captures_dir();
        let target_ecef = pose.position_ecef + ac_fwd * -0.55 + up_d * 0.10;

        // 1. Front-starboard three-quarter spotter view on ReferenceGround at KJAC
        let eye_front = pose.position_ecef + ac_fwd * 6.2 + ac_right * 5.2 + up_d * 1.45;
        let fwd_front = (target_ecef - eye_front).as_vec3().normalize();
        let inputs_front = FrameInputs {
            eye_ecef: eye_front,
            forward: fwd_front,
            up,
            fov_y: 42.0f32.to_radians(),
            sun,
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let _ = capture.frame(&inputs_front).expect("warmup frame");
        let pixels = capture.frame(&inputs_front).expect("read front capture pixels");
        assert_eq!(pixels.len(), (width * height * 4) as usize);

        // Verify central region contains lit aircraft pixels distinct from ground and sky.
        let mut bright_aircraft_pixels = 0usize;
        for y in (height * 3 / 10)..(height * 7 / 10) {
            for x in (width * 3 / 10)..(width * 7 / 10) {
                let idx = ((y * width + x) * 4) as usize;
                let (r, g, b) = (pixels[idx], pixels[idx + 1], pixels[idx + 2]);
                if r > 120 && g > 115 && b > 105 && (i32::from(r) - i32::from(b)).abs() < 55 {
                    bright_aircraft_pixels += 1;
                }
            }
        }
        assert!(
            bright_aircraft_pixels > 2_000,
            "expected lit white/livery aircraft pixels in center of KJAC capture, got {bright_aircraft_pixels}"
        );

        let front_path = out_dir.join("01-trainer180-kjac-ground.png");
        write_rgba_png(&front_path, width, height, &pixels);

        // 2. Aft-port three-quarter view highlighting deflected flaps, ailerons, elevator, and rudder
        let eye_rear = pose.position_ecef + ac_fwd * -7.4 + ac_right * -5.2 + up_d * 1.85;
        let fwd_rear = (target_ecef - eye_rear).as_vec3().normalize();
        let sun_rear = (ac_fwd.as_vec3() * -0.45 + ac_right.as_vec3() * -0.58 + up * 0.68).normalize();
        let inputs_rear = FrameInputs {
            eye_ecef: eye_rear,
            forward: fwd_rear,
            up,
            fov_y: 40.0f32.to_radians(),
            sun: sun_rear,
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let rear_pixels = capture.frame(&inputs_rear).expect("read rear capture pixels");
        let rear_path = out_dir.join("02-trainer180-kjac-rear.png");
        write_rgba_png(&rear_path, width, height, &rear_pixels);
    }
}
