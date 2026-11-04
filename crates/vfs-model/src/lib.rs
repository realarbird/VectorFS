//! Native glTF 2.0 (`.glb`) aircraft & scenery model loader, 16-[`JointName`] articulation,
//! and deferred G-buffer [`vfs_render::GeometryPass`] implementation.

pub mod glb;
pub mod joints;
pub mod pass;

pub use glb::{
    AlphaMode, DecodedImage, GlbAsset, MAX_GLB_BYTES, ModelError, ModelMaterial, ModelMesh, ModelNode,
    ModelPrimitive, ModelVertex, NodeJoint,
};
pub use joints::{
    BODY_TO_MODEL_DMAT3, BodyTransform, JointKind, JointName, JointValues, MODEL_TO_BODY_DMAT3,
};
pub use pass::{AircraftModelPass, ModelController, ModelStatus};

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::BufWriter;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use glam::{DVec3, Mat4, Vec3, Vec4};
    use vfs_core::geodesy::ned_basis;
    use vfs_core::math::DEG;
    use vfs_render::{Capture, Exposure, FrameInputs, FrameView, GeometryPass, Gpu};

    use super::{
        AircraftModelPass, BodyTransform, GlbAsset, JointName, JointValues, MAX_GLB_BYTES,
        MODEL_TO_BODY_DMAT3, ModelController, ModelError, ModelStatus,
    };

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

    fn build_synthetic_glb(material_json: &str) -> Vec<u8> {
        build_synthetic_glb_with_uv(material_json, [1.0, 0.0])
    }

    fn build_synthetic_glb_with_uv(material_json: &str, vertex1_uv: [f32; 2]) -> Vec<u8> {
        let mut bin = Vec::new();
        let positions: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        for p in positions {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let uvs: [[f32; 2]; 3] = [[0.0, 0.0], vertex1_uv, [1.0, 1.0]];
        for uv in uvs {
            for c in uv {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }

        let json_str = format!(
            r#"{{
                "asset": {{"version": "2.0"}},
                "buffers": [{{"byteLength": {}}}],
                "bufferViews": [
                    {{"buffer": 0, "byteOffset": 0, "byteLength": 36}},
                    {{"buffer": 0, "byteOffset": 36, "byteLength": 24}}
                ],
                "accessors": [
                    {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}},
                    {{"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2"}}
                ],
                "materials": [{material_json}],
                "meshes": [{{
                    "name": "test_quad",
                    "primitives": [{{
                        "attributes": {{"POSITION": 0, "TEXCOORD_0": 1}},
                        "material": 0
                    }}]
                }}],
                "nodes": [{{"name": "test_node", "mesh": 0}}],
                "scenes": [{{"nodes": [0]}}],
                "scene": 0
            }}"#,
            bin.len()
        );
        let mut json_bytes = json_str.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }

        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);
        glb
    }

    #[test]
    fn applies_khr_texture_transform_to_primitive_uvs() {
        // 1. Offset + scale sub-rectangle transform
        let glb = build_synthetic_glb(
            r#"{
                "name": "mat_atlas_subrect",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {
                        "index": 0,
                        "extensions": {
                            "KHR_texture_transform": {
                                "offset": [0.25, 0.828125],
                                "scale": [0.4375, 0.1640625]
                            }
                        }
                    }
                }
            }"#,
        );
        let asset = GlbAsset::from_slice(&glb).expect("parse offset/scale KHR_texture_transform GLB");
        let verts = &asset.meshes[0].primitives[0].vertices;
        assert!((verts[0].uv[0] - 0.25).abs() < 1e-6);
        assert!((verts[0].uv[1] - 0.828125).abs() < 1e-6);
        assert!((verts[1].uv[0] - (0.25 + 0.4375)).abs() < 1e-6);
        assert!((verts[1].uv[1] - 0.828125).abs() < 1e-6);
        assert!((verts[2].uv[0] - (0.25 + 0.4375)).abs() < 1e-6);
        assert!((verts[2].uv[1] - (0.828125 + 0.1640625)).abs() < 1e-6);

        // 2. Nonzero rotation (+pi/2) matches Khronos column-major T * R * S matrix: [1, 0] -> [0, +1]
        let rot_glb = build_synthetic_glb(&format!(
            r#"{{
                "name": "mat_rotated",
                "pbrMetallicRoughness": {{
                    "baseColorTexture": {{
                        "index": 0,
                        "extensions": {{
                            "KHR_texture_transform": {{
                                "rotation": {:.9}
                            }}
                        }}
                    }}
                }}
            }}"#,
            std::f32::consts::FRAC_PI_2
        ));
        let rot_asset = GlbAsset::from_slice(&rot_glb).expect("parse rotated KHR_texture_transform GLB");
        let rot_verts = &rot_asset.meshes[0].primitives[0].vertices;
        assert!(rot_verts[1].uv[0].abs() < 1e-6, "got {:?}", rot_verts[1].uv);
        assert!((rot_verts[1].uv[1] - 1.0).abs() < 1e-6, "got {:?}", rot_verts[1].uv);
        assert!((rot_verts[2].uv[0] - (-1.0)).abs() < 1e-6, "got {:?}", rot_verts[2].uv);
        assert!((rot_verts[2].uv[1] - 1.0).abs() < 1e-6, "got {:?}", rot_verts[2].uv);

        // 3. Shared-UV fast path succeeds when multiple slots share the same effective transform,
        //    and fails with ModelError::UnsupportedTextureTransform when slots differ (e.g. identity baseColor + offset normal).
        let matching_multi_slot_glb = build_synthetic_glb(
            r#"{
                "name": "mat_matching_slots",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {
                        "index": 0,
                        "extensions": {"KHR_texture_transform": {"offset": [0.25, 0.0], "scale": [0.5, 0.5]}}
                    }
                },
                "normalTexture": {
                    "index": 0,
                    "extensions": {"KHR_texture_transform": {"offset": [0.25, 0.0], "scale": [0.5, 0.5]}}
                }
            }"#,
        );
        let matching_asset = GlbAsset::from_slice(&matching_multi_slot_glb)
            .expect("matching multi-slot transform should load");
        assert!((matching_asset.meshes[0].primitives[0].vertices[0].uv[0] - 0.25).abs() < 1e-6);

        let mixed_slot_glb = build_synthetic_glb(
            r#"{
                "name": "mat_mixed_slots",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {"index": 0}
                },
                "normalTexture": {
                    "index": 0,
                    "extensions": {"KHR_texture_transform": {"offset": [0.25, 0.0]}}
                }
            }"#,
        );
        assert!(
            matches!(
                GlbAsset::from_slice(&mixed_slot_glb),
                Err(super::ModelError::UnsupportedTextureTransform { .. })
            ),
            "mixed per-slot UV transforms must be rejected"
        );

        // 4. Reject negative or nonzero texCoord on textureInfo or KHR_texture_transform override
        let negative_texcoord_info_glb = build_synthetic_glb(
            r#"{
                "name": "mat_neg_uv_info",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {"index": 0, "texCoord": -1}
                }
            }"#,
        );
        assert!(matches!(
            GlbAsset::from_slice(&negative_texcoord_info_glb),
            Err(super::ModelError::UnsupportedTextureTransform { .. })
        ));

        let nonzero_texcoord_info_glb = build_synthetic_glb(
            r#"{
                "name": "mat_uv1_info",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {"index": 0, "texCoord": 1}
                }
            }"#,
        );
        assert!(matches!(
            GlbAsset::from_slice(&nonzero_texcoord_info_glb),
            Err(super::ModelError::UnsupportedTextureTransform { .. })
        ));

        let nonzero_texcoord_ext_glb = build_synthetic_glb(
            r#"{
                "name": "mat_uv1_ext",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {
                        "index": 0,
                        "texCoord": 0,
                        "extensions": {"KHR_texture_transform": {"texCoord": 1, "offset": [0.25, 0.0]}}
                    }
                }
            }"#,
        );
        assert!(matches!(
            GlbAsset::from_slice(&nonzero_texcoord_ext_glb),
            Err(super::ModelError::UnsupportedTextureTransform { .. })
        ));

        // 5. Exact equality & zero-rotation regressions for large UV coordinates
        let near_identity_scale_glb = build_synthetic_glb_with_uv(
            r#"{
                "name": "mat_near_identity_scale",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {
                        "index": 0,
                        "extensions": {"KHR_texture_transform": {"scale": [1.0000005, 1.0]}}
                    }
                }
            }"#,
            [1_048_576.0, 0.0],
        );
        let near_scale_asset =
            GlbAsset::from_slice(&near_identity_scale_glb).expect("near-identity scale should apply");
        let near_scale_uv = near_scale_asset.meshes[0].primitives[0].vertices[1].uv;
        assert!(
            (near_scale_uv[0] - 1_048_576.5).abs() < 1e-6 && near_scale_uv[1].abs() < 1e-6,
            "got {near_scale_uv:?}, expected [1048576.5, 0.0]"
        );

        let differing_near_identity_slots_glb = build_synthetic_glb(
            r#"{
                "name": "mat_differing_near_identity",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {"index": 0}
                },
                "normalTexture": {
                    "index": 0,
                    "extensions": {"KHR_texture_transform": {"scale": [1.0000005, 1.0]}}
                }
            }"#,
        );
        assert!(
            matches!(
                GlbAsset::from_slice(&differing_near_identity_slots_glb),
                Err(super::ModelError::UnsupportedTextureTransform { .. })
            ),
            "differing near-identity slot scales must be rejected"
        );

        let small_rot_glb = build_synthetic_glb_with_uv(
            r#"{
                "name": "mat_small_rotation",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {
                        "index": 0,
                        "extensions": {"KHR_texture_transform": {"offset": [0.25, 0.0], "rotation": 1.0e-9}}
                    }
                }
            }"#,
            [500_000_000.0, 0.0],
        );
        let small_rot_asset =
            GlbAsset::from_slice(&small_rot_glb).expect("small nonzero rotation should apply");
        let small_rot_uv = small_rot_asset.meshes[0].primitives[0].vertices[1].uv;
        assert!(
            (small_rot_uv[0] - 500_000_000.0).abs() < 1e-6 && (small_rot_uv[1] - 0.5).abs() < 1e-6,
            "got {small_rot_uv:?}, expected [500000000.0, 0.5]"
        );

        // 6. Verify trainer180_cockpit.glb loads cleanly and applies its sub-rectangle UVs
        let cockpit_candidates = [
            std::env::var("VFS_ASSETS_OUT")
                .ok()
                .map(|d| Path::new(&d).join("trainer180").join("trainer180_cockpit.glb")),
            Some(PathBuf::from("/Volumes/VectorFS/assets-out/trainer180/trainer180_cockpit.glb")),
        ];
        if let Some(cockpit_path) = cockpit_candidates.into_iter().flatten().find(|p| p.is_file()) {
            let cockpit = GlbAsset::load_from_path(&cockpit_path).expect("parse trainer180_cockpit.glb");
            let gps_mesh = cockpit
                .meshes
                .iter()
                .find(|m| m.name == "display_face_gps_mesh")
                .expect("find display_face_gps_mesh in trainer180_cockpit.glb");
            let gps_uvs = &gps_mesh.primitives[0].vertices;
            let min_u = gps_uvs.iter().map(|v| v.uv[0]).fold(f32::INFINITY, f32::min);
            let max_u = gps_uvs.iter().map(|v| v.uv[0]).fold(f32::NEG_INFINITY, f32::max);
            assert!((min_u - 0.25).abs() < 1e-4 && (max_u - (0.25 + 0.4375)).abs() < 1e-4);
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
        if capture.gpu().is_software_adapter() {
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

    fn resolve_trainer180_cockpit_glb() -> Option<PathBuf> {
        if let Ok(assets_out) = std::env::var("VFS_ASSETS_OUT") {
            let candidate = Path::new(&assets_out).join("trainer180").join("trainer180_cockpit.glb");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let fallback = Path::new("/Volumes/VectorFS/assets-out/trainer180/trainer180_cockpit.glb");
        if fallback.is_file() {
            return Some(fallback.to_path_buf());
        }
        None
    }

    fn build_synthetic_glb_with_png_texture(width: u32, height: u32) -> Vec<u8> {
        let mut png_bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("write synthetic PNG header");
            let pixels = vec![255u8; (width as usize) * (height as usize) * 4];
            writer.write_image_data(&pixels).expect("write synthetic PNG data");
        }

        let mut bin = Vec::new();
        let positions: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        for p in positions {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let png_offset = bin.len();
        let png_len = png_bytes.len();
        bin.extend_from_slice(&png_bytes);
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }

        let json_str = format!(
            r#"{{
                "asset": {{"version": "2.0"}},
                "buffers": [{{"byteLength": {}}}],
                "bufferViews": [
                    {{"buffer": 0, "byteOffset": 0, "byteLength": 36}},
                    {{"buffer": 0, "byteOffset": {}, "byteLength": {}}}
                ],
                "accessors": [
                    {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}}
                ],
                "images": [{{"name": "oversized_tex", "bufferView": 1, "mimeType": "image/png"}}],
                "textures": [{{"source": 0}}],
                "materials": [{{
                    "name": "mat_oversized",
                    "pbrMetallicRoughness": {{
                        "baseColorTexture": {{"index": 0}}
                    }}
                }}],
                "meshes": [{{
                    "name": "test_tri",
                    "primitives": [{{
                        "attributes": {{"POSITION": 0}},
                        "material": 0
                    }}]
                }}],
                "nodes": [{{"name": "test_node", "mesh": 0}}],
                "scenes": [{{"nodes": [0]}}],
                "scene": 0
            }}"#,
            bin.len(),
            png_offset,
            png_len
        );
        let mut json_bytes = json_str.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }

        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);
        glb
    }

    #[test]
    fn model_controller_rejects_invalid_and_oversized_files_and_reports_missing_joints() {
        let temp_dir = std::env::temp_dir().join(format!("vfs-model-test-{}", std::process::id()));
        std::fs::create_dir_all(&temp_dir).expect("create temp test dir");

        let missing_path = temp_dir.join("does_not_exist.glb");
        let non_glb_path = temp_dir.join("not_a_glb.txt");
        std::fs::write(&non_glb_path, b"not a valid glTF binary file").expect("write non-GLB file");

        let oversized_path = temp_dir.join("oversized.glb");
        {
            let file = File::create(&oversized_path).expect("create oversized sparse file");
            file.set_len(MAX_GLB_BYTES + 1).expect("set_len above 256 MiB");
        }

        assert!(matches!(
            GlbAsset::load_from_path(&oversized_path),
            Err(ModelError::FileTooLarge { size, max: MAX_GLB_BYTES, .. }) if size == MAX_GLB_BYTES + 1
        ));

        let controller = ModelController::default();
        assert_eq!(controller.status(), ModelStatus::Idle);

        for bad_path in [&missing_path, &non_glb_path, &oversized_path] {
            controller.load(bad_path.clone());
            controller.wait_for_worker();
            match controller.status() {
                ModelStatus::Failed(msg) => assert!(!msg.is_empty()),
                other => panic!("expected Failed for {}, got {other:?}", bad_path.display()),
            }
        }

        if let (Some(exterior_path), Some(cockpit_path)) =
            (resolve_trainer180_glb(), resolve_trainer180_cockpit_glb())
        {
            let exterior = GlbAsset::load_from_path(&exterior_path).expect("load exterior GLB");
            assert!(
                exterior.missing_joints().is_empty(),
                "exterior GLB should have all 16 joints, missing: {:?}",
                exterior.missing_joints()
            );

            let cockpit = GlbAsset::load_from_path(&cockpit_path).expect("load cockpit GLB");
            let expected_missing: Vec<JointName> =
                JointName::ALL.into_iter().filter(|&j| j != JointName::Yoke).collect();
            assert_eq!(
                cockpit.missing_joints(),
                expected_missing,
                "cockpit GLB should report all 15 non-yoke exterior joints as missing"
            );

            // A newer load request supersedes an older pending decoded result before GPU upload.
            controller.load(cockpit_path.clone());
            controller.wait_for_worker();
            assert_eq!(
                controller.status(),
                ModelStatus::Loading(cockpit_path),
                "status must stay Loading until GPU upload in AircraftModelPass::prepare"
            );
            controller.load(exterior_path.clone());
            assert_eq!(controller.status(), ModelStatus::Loading(exterior_path));
            controller.wait_for_worker();
            let (_, pending_asset) =
                controller.take_pending_upload().expect("superseded load should leave newest asset pending");
            assert_eq!(pending_asset.name, "trainer180_exterior.glb");
            assert!(pending_asset.missing_joints().is_empty());
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn worker_retirement_window_does_not_strand_concurrent_load() {
        use std::sync::Barrier;

        let temp_dir = std::env::temp_dir().join(format!("vfs-model-retire-{}", std::process::id()));
        std::fs::create_dir_all(&temp_dir).expect("create retirement test dir");

        let first_path = temp_dir.join("first.glb");
        let second_path = temp_dir.join("second.glb");
        let glb_bytes = build_synthetic_glb(r#"{"name": "mat_default"}"#);
        std::fs::write(&first_path, &glb_bytes).expect("write first.glb");
        std::fs::write(&second_path, &glb_bytes).expect("write second.glb");

        let controller = ModelController::default();
        let entered_retirement = Arc::new(Barrier::new(2));
        let release_retirement = Arc::new(Barrier::new(2));
        {
            let entered = entered_retirement.clone();
            let release = release_retirement.clone();
            controller.set_retirement_hook(move || {
                entered.wait();
                release.wait();
            });
        }

        controller.load(first_path);
        // Park Worker 1 in the exact window after exiting the decode loop (observing an empty queue)
        // and before WorkerGuard::drop runs at the end of run_decode_worker.
        entered_retirement.wait();

        // Enqueue a second load while Worker 1 is parked before WorkerGuard::drop, then release Worker 1
        // so its WorkerGuard::drop executes after the second load has been queued/spawned.
        controller.load(second_path.clone());
        release_retirement.wait();

        controller.wait_for_worker();
        assert_eq!(controller.status(), ModelStatus::Loading(second_path));
        let (generation, pending_asset) = controller
            .take_pending_upload()
            .expect("second load queued during worker retirement must complete");
        assert_eq!(generation, 2);
        assert_eq!(pending_asset.name, "second.glb");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn runtime_aircraft_model_swap_preserves_pose_joints_and_recovers_from_failures() {
        let (Some(exterior_path), Some(cockpit_path)) =
            (resolve_trainer180_glb(), resolve_trainer180_cockpit_glb())
        else {
            eprintln!("Skipping runtime aircraft model swap test: trainer180 GLBs not found");
            return;
        };

        let Ok(gpu) = pollster::block_on(Gpu::new(wgpu::Instance::default(), None, true)) else {
            eprintln!("Skipping runtime aircraft model swap test: no GPU adapter available");
            return;
        };
        if gpu.is_software_adapter() {
            eprintln!(
                "Skipping runtime aircraft model GPU swap test on software adapter ({:?})",
                gpu.adapter.get_info().name
            );
            return;
        }

        let view_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("test view layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let initial_asset =
            Arc::new(GlbAsset::load_from_path(&exterior_path).expect("load initial exterior GLB"));
        let initial_draws = initial_asset
            .nodes
            .iter()
            .filter_map(|n| n.mesh_index)
            .flat_map(|m| &initial_asset.meshes[m].primitives)
            .filter(|p| !p.indices.is_empty() && !p.vertices.is_empty())
            .count();

        let mut pass = AircraftModelPass::from_asset(&gpu, &view_layout, initial_asset.clone());
        let controller = pass.controller();
        assert_eq!(controller.status(), ModelStatus::Idle);
        assert_eq!(pass.draw_count(), initial_draws);

        let pose = BodyTransform::from_geodetic(43.6073 * DEG, -110.7377 * DEG, 1965.0, 1.2, 0.05, -0.08);
        let mut joints = JointValues::new();
        joints.set(JointName::Elevator, -0.22);
        joints.set(JointName::Rudder, 0.14);
        joints.set(JointName::Yoke, 0.31);
        joints.set_yoke_pitch_offset(-0.03);
        controller.set_pose(pose);
        controller.set_joints(joints.clone());

        let view = FrameView {
            eye_ecef: pose.position_ecef + DVec3::new(15.0, 0.0, 0.0),
            view_proj: Mat4::IDENTITY,
            sun_ecef: Vec3::Z,
            frame: 1,
            viewport: (1280, 720),
            fov_y: 45.0f32.to_radians(),
        };
        pass.prepare(&gpu, &view);

        let temp_dir = std::env::temp_dir().join(format!("vfs-model-swap-{}", std::process::id()));
        std::fs::create_dir_all(&temp_dir).expect("create swap temp dir");
        let missing_path = temp_dir.join("missing.glb");
        let non_glb_path = temp_dir.join("corrupt.glb");
        std::fs::write(&non_glb_path, b"not a glb").expect("write corrupt glb");
        let oversized_file_path = temp_dir.join("huge.glb");
        File::create(&oversized_file_path)
            .expect("create huge glb")
            .set_len(MAX_GLB_BYTES + 1024)
            .expect("set_len above 256 MiB");

        let max_tex_dim = gpu.device.limits().max_texture_dimension_2d;
        let oversized_tex_glb = build_synthetic_glb_with_png_texture(max_tex_dim + 1, 1);
        let oversized_tex_path = temp_dir.join("oversized_texture.glb");
        std::fs::write(&oversized_tex_path, &oversized_tex_glb).expect("write oversized texture glb");

        // 1. Missing path, non-GLB file, oversized (>256 MiB) file, and oversized (>max_texture_dimension_2d)
        //    texture each end in Failed and leave the old model, pose, and joints in place.
        for bad_path in [&missing_path, &non_glb_path, &oversized_file_path, &oversized_tex_path] {
            controller.load(bad_path.clone());
            controller.wait_for_worker();
            pass.prepare(&gpu, &view);
            assert!(
                matches!(controller.status(), ModelStatus::Failed(_)),
                "expected Failed for {}, got {:?}",
                bad_path.display(),
                controller.status()
            );
            assert!(
                Arc::ptr_eq(pass.asset(), &initial_asset),
                "failed load of {} must keep old asset in place",
                bad_path.display()
            );
            assert_eq!(pass.draw_count(), initial_draws);
            assert_eq!(controller.pose(), pose);
            assert_eq!(controller.joints(), joints);
        }

        // 2. Swap to cockpit GLB: Ready is set only after prepare(), reports the 15 missing exterior joints,
        //    and preserves pose & joint values.
        controller.load(cockpit_path.clone());
        controller.wait_for_worker();
        assert_eq!(
            controller.status(),
            ModelStatus::Loading(cockpit_path),
            "Ready must not be set before AircraftModelPass::prepare"
        );
        assert!(
            Arc::ptr_eq(pass.asset(), &initial_asset),
            "old model must keep drawing until prepare() performs the swap"
        );

        pass.prepare(&gpu, &view);
        let expected_missing: Vec<JointName> =
            JointName::ALL.into_iter().filter(|&j| j != JointName::Yoke).collect();
        match controller.status() {
            ModelStatus::Ready { name, triangles, missing_joints } => {
                assert_eq!(name, "trainer180_cockpit.glb");
                assert_eq!(triangles, pass.asset().total_triangles());
                assert!(triangles > 1_000);
                assert_eq!(missing_joints, expected_missing);
            }
            other => panic!("expected Ready after cockpit swap, got {other:?}"),
        }
        assert!(!Arc::ptr_eq(pass.asset(), &initial_asset));
        assert_eq!(controller.pose(), pose);
        assert_eq!(controller.joints(), joints);

        // 3. Swap back to exterior GLB: reports zero missing joints and preserves pose & joint values.
        controller.load(exterior_path);
        controller.wait_for_worker();
        pass.prepare(&gpu, &view);
        match controller.status() {
            ModelStatus::Ready { name, triangles, missing_joints } => {
                assert_eq!(name, "trainer180_exterior.glb");
                assert_eq!(triangles, initial_asset.total_triangles());
                assert!(missing_joints.is_empty(), "exterior GLB should report no missing joints");
            }
            other => panic!("expected Ready after exterior swap, got {other:?}"),
        }
        assert_eq!(pass.draw_count(), initial_draws);
        assert_eq!(controller.pose(), pose);
        assert_eq!(controller.joints(), joints);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
