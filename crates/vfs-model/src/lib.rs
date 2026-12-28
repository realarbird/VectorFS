//! Native glTF 2.0 (`.glb`) aircraft & scenery model loader, 16-[`JointName`] articulation,
//! and deferred G-buffer [`vfs_render::GeometryPass`] implementation.

pub mod glb;
pub mod interaction;
pub mod joints;
pub mod pass;

pub use glb::{
    AlphaMode, DecodedImage, GlbAsset, MAX_GLB_BYTES, ModelError, ModelMaterial, ModelMesh, ModelNode,
    ModelPrimitive, ModelVertex, NodeJoint,
};
pub use interaction::{Detent, Interaction, InteractionMap, Pick, Ray, TRAINER180_INTERACTION_MAP};
pub use joints::{
    BODY_TO_MODEL_DMAT3, BodyTransform, JointKind, JointName, JointValues, MODEL_TO_BODY_DMAT3, PartPose,
};
pub use pass::{
    AUTHORED_LAMP_NITS, AircraftModelPass, Emission, ModelController, ModelSetup, ModelStatus, Visibility,
    WindshieldRain, WindshieldWetness, pipeline_sets_made,
};

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::BufWriter;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use crate::Emission;

    use glam::{DVec3, Mat4, Vec3, Vec4};
    use vfs_core::geodesy::ned_basis;
    use vfs_core::math::DEG;
    use vfs_render::{Capture, Exposure, FrameInputs, FrameView, GeometryPass, Gpu};

    use super::{
        AircraftModelPass, BodyTransform, GlbAsset, JointName, JointValues, MAX_GLB_BYTES,
        MODEL_TO_BODY_DMAT3, ModelController, ModelError, ModelStatus, Visibility,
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
        let Some(mut capture) = Capture::for_test(width, height) else {
            return;
        };
        if !capture.gpu().runs_capture_checks() {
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
        capture
            .renderer_mut()
            .set_shadow_focus(Some(vfs_render::ShadowFocus { center_ecef: pose.position_ecef, radius: 8.0 }));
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

    /// Two models side by side, the second drawn with the first one's pipelines or with its own: the
    /// frame is the same, byte for byte, and each keeps its own pose, color and light.
    #[test]
    fn a_model_drawn_with_another_ones_pipelines_looks_the_same() {
        let model = |color: [f32; 3]| {
            let glb = build_synthetic_glb(&format!(
                r#"{{"name": "plate", "doubleSided": true, "emissiveFactor": [1.0, 1.0, 1.0],
                    "pbrMetallicRoughness": {{"baseColorFactor": [{}, {}, {}, 1.0], "metallicFactor": 0.0}}}}"#,
                color[0], color[1], color[2]
            ));
            Arc::new(GlbAsset::from_slice(&glb).expect("synthetic plate"))
        };
        let (red, blue) = (model([0.6, 0.05, 0.05]), model([0.05, 0.05, 0.6]));
        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let up = -DVec3::from_array(ned_basis(lat, lon)[2]);
        let near = BodyTransform::from_geodetic(lat, lon, 1.0, 0.0, 0.0, 0.0);
        let along = near.body_to_ecef * DVec3::X;
        let (right, middle) = (near.body_to_ecef * DVec3::Y, near.position_ecef + up * 0.33);
        let inputs = FrameInputs {
            eye_ecef: middle + right * 5.0,
            forward: (-right).as_vec3(),
            up: up.as_vec3(),
            fov_y: 40.0f32.to_radians(),
            sun: (up * 0.8 + right * 0.6).normalize().as_vec3(),
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let frame = |second: Option<bool>| -> Option<Vec<u8>> {
            let mut capture = Capture::for_test(96, 64)?;
            let layout = capture.renderer_mut().view_layout().clone();
            let first = AircraftModelPass::from_asset(capture.gpu(), &layout, Arc::clone(&red));
            first.controller().set_pose(near);
            first.controller().set_emission(Emission::dark());
            let second = second.map(|shared| {
                let blue = Arc::clone(&blue);
                let pass = if shared {
                    first.another(capture.gpu(), blue).expect("another")
                } else {
                    AircraftModelPass::from_asset(capture.gpu(), &layout, blue)
                };
                let pose = BodyTransform { position_ecef: near.position_ecef + along * 1.2, ..near };
                pass.controller().set_pose(pose);
                pass
            });
            capture.renderer_mut().add_pass(Box::new(first));
            if let Some(second) = second {
                capture.renderer_mut().add_pass(Box::new(second));
            }
            (0..4).map(|_| capture.frame(&inputs).expect("frame")).last()
        };
        let Some(alone) = frame(None) else { return };
        let (own, shared) = (frame(Some(false)).unwrap(), frame(Some(true)).unwrap());
        assert!(own == shared, "the second model isn't drawn as with its own");
        let tinted = |pixels: &[u8], over: usize, under: usize| {
            pixels.chunks(4).filter(|p| i32::from(p[over]) > i32::from(p[under]) + 60).count()
        };
        eprintln!(
            "alone {} red {} blue, with the second {} and {}",
            tinted(&alone, 0, 2),
            tinted(&alone, 2, 0),
            tinted(&shared, 0, 2),
            tinted(&shared, 2, 0)
        );
        assert_eq!(tinted(&shared, 0, 2), tinted(&alone, 0, 2), "the first is still there");
        assert!(tinted(&shared, 2, 0) > tinted(&alone, 2, 0) + 100, "the second isn't there");
    }

    /// The weather shows on a model only where its pass stands out in it (an airport's
    /// structures): a triangle whose normal faces up (the loader's model-space up, as the synthetic
    /// triangle has none of its own), seen from 2.5 m to its side, whitens under full snow cover
    /// and darkens in the rain, a bare metal one less; on a model that isn't outdoors (the
    /// aircraft) the frame is the same byte for byte as in dry weather with no snow.
    #[test]
    fn weather_shows_only_on_a_model_out_in_it() {
        let roof = |metal: f32| {
            let glb = build_synthetic_glb(&format!(
                r#"{{"name": "roof", "doubleSided": true,
                    "pbrMetallicRoughness": {{"baseColorFactor": [0.25, 0.18, 0.12, 1.0], "metallicFactor": {metal}, "roughnessFactor": 0.9}}}}"#
            ));
            Arc::new(GlbAsset::from_slice(&glb).expect("synthetic roof"))
        };
        let (painted, metal) = (roof(0.0), roof(1.0));
        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let [north, _east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;
        let pose = BodyTransform::from_geodetic(lat, lon, 1.0, 0.0, 0.0, 0.0);
        assert!((pose.body_to_ecef * (MODEL_TO_BODY_DMAT3 * DVec3::Y)).dot(up) > 0.99, "model up is up");
        // The triangle stands in the model's x-y plane, facing the model's z, the aircraft's right.
        let middle =
            pose.position_ecef + pose.body_to_ecef * (MODEL_TO_BODY_DMAT3 * DVec3::new(0.33, 0.33, 0.0));
        let right = pose.body_to_ecef * DVec3::Y;
        let inputs = FrameInputs {
            eye_ecef: middle + right * 2.5,
            forward: (-right).as_vec3(),
            up: up.as_vec3(),
            fov_y: 20.0f32.to_radians(),
            sun: (up * 0.8 + north * 0.6).normalize().as_vec3(),
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let (width, height) = (64, 48);
        let frame =
            |asset: &Arc<GlbAsset>, outdoors: bool, snow: Option<f32>, wet: Option<f32>| -> Option<Vec<u8>> {
                let mut capture = Capture::for_test(width, height)?;
                capture.add_reference_ground();
                let view_layout = capture.renderer_mut().view_layout().clone();
                let mut pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, Arc::clone(asset));
                pass.set_outdoors(outdoors);
                pass.controller().set_pose(pose);
                capture.renderer_mut().add_pass(Box::new(pass));
                if let Some(snow) = snow {
                    capture.renderer_mut().set_snow_cover(snow);
                }
                if let Some(wet) = wet {
                    capture.renderer_mut().set_wetness(wet);
                }
                let mut pixels = Vec::new();
                for _ in 0..6 {
                    pixels = capture.frame(&inputs).expect("frame");
                }
                Some(pixels)
            };
        let Some(bare) = frame(&painted, false, None, None) else { return };
        assert_eq!(
            frame(&painted, false, Some(1.0), Some(1.0)).unwrap(),
            bare,
            "the aircraft isn't out in it"
        );
        assert_eq!(frame(&painted, true, Some(0.0), Some(0.0)).unwrap(), bare, "no weather, no change");
        let luma = |p: &[u8]| (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / 3.0;
        let snowed = frame(&painted, true, Some(1.0), None).unwrap();
        // The roof's pixels, as the snow shows them.
        let roof: Vec<bool> =
            bare.chunks(4).zip(snowed.chunks(4)).map(|(a, b)| luma(b) > luma(a) + 30.0).collect();
        let lighter = roof.iter().filter(|&&on| on).count();
        eprintln!("{lighter} of {} pixels whiter under snow", width * height);
        assert!(lighter > (width * height / 20) as usize, "only {lighter} pixels whitened");
        // The roof's mean luma.
        let mean = |pixels: &[u8]| {
            let on = pixels.chunks(4).zip(&roof).filter(|(_, on)| **on);
            on.map(|(p, _)| luma(p)).sum::<f64>() / lighter as f64
        };
        let soaked = frame(&painted, true, None, Some(1.0)).unwrap();
        let (dry, wet) = (mean(&bare), mean(&soaked));
        let (dry_metal, wet_metal) = (
            mean(&frame(&metal, true, None, None).unwrap()),
            mean(&frame(&metal, true, None, Some(1.0)).unwrap()),
        );
        eprintln!("roof luma dry {dry:.1}, wet {wet:.1}; bare metal dry {dry_metal:.1}, wet {wet_metal:.1}");
        assert!(wet < 0.9 * dry, "rain darkens a painted roof: {dry:.1} to {wet:.1}");
        assert!(
            (wet_metal - dry_metal).abs() < 0.5 * (dry - wet),
            "bare metal takes no water in: {dry_metal:.1} to {wet_metal:.1}"
        );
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

        let gpu = match pollster::block_on(Gpu::new(Gpu::instance(), None, true)) {
            Ok(gpu) => gpu,
            Err(error) if vfs_render::NoAdapter::caused(&error) => {
                eprintln!("Skipping runtime aircraft model swap test: {error:#}");
                return;
            }
            Err(error) => panic!("GPU setup failed: {error:#}"),
        };
        if !gpu.runs_capture_checks() {
            eprintln!(
                "Skipping runtime aircraft model GPU swap test on software adapter ({:?})",
                gpu.adapter.get_info().name
            );
            return;
        }

        let view_layout = vfs_render::view_layout(&gpu.device);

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
            output: (1280, 720),
            fov_y: 45.0f32.to_radians(),
            cascades: None,
            dt: 1.0 / 60.0,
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

    fn expected_cockpit_panel_rects() -> std::collections::BTreeMap<String, [f32; 4]> {
        let s = 2048.0f32;
        let entries: [(&str, [f32; 4]); 19] = [
            ("gauge_face_asi", [0.0 / s, 0.0 / s, 480.0 / s, 480.0 / s]),
            ("gauge_face_ai", [480.0 / s, 0.0 / s, 960.0 / s, 480.0 / s]),
            ("gauge_face_alt", [960.0 / s, 0.0 / s, 1440.0 / s, 480.0 / s]),
            ("gauge_face_cdi1", [1440.0 / s, 0.0 / s, 1920.0 / s, 480.0 / s]),
            ("gauge_face_tc", [0.0 / s, 480.0 / s, 480.0 / s, 960.0 / s]),
            ("gauge_face_dg", [480.0 / s, 480.0 / s, 960.0 / s, 960.0 / s]),
            ("gauge_face_vsi", [960.0 / s, 480.0 / s, 1440.0 / s, 960.0 / s]),
            ("gauge_face_tach", [1440.0 / s, 480.0 / s, 1920.0 / s, 960.0 / s]),
            ("gauge_face_clock", [0.0 / s, 960.0 / s, 384.0 / s, 1344.0 / s]),
            ("gauge_face_fuel_qty", [384.0 / s, 960.0 / s, 768.0 / s, 1344.0 / s]),
            ("gauge_face_egt_ff", [768.0 / s, 960.0 / s, 1152.0 / s, 1344.0 / s]),
            ("gauge_face_oil_tp", [1152.0 / s, 960.0 / s, 1536.0 / s, 1344.0 / s]),
            ("gauge_face_vac_amp", [1536.0 / s, 960.0 / s, 1920.0 / s, 1344.0 / s]),
            ("display_face_annunciator", [16.0 / s, 1360.0 / s, 960.0 / s, 1520.0 / s]),
            ("compass_window_quad", [976.0 / s, 1360.0 / s, 1456.0 / s, 1520.0 / s]),
            ("display_face_ap", [16.0 / s, 1536.0 / s, 960.0 / s, 1680.0 / s]),
            ("display_face_xpdr", [976.0 / s, 1536.0 / s, 1616.0 / s, 1680.0 / s]),
            ("display_face_navcom", [16.0 / s, 1696.0 / s, 496.0 / s, 2032.0 / s]),
            ("display_face_gps", [512.0 / s, 1696.0 / s, 1408.0 / s, 2032.0 / s]),
        ];
        entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }

    #[test]
    fn cockpit_glb_instrument_faces_map_to_live_panel_rects_and_omit_baked_atlas() {
        let Some(cockpit_path) = resolve_trainer180_cockpit_glb() else {
            eprintln!("Skipping cockpit GLB panel UV test: trainer180_cockpit.glb not found");
            return;
        };

        let cockpit = GlbAsset::load_from_path(&cockpit_path).expect("parse trainer180_cockpit.glb");

        // The cockpit GLB must not embed a baked 2048x2048 instrument atlas texture;
        // instrument faces sample the live panel atlas bound via ModelController::set_panel.
        for img in &cockpit.images {
            assert!(
                !(img.width >= 2048 && img.height >= 2048),
                "cockpit GLB must not embed a baked 2048x2048 gauge texture, found '{}' ({}x{})",
                img.name,
                img.width,
                img.height
            );
            if img.name.contains("panel_atlas") {
                assert!(
                    img.width <= 32 && img.height <= 32,
                    "expected unbaked placeholder for '{}', got {}x{}",
                    img.name,
                    img.width,
                    img.height
                );
            }
        }

        let rects = expected_cockpit_panel_rects();
        assert_eq!(rects.len(), 19);

        for (face_name, &[u0, v0, u1, v1]) in &rects {
            let expected_mesh_name = format!("{face_name}_mesh");
            let mesh = cockpit
                .meshes
                .iter()
                .find(|m| m.name == *face_name || m.name == expected_mesh_name)
                .unwrap_or_else(|| panic!("missing instrument face mesh for '{face_name}' in cockpit GLB"));
            assert!(!mesh.primitives.is_empty(), "mesh '{}' has no primitives", mesh.name);

            let mut min_u = f32::INFINITY;
            let mut min_v = f32::INFINITY;
            let mut max_u = f32::NEG_INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for prim in &mesh.primitives {
                for v in &prim.vertices {
                    let [u, tv] = v.uv;
                    assert!(
                        u >= u0 - 1e-4 && u <= u1 + 1e-4 && tv >= v0 - 1e-4 && tv <= v1 + 1e-4,
                        "mesh '{}' vertex UV [{u:.6}, {tv:.6}] samples outside assigned rect [{u0:.6}, {v0:.6}, {u1:.6}, {v1:.6}]",
                        mesh.name
                    );
                    min_u = min_u.min(u);
                    min_v = min_v.min(tv);
                    max_u = max_u.max(u);
                    max_v = max_v.max(tv);
                }
            }
            assert!(
                (min_u - u0).abs() < 1e-3
                    && (min_v - v0).abs() < 1e-3
                    && (max_u - u1).abs() < 1e-3
                    && (max_v - v1).abs() < 1e-3,
                "mesh '{}' UV bounds [{min_u:.5}, {min_v:.5}, {max_u:.5}, {max_v:.5}] do not match expected rect [{u0:.5}, {v0:.5}, {u1:.5}, {v1:.5}]",
                mesh.name
            );
        }
    }

    #[test]
    fn live_panel_atlas_binding_and_backlight_render_each_face_strictly_within_its_rect() {
        let rects = expected_cockpit_panel_rects();
        let controller_cpu = ModelController::default();
        assert_eq!(controller_cpu.emission(), Emission::default());
        let mut lit = Emission::dark();
        lit.faces.insert("gauge_face_asi".to_owned(), -5.0);
        lit.faces.insert("display_face_gps".to_owned(), f32::NAN);
        controller_cpu.set_emission(lit);
        assert!(controller_cpu.emission().faces.values().all(|nits| *nits == 0.0));

        let (width, height) = (512, 256);
        let Some(mut capture) = Capture::for_test(width, height) else {
            return;
        };
        if !capture.gpu().runs_capture_checks() {
            eprintln!(
                "Skipping live panel atlas GPU capture test on software adapter ({})",
                capture.adapter()
            );
            return;
        }

        // Build a two-face test GLB facing -X (toward a pilot camera at -X looking +X):
        // - Left quad (`gauge_face_airspeed`) uses raw [0, 1] UVs (tests runtime uv_remap from [0, 1] -> sub-rect).
        // - Right quad (`display_face_gps`) uses pre-baked sub-rect UVs [0.25, 0.828125, 0.6875, 0.9921875]
        //   (tests identity uv_remap + uv_clamp_rect when KHR_texture_transform already mapped UVs).
        // In model coordinates (+X forward, +Y up, +Z right):
        // Camera at x = -2.0 looking toward +X sees +Z on the right and -Z on the left.
        let mut bin = Vec::new();
        let left_positions: [[f32; 3]; 4] =
            [[0.0, -0.35, -0.75], [0.0, -0.35, -0.05], [0.0, 0.35, -0.05], [0.0, 0.35, -0.75]];
        let left_uvs: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        let right_positions: [[f32; 3]; 4] =
            [[0.0, -0.35, 0.05], [0.0, -0.35, 0.75], [0.0, 0.35, 0.75], [0.0, 0.35, 0.05]];
        let gps_rect = rects["display_face_gps"];
        let right_uvs: [[f32; 2]; 4] = [
            [gps_rect[0], gps_rect[3]],
            [gps_rect[2], gps_rect[3]],
            [gps_rect[2], gps_rect[1]],
            [gps_rect[0], gps_rect[1]],
        ];
        let normals: [[f32; 3]; 4] = [[-1.0, 0.0, 0.0]; 4];
        let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];

        let push_f32_3 = |buf: &mut Vec<u8>, arr: &[[f32; 3]; 4]| {
            for v in arr {
                for c in v {
                    buf.extend_from_slice(&c.to_le_bytes());
                }
            }
        };
        let push_f32_2 = |buf: &mut Vec<u8>, arr: &[[f32; 2]; 4]| {
            for v in arr {
                for c in v {
                    buf.extend_from_slice(&c.to_le_bytes());
                }
            }
        };
        push_f32_3(&mut bin, &left_positions); // view 0: 0..48
        push_f32_3(&mut bin, &normals); // view 1: 48..96
        push_f32_2(&mut bin, &left_uvs); // view 2: 96..128
        push_f32_3(&mut bin, &right_positions); // view 3: 128..176
        push_f32_2(&mut bin, &right_uvs); // view 4: 176..208
        for idx in indices {
            bin.extend_from_slice(&idx.to_le_bytes()); // view 5: 208..232
        }

        let json_str = format!(
            r#"{{
                "asset": {{"version": "2.0"}},
                "buffers": [{{"byteLength": {}}}],
                "bufferViews": [
                    {{"buffer": 0, "byteOffset": 0, "byteLength": 48}},
                    {{"buffer": 0, "byteOffset": 48, "byteLength": 48}},
                    {{"buffer": 0, "byteOffset": 96, "byteLength": 32}},
                    {{"buffer": 0, "byteOffset": 128, "byteLength": 48}},
                    {{"buffer": 0, "byteOffset": 176, "byteLength": 32}},
                    {{"buffer": 0, "byteOffset": 208, "byteLength": 24}}
                ],
                "accessors": [
                    {{"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3"}},
                    {{"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3"}},
                    {{"bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2"}},
                    {{"bufferView": 3, "componentType": 5126, "count": 4, "type": "VEC3"}},
                    {{"bufferView": 4, "componentType": 5126, "count": 4, "type": "VEC2"}},
                    {{"bufferView": 5, "componentType": 5125, "count": 6, "type": "SCALAR"}}
                ],
                "materials": [
                    {{"name": "mat_gauge_face_asi", "doubleSided": true, "pbrMetallicRoughness": {{"baseColorFactor": [0.1, 0.1, 0.1, 1.0], "roughnessFactor": 0.4, "metallicFactor": 0.0}}}},
                    {{"name": "mat_display_face_gps", "doubleSided": true, "pbrMetallicRoughness": {{"baseColorFactor": [0.1, 0.1, 0.1, 1.0], "roughnessFactor": 0.4, "metallicFactor": 0.0}}}}
                ],
                "meshes": [
                    {{"name": "gauge_face_asi_mesh", "primitives": [{{"attributes": {{"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}}, "indices": 5, "material": 0}}]}},
                    {{"name": "display_face_gps_mesh", "primitives": [{{"attributes": {{"POSITION": 3, "NORMAL": 1, "TEXCOORD_0": 4}}, "indices": 5, "material": 1}}]}}
                ],
                "nodes": [
                    {{"name": "gauge_face_asi", "mesh": 0}},
                    {{"name": "display_face_gps", "mesh": 1}}
                ],
                "scenes": [{{"nodes": [0, 1]}}],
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

        let asset = Arc::new(GlbAsset::from_slice(&glb).expect("parse synthetic two-face panel GLB"));

        // Create a 2048x2048 Rgba8Unorm live panel atlas texture where:
        // - Everything outside the rects is bright magenta [255, 0, 255, 255] (sentinel for out-of-rect bleed).
        // - `gauge_face_asi` [0..480, 0..480] is mid-green [10, 140, 15, 255].
        // - `display_face_gps` [512..1408, 1696..2032] is cyan-blue [15, 70, 220, 255].
        let atlas_dim = 2048u32;
        let mut atlas_pixels = vec![0u8; (atlas_dim * atlas_dim * 4) as usize];
        for px in atlas_pixels.as_chunks_mut::<4>().0 {
            *px = [255, 0, 255, 255];
        }
        let fill_rect = |buf: &mut [u8], x0: u32, y0: u32, x1: u32, y1: u32, rgba: [u8; 4]| {
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = ((y * atlas_dim + x) * 4) as usize;
                    buf[idx..idx + 4].copy_from_slice(&rgba);
                }
            }
        };
        fill_rect(&mut atlas_pixels, 0, 0, 480, 480, [10, 140, 15, 255]);
        fill_rect(&mut atlas_pixels, 512, 1696, 1408, 2032, [15, 70, 220, 255]);

        let atlas_tex = capture.gpu().device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test live panel atlas"),
            size: wgpu::Extent3d { width: atlas_dim, height: atlas_dim, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        capture.gpu().queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas_pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * atlas_dim),
                rows_per_image: Some(atlas_dim),
            },
            wgpu::Extent3d { width: atlas_dim, height: atlas_dim, depth_or_array_layers: 1 },
        );
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let view_layout = capture.renderer_mut().view_layout().clone();
        let model_pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        let controller = model_pass.controller();
        capture.renderer_mut().add_pass(Box::new(model_pass));

        let lat = 43.6073 * DEG;
        let lon = -110.7377 * DEG;
        let pose = BodyTransform::from_geodetic(lat, lon, 100.0, 0.0, 0.0, 0.0);
        controller.set_pose(pose);
        controller.set_panel(atlas_view, rects);

        let [_north, _east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = (-down).as_vec3();
        let ac_fwd = pose.body_to_ecef * DVec3::X;
        let eye = pose.position_ecef - ac_fwd * 1.65;
        let forward = ac_fwd.as_vec3().normalize();
        let sun = (-ac_fwd.as_vec3() * 0.85 + up * 0.52).normalize();

        let inputs = FrameInputs {
            eye_ecef: eye,
            forward,
            up,
            fov_y: 40.0f32.to_radians(),
            sun,
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let _ = capture.frame(&inputs).expect("warmup panel capture");
        let pixels = capture.frame(&inputs).expect("panel capture");

        let mut left_green_px = 0usize;
        let mut right_blue_px = 0usize;
        let mut magenta_bleed_px = 0usize;
        for y in (height / 5)..(height * 4 / 5) {
            for x in 0..width {
                let idx = ((y * width + x) * 4) as usize;
                let (r, g, b) = (pixels[idx], pixels[idx + 1], pixels[idx + 2]);
                if r > 170 && g < 60 && b > 170 {
                    magenta_bleed_px += 1;
                }
                if x < width / 2 && g > 90 && g > r.saturating_add(45) && g > b.saturating_add(45) {
                    left_green_px += 1;
                }
                if x >= width / 2 && b > 110 && b > r.saturating_add(50) && b > g.saturating_add(25) {
                    right_blue_px += 1;
                }
            }
        }
        assert_eq!(
            magenta_bleed_px, 0,
            "panel faces must never sample magenta texels outside their assigned UV sub-rect"
        );
        assert!(
            left_green_px > 2_000,
            "expected left airspeed gauge face to sample green sub-rect, got {left_green_px} px"
        );
        assert!(
            right_blue_px > 2_000,
            "expected right GPS display face to sample blue sub-rect, got {right_blue_px} px"
        );

        // Verify night-lighting backlight hook increases instrument face luminance under low dusk sun.
        let dusk_sun = (-ac_fwd.as_vec3() * 0.85 + up * 0.12).normalize();
        let dusk_inputs = FrameInputs { sun: dusk_sun, ..inputs };
        controller.set_emission(Emission::dark());
        let _ = capture.frame(&dusk_inputs).expect("dusk warmup off");
        let dusk_off = capture.frame(&dusk_inputs).expect("dusk off");

        let mut backlit = Emission::dark();
        for face in ["gauge_face_asi", "display_face_gps"] {
            backlit.faces.insert(face.to_owned(), 10_000.0);
        }
        controller.set_emission(backlit);
        let _ = capture.frame(&dusk_inputs).expect("dusk warmup on");
        let dusk_on = capture.frame(&dusk_inputs).expect("dusk on");

        let sum_green = |buf: &[u8]| -> u64 {
            let mut acc = 0u64;
            for y in (height / 3)..(height * 2 / 3) {
                for x in (width / 6)..(width * 2 / 5) {
                    let idx = ((y * width + x) * 4) as usize;
                    acc += u64::from(buf[idx + 1]);
                }
            }
            acc
        };
        assert!(
            sum_green(&dusk_on) > sum_green(&dusk_off) + 25_000,
            "expected panel face emission to brighten the faces ({} vs {})",
            sum_green(&dusk_on),
            sum_green(&dusk_off)
        );
    }

    /// Screen-space ambient occlusion on any adapter, software included: open ground keeps its
    /// sky light, and the ground in the crease where an upright panel stands on it loses some.
    /// Each comparison is between two frames of the same adapter, occlusion on and off.
    #[test]
    fn ambient_occlusion_darkens_a_crease_and_leaves_open_ground_alone() {
        let (width, height) = (320, 240);
        let Some(mut capture) = Capture::for_test(width, height) else {
            return;
        };
        capture.add_reference_ground();
        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;
        // The panel faces north (body x), its lower edge on the ellipsoid the ground draws.
        let pose = BodyTransform::from_geodetic(lat, lon, 0.34, 0.0, 0.0, 0.0);
        let base = pose.position_ecef - up * 0.34;
        // From 6 m north of the panel and 2.5 m up, looking at its foot: far enough that the
        // radius cap (8% of the frame height) still spans about 0.6 m there.
        let eye = base + north * 6.0 + up * 2.5;
        let inputs = FrameInputs {
            eye_ecef: eye,
            forward: (base - eye).normalize().as_vec3(),
            up: up.as_vec3(),
            fov_y: 60.0f32.to_radians(),
            // Low in the south-east, so sky light is a large part of the ground's light.
            sun: (-north * 0.7 + east * 0.6 + up * 0.38).normalize().as_vec3(),
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let luminance = |pixels: &[u8], x0: u32, x1: u32, y0: u32, y1: u32| -> f64 {
            let mut sum = 0.0;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y * width + x) * 4) as usize;
                    sum += f64::from(pixels[i]) * 0.2126
                        + f64::from(pixels[i + 1]) * 0.7152
                        + f64::from(pixels[i + 2]) * 0.0722;
                }
            }
            sum / f64::from((x1 - x0) * (y1 - y0))
        };
        let shot = |capture: &mut Capture, on: bool| {
            capture.renderer_mut().set_occlusion(on);
            capture.frame(&inputs).expect("warm-up");
            capture.frame(&inputs).expect("frame")
        };
        // Ground alone: nothing within the radius stands above it.
        let open_on = shot(&mut capture, true);
        let open_off = shot(&mut capture, false);
        let open = |p: &[u8]| luminance(p, 0, width, height / 2, height);
        eprintln!("open ground: {:.2} with occlusion, {:.2} without", open(&open_on), open(&open_off));
        assert!((open(&open_on) - open(&open_off)).abs() < 0.01 * open(&open_off) + 0.5);

        let asset = Arc::new(GlbAsset::from_slice(&panel_quad_glb("wall")).unwrap());
        let view_layout = capture.renderer_mut().view_layout().clone();
        let pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        let controller = pass.controller();
        capture.renderer_mut().add_pass(Box::new(pass));
        controller.set_pose(pose);
        let on = shot(&mut capture, true);
        let off = shot(&mut capture, false);
        if let Some(dir) = std::env::var_os("VFS_OCCLUSION_SHOTS") {
            for (name, pixels) in [("on.png", &on), ("off.png", &off)] {
                let file = File::create(Path::new(&dir).join(name)).unwrap();
                let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
                encoder.set_color(png::ColorType::Rgba);
                encoder.write_header().and_then(|mut w| w.write_image_data(pixels)).unwrap();
            }
        }
        // The panel's foot is the lowest row of the middle column that differs from open ground.
        let (x0, x1) = (width / 2 - 6, width / 2 + 6);
        let foot = (0..height)
            .rev()
            .find(|&y| {
                (luminance(&off, x0, x1, y, y + 1) - luminance(&open_off, x0, x1, y, y + 1)).abs() > 8.0
            })
            .expect("the panel is in view");
        // The ground just in front of it, against open ground in the same rows.
        let (y0, y1) = (foot + 1, (foot + 6).min(height));
        let (crease_on, crease_off) = (luminance(&on, x0, x1, y0, y1), luminance(&off, x0, x1, y0, y1));
        eprintln!("foot at row {foot}; crease {crease_on:.2} with occlusion, {crease_off:.2} without");
        assert!(crease_on < 0.95 * crease_off, "the crease keeps all its sky light");
        assert!(crease_on > 0.4 * crease_off, "the crease went black");
        // Well away from the panel, nothing changes.
        let far = |p: &[u8]| luminance(p, 0, width / 6, height * 5 / 6, height);
        assert!((far(&on) - far(&off)).abs() < 0.5, "occlusion reached ground far from the panel");
    }

    #[test]
    fn the_aircraft_shadows_the_ground_beneath_it_only_when_a_shadow_focus_is_set() {
        let (width, height) = (320, 240);
        let Some(mut capture) = Capture::for_test(width, height) else {
            return;
        };
        if !capture.gpu().runs_capture_checks() {
            eprintln!("Skipping shadow capture on software adapter ({})", capture.adapter());
            return;
        }
        // A 0.7 m quad standing upright, its centre 1 m above the ground, facing south; the sun is
        // low in the south, so the quad's shadow falls on the ground to its north.
        capture.add_reference_ground();
        let asset = Arc::new(GlbAsset::from_slice(&panel_quad_glb("caster")).unwrap());
        let view_layout = capture.renderer_mut().view_layout().clone();
        let pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        let controller = pass.controller();
        capture.renderer_mut().add_pass(Box::new(pass));
        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let pose = BodyTransform::from_geodetic(lat, lon, 1.0, 0.0, 0.0, 0.0);
        controller.set_pose(pose);
        let [north, _east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;
        let sun = (-north * 0.8 + up * 0.6).normalize().as_vec3();
        // Looking straight down at the ground north of the quad, where the shadow lands.
        let ground = pose.position_ecef + north * 1.6 - up * 1.0;
        let inputs = FrameInputs {
            eye_ecef: ground + up * 5.0,
            forward: (-up).as_vec3(),
            up: north.as_vec3(),
            // Narrow, so the middle of the frame lies inside the quad's shadow.
            fov_y: 25.0f32.to_radians(),
            sun,
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let centre = |pixels: &[u8]| -> f64 {
            let mut sum = 0u64;
            for y in (height * 2 / 5)..(height * 3 / 5) {
                for x in (width * 2 / 5)..(width * 3 / 5) {
                    let i = ((y * width + x) * 4) as usize;
                    sum += u64::from(pixels[i]) + u64::from(pixels[i + 1]) + u64::from(pixels[i + 2]);
                }
            }
            sum as f64
        };
        let _ = capture.frame(&inputs).expect("warm-up");
        let unshadowed = centre(&capture.frame(&inputs).expect("no focus"));
        capture
            .renderer_mut()
            .set_shadow_focus(Some(vfs_render::ShadowFocus { center_ecef: pose.position_ecef, radius: 4.0 }));
        let _ = capture.frame(&inputs).expect("warm-up");
        let shadowed = centre(&capture.frame(&inputs).expect("focus"));
        assert!(unshadowed > 0.0, "the ground is lit without a shadow");
        assert!(shadowed < 0.7 * unshadowed, "shadowed {shadowed} vs unshadowed {unshadowed}");
        // The sun below the horizon casts no map, and nothing goes dark that wasn't.
        let night = FrameInputs { sun: (north * 0.8 - up * 0.6).normalize().as_vec3(), ..inputs };
        let _ = capture.frame(&night).expect("night");
    }

    #[test]
    fn temporal_antialiasing_smooths_a_slanted_silhouette() {
        let (width, height) = (240, 160);
        let Some(mut capture) = Capture::for_test(width, height) else {
            return;
        };
        if !capture.gpu().runs_capture_checks() {
            eprintln!("Skipping temporal capture on software adapter ({})", capture.adapter());
            return;
        }
        let asset = Arc::new(GlbAsset::from_slice(&panel_quad_glb("edge")).unwrap());
        let view_layout = capture.renderer_mut().view_layout().clone();
        let pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        let controller = pass.controller();
        capture.renderer_mut().add_pass(Box::new(pass));
        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        // The quad stands 100 m up facing south, rolled so its edges cross pixel rows and columns.
        let pose = BodyTransform::from_geodetic(lat, lon, 100.0, 0.0, 0.0, 12.0 * DEG);
        controller.set_pose(pose);
        let [north, _east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;
        let inputs = FrameInputs {
            eye_ecef: pose.position_ecef - north * 2.0,
            forward: north.as_vec3(),
            up: up.as_vec3(),
            fov_y: 30.0f32.to_radians(),
            sun: (-north * 0.7 + up * 0.7).normalize().as_vec3(),
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        // How abruptly each column crosses the quad's top edge: its largest one-pixel step as a
        // share of the sky-to-quad contrast. An aliased edge steps in one pixel; a resolved one
        // spreads the step over the pixels it partly covers.
        let sharpness = |pixels: &[u8]| -> f64 {
            let luma = |x: u32, y: u32| {
                let i = ((y * width + x) * 4) as usize;
                f64::from(pixels[i]) + f64::from(pixels[i + 1]) + f64::from(pixels[i + 2])
            };
            let columns = (width * 2 / 5)..(width * 3 / 5);
            let count = columns.len() as f64;
            columns
                .map(|x| {
                    let contrast = (luma(x, height / 2) - luma(x, 2)).abs().max(1.0);
                    let step =
                        (2..height / 2).map(|y| (luma(x, y + 1) - luma(x, y)).abs()).fold(0.0, f64::max);
                    step / contrast
                })
                .sum::<f64>()
                / count
        };
        let _ = capture.frame(&inputs).expect("warm-up");
        let one = capture.frame(&inputs).expect("one frame");
        let hard = sharpness(&one);
        capture.renderer_mut().set_temporal(true);
        let mut last = Vec::new();
        for _ in 0..24 {
            last = capture.frame(&inputs).expect("temporal frame");
        }
        let soft = sharpness(&last);
        assert!(hard > 0.6, "one frame steps across the edge in a pixel: {hard}");
        assert!(soft < 0.9 * hard, "edge sharpness {hard} in one frame, {soft} with temporal blending");
    }

    #[test]
    fn temporal_history_follows_a_moving_camera_without_ghosting() {
        let (width, height) = (240, 160);
        let Some(mut capture) = Capture::for_test(width, height) else {
            return;
        };
        if !capture.gpu().runs_capture_checks() {
            eprintln!("Skipping temporal motion capture on software adapter ({})", capture.adapter());
            return;
        }
        let asset = Arc::new(GlbAsset::from_slice(&panel_quad_glb("edge")).unwrap());
        let view_layout = capture.renderer_mut().view_layout().clone();
        let pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        let controller = pass.controller();
        capture.renderer_mut().add_pass(Box::new(pass));
        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let pose = BodyTransform::from_geodetic(lat, lon, 100.0, 0.0, 0.0, 12.0 * DEG);
        controller.set_pose(pose);
        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = -down;
        // The camera slides right about one and a half pixels a frame, turning to keep the quad.
        let at = |i: u32| {
            let eye = pose.position_ecef - north * 2.0 + east * (0.02 * f64::from(i) - 0.3);
            FrameInputs {
                eye_ecef: eye,
                forward: (pose.position_ecef - eye).normalize().as_vec3(),
                up: up.as_vec3(),
                fov_y: 30.0f32.to_radians(),
                sun: (-north * 0.7 + up * 0.7).normalize().as_vec3(),
                exposure: Exposure::Manual(10.0),
                dt: 1.0 / 60.0,
            }
        };
        capture.renderer_mut().set_temporal(true);
        let mut moving = Vec::new();
        for i in 0..30 {
            moving = capture.frame(&at(i)).expect("moving frame");
        }
        // The reference is the same view held still until its history settles, so both sides
        // carry the same anti-aliasing and differ only by how the moving history was carried.
        let mut still = Vec::new();
        for _ in 0..30 {
            still = capture.frame(&at(29)).expect("still frame");
        }
        // Compare along the quad's edges, where a misplaced history would show; elsewhere clipping
        // hides it. Edge pixels are where the still frame changes sharply to a neighbour.
        let luma = |p: &[u8], x: u32, y: u32| {
            let i = ((y * width + x) * 4) as usize;
            f64::from(p[i]) + f64::from(p[i + 1]) + f64::from(p[i + 2])
        };
        let (mut total, mut count) = (0.0, 0u32);
        for y in 1..height - 1 {
            for x in 1..width - 1 {
                let c = luma(&still, x, y);
                let jump = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                    .iter()
                    .map(|&(u, v)| (luma(&still, u, v) - c).abs())
                    .fold(0.0, f64::max);
                if jump > 120.0 {
                    total += (luma(&moving, x, y) - c).abs();
                    count += 1;
                }
            }
        }
        let difference = total / f64::from(count.max(1));
        assert!(count > 100, "the still frame shows the quad's edges");
        assert!(difference < 45.0, "along the edges the moving history differs by {difference}");
    }

    /// One 0.7 m square quad facing -X, named `name`, with raw [0, 1] UVs.
    fn panel_quad_glb(name: &str) -> Vec<u8> {
        let mut bin = Vec::new();
        let positions = [[0.0f32, -0.35, -0.35], [0.0, -0.35, 0.35], [0.0, 0.35, 0.35], [0.0, 0.35, -0.35]];
        let uvs = [[0.0f32, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        for p in positions {
            bin.extend(p.iter().flat_map(|c| c.to_le_bytes()));
        }
        for _ in 0..4 {
            bin.extend([-1.0f32, 0.0, 0.0].iter().flat_map(|c| c.to_le_bytes()));
        }
        for uv in uvs {
            bin.extend(uv.iter().flat_map(|c| c.to_le_bytes()));
        }
        bin.extend([0u32, 1, 2, 0, 2, 3].iter().flat_map(|i| i.to_le_bytes()));
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],
            "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":48}},{{"buffer":0,"byteOffset":48,"byteLength":48}},
              {{"buffer":0,"byteOffset":96,"byteLength":32}},{{"buffer":0,"byteOffset":128,"byteLength":24}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[0,-0.35,-0.35],"max":[0,0.35,0.35]}},
              {{"bufferView":1,"componentType":5126,"count":4,"type":"VEC3"}},
              {{"bufferView":2,"componentType":5126,"count":4,"type":"VEC2"}},
              {{"bufferView":3,"componentType":5125,"count":6,"type":"SCALAR"}}],
            "materials":[{{"name":"mat_{name}","doubleSided":true,"pbrMetallicRoughness":{{"roughnessFactor":0.4,"metallicFactor":0.0}}}}],
            "meshes":[{{"name":"{name}_mesh","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":3,"material":0}}]}}],
            "nodes":[{{"name":"{name}","mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
            bin.len()
        )
        .into_bytes();
        glb_container(json, &bin)
    }

    /// A binary glTF holding `json` and `bin`.
    fn glb_container(mut json: Vec<u8>, bin: &[u8]) -> Vec<u8> {
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        for word in [0x4654_6C67u32, 2, total as u32, json.len() as u32, 0x4E4F_534A] {
            glb.extend_from_slice(&word.to_le_bytes());
        }
        glb.extend_from_slice(&json);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        glb.extend_from_slice(bin);
        glb
    }

    #[test]
    fn the_propeller_disc_spans_its_blades_around_the_spin_axis() {
        // A two-blade strip 1.9 m tip to tip, 0.1 m ahead of the propeller node, under a cowling
        // that is not part of it.
        let bin: Vec<u8> = [
            [0.1f32, -0.95, 0.0],
            [0.1, 0.95, 0.0],
            [0.1, 0.0, 0.05],
            [0.0, 0.0, 0.0],
            [0.0, 3.0, 0.0],
            [0.0, 0.0, 3.0],
        ]
        .iter()
        .flatten()
        .flat_map(|c| c.to_le_bytes())
        .collect();
        let json = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":72}],
            "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":36}],
            "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0.1,-0.95,0],"max":[0.1,0.95,0.05]},
              {"bufferView":1,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[0,3,3]}],
            "materials":[{"name":"paint"}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]},
              {"primitives":[{"attributes":{"POSITION":1},"material":0}]}],
            "nodes":[{"name":"cowling","mesh":1,"children":[1]},{"name":"propeller","translation":[2.0,0.0,0.0],"children":[2]},
              {"name":"blade","mesh":0}],
            "scenes":[{"nodes":[0]}],"scene":0}"#;
        let asset = GlbAsset::from_slice(&glb_container(json.to_vec(), &bin)).unwrap();
        let swept = crate::pass::swept(&asset).expect("a propeller with blades");
        assert_eq!(asset.nodes[swept.node].name, "propeller");
        assert!((swept.radius - 0.95).abs() < 1e-4, "radius {}", swept.radius);
        assert!((swept.centre.dot(swept.axis) - 0.1 * swept.axis.x.signum()).abs() < 0.02, "{swept:?}");
        let no_prop = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":72}],
            "bufferViews":[{"buffer":0,"byteLength":36}],
            "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0.1,-0.95,0],"max":[0.1,0.95,0.05]}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
            "nodes":[{"name":"wing","mesh":0}],"scenes":[{"nodes":[0]}],"scene":0}"#;
        let plain = GlbAsset::from_slice(&glb_container(no_prop.to_vec(), &bin)).unwrap();
        assert_eq!(crate::pass::swept(&plain), None);
    }

    #[test]
    fn the_blurred_disc_replaces_the_blades_but_keeps_the_spinner() {
        // Under the propeller: a two-blade strip 1.9 m tip to tip, and a spinner 0.15 m across
        // the axis. A cowling outside the propeller is neither.
        let bin: Vec<u8> = [
            [0.1f32, -0.95, 0.0],
            [0.1, 0.95, 0.0],
            [0.1, 0.0, 0.05],
            [0.0, 0.0, 0.0],
            [0.0, 3.0, 0.0],
            [0.0, 0.0, 3.0],
            [0.3, 0.0, 0.0],
            [0.0, 0.15, 0.0],
            [0.0, -0.075, 0.13],
        ]
        .iter()
        .flatten()
        .flat_map(|c| c.to_le_bytes())
        .collect();
        let json = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":108}],
            "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":36},
              {"buffer":0,"byteOffset":72,"byteLength":36}],
            "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0.1,-0.95,0],"max":[0.1,0.95,0.05]},
              {"bufferView":1,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[0,3,3]},
              {"bufferView":2,"componentType":5126,"count":3,"type":"VEC3","min":[0,-0.075,0],"max":[0.3,0.15,0.13]}],
            "materials":[{"name":"paint"}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]},
              {"primitives":[{"attributes":{"POSITION":1},"material":0}]},
              {"primitives":[{"attributes":{"POSITION":2},"material":0}]}],
            "nodes":[{"name":"cowling","mesh":1,"children":[1]},{"name":"propeller","translation":[2.0,0.0,0.0],"children":[2,3]},
              {"name":"blade","mesh":0},{"name":"spinner","mesh":2}],
            "scenes":[{"nodes":[0]}],"scene":0}"#;
        let asset = GlbAsset::from_slice(&glb_container(json.to_vec(), &bin)).unwrap();
        let swept = crate::pass::swept(&asset).expect("a propeller with blades");
        assert!((swept.radius - 0.95).abs() < 1e-4, "the spinner does not set the radius: {}", swept.radius);
        let blades = crate::pass::blade_nodes(&asset, &swept);
        let named = |name: &str| asset.nodes.iter().position(|n| n.name == name).unwrap();
        assert!(blades[named("blade")], "the blade blurs into the disc");
        assert!(!blades[named("spinner")], "the spinner stays drawn under a full blur");
        assert!(!blades[named("cowling")] && !blades[named("propeller")]);
    }

    /// A lamp's lens is found where it is drawn: the middle of its meshes' bounds after every
    /// ancestor's transform, across all nodes with the prefix.
    #[test]
    fn a_named_part_is_centred_where_it_is_drawn() {
        let quad = |name, parent, translation, x| Quad {
            name,
            parent,
            translation,
            x,
            half: [0.1, 0.2],
            colour: [1.0; 4],
            blend: false,
        };
        let asset = GlbAsset::from_slice(&quads_glb(&[
            quad("wing", None, [0.5, 1.0, -2.0], 0.0),
            quad("light_landing_left", Some(0), [0.25, 0.0, 0.0], 0.3),
            quad("light_landing_lens", Some(0), [0.25, 0.0, 0.0], 0.5),
        ]))
        .unwrap();
        // x from the two quads' planes, 0.3 and 0.5, after 0.5 + 0.25; y and z from the wing.
        let centre = asset.centre_of("light_landing").unwrap();
        assert!((centre - glam::Vec3::new(1.15, 1.0, -2.0)).length() < 1e-6, "{centre}");
        assert!((asset.centre_of("wing").unwrap() - glam::Vec3::new(0.5, 1.0, -2.0)).length() < 1e-6);
        assert_eq!(asset.centre_of("light_taxi"), None);
    }

    /// The controller's lens centres follow the asset it shows, through a swap and its cache.
    #[test]
    fn a_lens_centre_follows_the_shown_asset_through_a_swap() {
        let quad = |x| Quad {
            name: "light_landing_left",
            parent: None,
            translation: [0.0, 0.5, -1.7],
            x,
            half: [0.1, 0.1],
            colour: [1.0; 4],
            blend: false,
        };
        let asset = |x| std::sync::Arc::new(GlbAsset::from_slice(&quads_glb(&[quad(x)])).unwrap());
        let controller = ModelController::default();
        assert_eq!(controller.centre_of("light_landing"), None, "nothing shown yet");
        controller.show_asset(asset(1.0));
        assert_eq!(controller.centre_of("light_landing"), Some(glam::Vec3::new(1.0, 0.5, -1.7)));
        // Asked again, from the cache.
        assert_eq!(controller.centre_of("light_landing"), Some(glam::Vec3::new(1.0, 0.5, -1.7)));
        controller.show_asset(asset(2.0));
        assert_eq!(controller.centre_of("light_landing"), Some(glam::Vec3::new(2.0, 0.5, -1.7)));
    }

    #[test]
    fn glass_blends_farthest_first_whatever_the_asset_order() {
        let near = glam::Vec3::new(0.0, 0.2, -1.5);
        let far = glam::Vec3::new(0.1, 0.0, -4.0);
        let side = glam::Vec3::new(2.5, 0.0, -2.0);
        // Indices 0..3 stand for draws; their order in the asset differs, their distances don't.
        assert_eq!(crate::pass::back_to_front([(0, near), (1, far), (2, side)]), vec![1, 2, 0]);
        assert_eq!(crate::pass::back_to_front([(0, far), (1, near), (2, side)]), vec![0, 2, 1]);
        // Equal distances fall back to the asset order, so the result never flickers.
        assert_eq!(crate::pass::back_to_front([(4, near), (3, -near)]), vec![3, 4]);
    }

    /// A part for [`quads_glb`]: a rectangle facing +x at `x`, `half` wide (y) and tall (z), with
    /// its own material. `parent` indexes an earlier part, or `None` for a root.
    struct Quad {
        name: &'static str,
        parent: Option<usize>,
        translation: [f32; 3],
        x: f32,
        half: [f32; 2],
        colour: [f32; 4],
        blend: bool,
    }

    /// A binary glTF of `parts`, in the order given.
    fn quads_glb(parts: &[Quad]) -> Vec<u8> {
        let mut bin = Vec::new();
        let (mut views, mut accessors, mut meshes, mut materials, mut nodes) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (i, q) in parts.iter().enumerate() {
            let [w, h] = q.half;
            let positions = [[q.x, -w, -h], [q.x, w, -h], [q.x, w, h], [q.x, -w, h]];
            let chunks: [Vec<u8>; 4] = [
                positions.iter().flatten().flat_map(|c| c.to_le_bytes()).collect(),
                [[1.0f32, 0.0, 0.0]; 4].iter().flatten().flat_map(|c| c.to_le_bytes()).collect(),
                [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
                    .iter()
                    .flatten()
                    .flat_map(|c| c.to_le_bytes())
                    .collect(),
                [0u32, 1, 2, 0, 2, 3].iter().flat_map(|c| c.to_le_bytes()).collect(),
            ];
            for chunk in &chunks {
                views.push(format!(
                    r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
                    bin.len(),
                    chunk.len()
                ));
                bin.extend_from_slice(chunk);
            }
            let v = 4 * i;
            accessors.push(format!(
                r#"{{"bufferView":{v},"componentType":5126,"count":4,"type":"VEC3","min":[{x},{nw},{nh}],"max":[{x},{w},{h}]}},
                   {{"bufferView":{},"componentType":5126,"count":4,"type":"VEC3"}},
                   {{"bufferView":{},"componentType":5126,"count":4,"type":"VEC2"}},
                   {{"bufferView":{},"componentType":5125,"count":6,"type":"SCALAR"}}"#,
                v + 1,
                v + 2,
                v + 3,
                x = q.x,
                nw = -w,
                nh = -h,
            ));
            meshes.push(format!(
                r#"{{"name":"{}_mesh","primitives":[{{"attributes":{{"POSITION":{v},"NORMAL":{},"TEXCOORD_0":{}}},"indices":{},"material":{i}}}]}}"#,
                q.name,
                v + 1,
                v + 2,
                v + 3
            ));
            let [r, g, b, a] = q.colour;
            materials.push(format!(
                r#"{{"name":"{}_mat","doubleSided":true,"alphaMode":"{}","pbrMetallicRoughness":{{"baseColorFactor":[{r},{g},{b},{a}],"roughnessFactor":0.5,"metallicFactor":0.0}}}}"#,
                q.name,
                if q.blend { "BLEND" } else { "OPAQUE" }
            ));
            let children: Vec<String> = parts
                .iter()
                .enumerate()
                .filter(|(_, c)| c.parent == Some(i))
                .map(|(j, _)| j.to_string())
                .collect();
            let [tx, ty, tz] = q.translation;
            nodes.push(format!(
                r#"{{"name":"{}","mesh":{i},"translation":[{tx},{ty},{tz}],"children":[{}]}}"#,
                q.name,
                children.join(",")
            ));
        }
        let roots: Vec<String> = parts
            .iter()
            .enumerate()
            .filter(|(_, q)| q.parent.is_none())
            .map(|(i, _)| i.to_string())
            .collect();
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}],
              "materials":[{}],"meshes":[{}],"nodes":[{}],"scenes":[{{"nodes":[{}]}}],"scene":0}}"#,
            bin.len(),
            views.join(","),
            accessors.join(","),
            materials.join(","),
            meshes.join(","),
            nodes.join(","),
            roots.join(",")
        )
        .into_bytes();
        glb_container(json, &bin)
    }

    /// The middle pixel of `asset` seen face-on from `distance` metres ahead of its +x side,
    /// after `setup` adjusts the model. Runs on any adapter, software included: it compares
    /// pixels with each other, never with hardware-specific values.
    fn middle_pixel(
        asset: Vec<u8>,
        distance: f64,
        setup: impl Fn(&crate::ModelController),
    ) -> Option<[u8; 3]> {
        let (width, height) = (96, 96);
        let mut capture = Capture::for_test(width, height)?;
        let asset = Arc::new(GlbAsset::from_slice(&asset).unwrap());
        let view_layout = capture.renderer_mut().view_layout().clone();
        let pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        let controller = pass.controller();
        capture.renderer_mut().add_pass(Box::new(pass));
        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let pose = BodyTransform::from_geodetic(lat, lon, 300.0, 0.0, 0.0, 0.0);
        controller.set_pose(pose);
        setup(&controller);
        let [_, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = (-down).as_vec3();
        let forward = pose.body_to_ecef * DVec3::X;
        let inputs = FrameInputs {
            eye_ecef: pose.position_ecef + forward * distance,
            forward: (-forward).as_vec3(),
            up,
            fov_y: 30.0f32.to_radians(),
            sun: (forward.as_vec3() * 0.6 + up * 0.8).normalize(),
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        capture.frame(&inputs).unwrap();
        let pixels = capture.frame(&inputs).unwrap();
        let i = (((height / 2) * width + width / 2) * 4) as usize;
        Some([pixels[i], pixels[i + 1], pixels[i + 2]])
    }

    #[test]
    fn a_fully_blurred_propeller_still_shows_its_opaque_spinner() {
        let part = |name, parent, translation, x, half, colour| Quad {
            name,
            parent,
            translation,
            x,
            half,
            colour,
            blend: false,
        };
        let aircraft = |spinner: bool| {
            let mut parts = vec![
                part("cowling", None, [0.0; 3], -1.0, [0.6, 0.6], [0.2, 0.2, 0.2, 1.0]),
                part("propeller", Some(0), [2.0, 0.0, 0.0], 0.0, [0.01, 0.01], [0.2, 0.2, 0.2, 1.0]),
                part("blade", Some(1), [0.0; 3], 0.1, [0.95, 0.04], [0.05, 0.05, 0.05, 1.0]),
            ];
            if spinner {
                parts.push(part("spinner", Some(1), [0.0; 3], 0.2, [0.12, 0.12], [0.9, 0.05, 0.05, 1.0]));
            }
            quads_glb(&parts)
        };
        let blurred = |c: &crate::ModelController| c.set_propeller_blur(1.0);
        let Some(stopped) = middle_pixel(aircraft(true), 4.0, |_| {}) else {
            eprintln!("Skipping spinner capture: no GPU adapter");
            return;
        };
        let spinning = middle_pixel(aircraft(true), 4.0, blurred).unwrap();
        let without = middle_pixel(aircraft(false), 4.0, blurred).unwrap();
        eprintln!("stopped {stopped:?}, spinning {spinning:?}, no spinner {without:?}");
        assert!(stopped[0] > 2 * u8::max(stopped[1], stopped[2]).max(8), "the spinner is red: {stopped:?}");
        let off = |a: [u8; 3], b: [u8; 3]| (0..3).map(|c| a[c].abs_diff(b[c]) as u32).sum::<u32>();
        assert!(off(stopped, spinning) <= 6, "the spinner disappears under the blur: {spinning:?}");
        assert!(off(spinning, without) > 60, "no spinner looks the same as one: {without:?}");
    }

    #[test]
    fn overlapping_glass_looks_the_same_in_either_asset_order() {
        let pane = |name, x, colour| Quad {
            name,
            parent: None,
            translation: [0.0; 3],
            x,
            half: [0.4, 0.4],
            colour,
            blend: true,
        };
        let backdrop = Quad {
            name: "backdrop",
            parent: None,
            translation: [0.0; 3],
            x: -1.0,
            half: [1.5, 1.5],
            colour: [0.8, 0.8, 0.8, 1.0],
            blend: false,
        };
        let near = || pane("near", 0.5, [0.1, 0.9, 0.2, 0.9]);
        let far = || pane("far", 0.0, [0.9, 0.1, 0.6, 0.9]);
        let backdrop2 = || Quad { ..backdrop };
        let Some(near_first) = middle_pixel(quads_glb(&[backdrop2(), near(), far()]), 3.0, |_| {}) else {
            eprintln!("Skipping glass order capture: no GPU adapter");
            return;
        };
        let far_first = middle_pixel(quads_glb(&[backdrop2(), far(), near()]), 3.0, |_| {}).unwrap();
        let bare = middle_pixel(quads_glb(&[backdrop2()]), 3.0, |_| {}).unwrap();
        eprintln!("near first {near_first:?}, far first {far_first:?}, no glass {bare:?}");
        assert_eq!(near_first, far_first, "the panes blend in asset order");
        assert_ne!(near_first, bare, "the panes show");
    }

    #[test]
    fn a_primitive_of_disconnected_panes_regroups_into_one_run_per_pane() {
        let vertex = |x: f32, y: f32, z: f32| crate::glb::ModelVertex {
            position: [x, y, z],
            normal: [1.0, 0.0, 0.0],
            uv: [0.0, 0.0],
            tangent: [0.0, 1.0, 0.0, 1.0],
        };
        // Two quads 0.5 m apart along x. The far quad repeats its shared corners with their own
        // vertices, as split normals or uvs would, and its triangles interleave with the near one's.
        let vertices = vec![
            vertex(0.5, -1.0, -1.0),
            vertex(0.5, 1.0, -1.0),
            vertex(0.5, 1.0, 1.0),
            vertex(0.5, -1.0, 1.0),
            vertex(0.0, -1.0, -1.0),
            vertex(0.0, 1.0, -1.0),
            vertex(0.0, 1.0, 1.0),
            vertex(0.0, 1.0, 1.0),
            vertex(0.0, -1.0, 1.0),
            vertex(0.0, -1.0, -1.0),
        ];
        let indices = vec![4, 5, 6, 0, 1, 2, 7, 8, 9, 0, 2, 3];
        let (regrouped, panes) = crate::pass::panes(&vertices, &indices);
        assert_eq!(panes.len(), 2, "{panes:?}");
        assert_eq!(regrouped, vec![4, 5, 6, 7, 8, 9, 0, 1, 2, 0, 2, 3]);
        assert_eq!(panes[0].indices, 0..6);
        assert_eq!(panes[1].indices, 6..12);
        assert_eq!(panes[0].centre, glam::Vec3::ZERO);
        assert_eq!(panes[1].centre, glam::Vec3::new(0.5, 0.0, 0.0));
        // Malformed lists stay whole rather than losing triangles.
        let (kept, one) = crate::pass::panes(&vertices, &[0, 1, 2, 3]);
        assert_eq!((kept, one.len()), (vec![0, 1, 2, 3], 1));
    }

    /// One mesh primitive holding two square panes 0.5 m apart under one blend material, the
    /// near one (x = 0.5) listed first or last.
    fn two_pane_glb(near_first: bool) -> Vec<u8> {
        let quad =
            |x: f32, half: f32| [[x, -half, -half], [x, half, -half], [x, half, half], [x, -half, half]];
        let mut positions: Vec<[f32; 3]> = quad(0.5, 0.3).to_vec();
        positions.extend(quad(0.0, 0.5));
        let mut indices: Vec<u32> = vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];
        if !near_first {
            indices.rotate_left(6);
        }
        let mut bin: Vec<u8> = positions.iter().flatten().flat_map(|c| c.to_le_bytes()).collect();
        // The near pane's normals lean far from the view, so its Fresnel reflection and coverage
        // differ from the face-on far pane's and the blend order shows.
        let mut normals = [[1.0f32, 0.0, 0.0]; 8];
        normals[..4].fill([0.2, 0.98, 0.0]);
        bin.extend(normals.iter().flatten().flat_map(|c| c.to_le_bytes()));
        bin.extend([[0.0f32, 0.0]; 8].iter().flatten().flat_map(|c| c.to_le_bytes()));
        bin.extend(indices.iter().flat_map(|i| i.to_le_bytes()));
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],
            "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":96}},{{"buffer":0,"byteOffset":96,"byteLength":96}},
              {{"buffer":0,"byteOffset":192,"byteLength":64}},{{"buffer":0,"byteOffset":256,"byteLength":48}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":8,"type":"VEC3","min":[0,-0.5,-0.5],"max":[0.5,0.5,0.5]}},
              {{"bufferView":1,"componentType":5126,"count":8,"type":"VEC3"}},
              {{"bufferView":2,"componentType":5126,"count":8,"type":"VEC2"}},
              {{"bufferView":3,"componentType":5125,"count":12,"type":"SCALAR"}}],
            "materials":[{{"name":"canopy","doubleSided":true,"alphaMode":"BLEND","pbrMetallicRoughness":{{"baseColorFactor":[0.2,0.9,0.3,0.9]}}}}],
            "meshes":[{{"name":"canopy_mesh","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":3,"material":0}}]}}],
            "nodes":[{{"name":"canopy","mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
            bin.len()
        )
        .into_bytes();
        glb_container(json, &bin)
    }

    #[test]
    fn panes_of_one_glass_primitive_blend_farthest_first_whatever_their_index_order() {
        let Some(near_first) = middle_pixel(two_pane_glb(true), 3.0, |_| {}) else {
            eprintln!("Skipping canopy pane capture: no GPU adapter");
            return;
        };
        let far_first = middle_pixel(two_pane_glb(false), 3.0, |_| {}).unwrap();
        eprintln!("near panes first {near_first:?}, far first {far_first:?}");
        assert_eq!(near_first, far_first, "the panes of one primitive blend in index order");
    }

    /// Red/blue split backdrop with a 50-degree sloped windshield quad in front of it, authored
    /// without relying on UVs (exact outward normal `(0.64, 0.77, 0)`).
    fn windshield_rain_scene() -> Vec<u8> {
        // Build the two opaque backdrop halves via `quads_glb` plus a sloped windshield mesh.
        let mut bin = Vec::new();
        let (mut views, mut accessors, mut meshes, mut materials, mut nodes) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());

        let mut push_quad = |name: &str,
                             positions: [[f32; 3]; 4],
                             normal: [f32; 3],
                             colour: [f32; 4],
                             blend: bool| {
            let i = meshes.len();
            let v = 4 * i;
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for p in positions {
                for a in 0..3 {
                    min[a] = min[a].min(p[a]);
                    max[a] = max[a].max(p[a]);
                }
            }
            let chunks: [Vec<u8>; 4] = [
                positions.iter().flatten().flat_map(|c| c.to_le_bytes()).collect(),
                [normal; 4].iter().flatten().flat_map(|c| c.to_le_bytes()).collect(),
                [[0.0f32, 0.0]; 4].iter().flatten().flat_map(|c| c.to_le_bytes()).collect(),
                [0u32, 1, 2, 0, 2, 3].iter().flat_map(|c| c.to_le_bytes()).collect(),
            ];
            for chunk in &chunks {
                views.push(format!(
                    r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
                    bin.len(),
                    chunk.len()
                ));
                bin.extend_from_slice(chunk);
            }
            accessors.push(format!(
                r#"{{"bufferView":{v},"componentType":5126,"count":4,"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},
                   {{"bufferView":{},"componentType":5126,"count":4,"type":"VEC3"}},
                   {{"bufferView":{},"componentType":5126,"count":4,"type":"VEC2"}},
                   {{"bufferView":{},"componentType":5125,"count":6,"type":"SCALAR"}}"#,
                min[0],
                min[1],
                min[2],
                max[0],
                max[1],
                max[2],
                v + 1,
                v + 2,
                v + 3,
            ));
            meshes.push(format!(
                r#"{{"name":"{name}_mesh","primitives":[{{"attributes":{{"POSITION":{v},"NORMAL":{},"TEXCOORD_0":{}}},"indices":{},"material":{i}}}]}}"#,
                v + 1,
                v + 2,
                v + 3
            ));
            let [r, g, b, a] = colour;
            materials.push(format!(
                r#"{{"name":"{name}_mat","doubleSided":true,"alphaMode":"{}","pbrMetallicRoughness":{{"baseColorFactor":[{r},{g},{b},{a}],"roughnessFactor":0.5,"metallicFactor":0.0}}}}"#,
                if blend { "BLEND" } else { "OPAQUE" }
            ));
            nodes.push(format!(r#"{{"name":"{name}","mesh":{i}}}"#));
        };

        // Alternating vertical red/blue stripes behind the windshield: every sliding bead across
        // the whole glass refracts high-contrast edges, and backdrop contrast is invariant in Y.
        let stripe_w = 0.08f32;
        for s in 0..16 {
            let z0 = -0.64 + s as f32 * stripe_w;
            let z1 = z0 + stripe_w;
            let colour = if s % 2 == 0 { [0.95, 0.06, 0.06, 1.0] } else { [0.06, 0.14, 0.95, 1.0] };
            push_quad(
                &format!("stripe_{s}"),
                [[-0.8, -0.8, z0], [-0.8, 0.8, z0], [-0.8, 0.8, z1], [-0.8, -0.8, z1]],
                [1.0, 0.0, 0.0],
                colour,
                false,
            );
        }
        // Sloped ~50 deg back from bottom (+0.30, -0.35) to top (-0.30, +0.35): outward normal (0.76, 0.65, 0).
        let n = Vec3::new(0.76, 0.65, 0.0).normalize();
        push_quad(
            "windshield",
            [[0.30, -0.35, -0.55], [-0.30, 0.35, -0.55], [-0.30, 0.35, 0.55], [0.30, -0.35, 0.55]],
            n.to_array(),
            [0.52, 0.66, 0.72, 0.26],
            true,
        );
        let root_ids: Vec<String> = (0..nodes.len()).map(|i| i.to_string()).collect();
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}],
              "materials":[{}],"meshes":[{}],"nodes":[{}],"scenes":[{{"nodes":[{}]}}],"scene":0}}"#,
            bin.len(),
            views.join(","),
            accessors.join(","),
            materials.join(","),
            meshes.join(","),
            nodes.join(","),
            root_ids.join(","),
        )
        .into_bytes();
        glb_container(json, &bin)
    }

    fn render_windshield_rain_frames(
        width: u32,
        height: u32,
        rain_intensity: f32,
        windshield: crate::WindshieldRain,
        visibility: Visibility,
        steps: usize,
        dt: f32,
    ) -> Option<Vec<Vec<u8>>> {
        let mut capture = Capture::for_test(width, height)?;
        capture.renderer_mut().set_temporal(false);
        capture.renderer_mut().set_rain(rain_intensity);
        let asset = Arc::new(GlbAsset::from_slice(&windshield_rain_scene()).unwrap());
        let view_layout = capture.renderer_mut().view_layout().clone();
        let pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        let controller = pass.controller();
        capture.renderer_mut().add_pass(Box::new(pass));
        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let pose = BodyTransform::from_geodetic(lat, lon, 300.0, 0.0, 0.0, 0.0);
        controller.set_pose(pose);
        controller.set_visibility(visibility);
        controller.set_windshield_rain(windshield);
        let [_, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = (-down).as_vec3();
        let forward = pose.body_to_ecef * DVec3::X;
        let inputs = FrameInputs {
            eye_ecef: pose.position_ecef + forward * 1.15,
            forward: (-forward).as_vec3(),
            up,
            fov_y: 30.0f32.to_radians(),
            sun: (forward.as_vec3() * 0.6 + up * 0.8).normalize(),
            exposure: Exposure::Manual(10.0),
            dt,
        };
        let mut frames = Vec::with_capacity(steps);
        for _ in 0..steps {
            frames.push(capture.frame(&inputs).unwrap());
        }
        Some(frames)
    }

    /// From the seat (`drops_only`), a dry windshield's scratches catch the sun ahead: looking
    /// through the pane towards a sun 24 degrees up, the frame is brighter than with the glass
    /// hidden in part of it, most near the sun; with the sun behind the eye it is the same byte for
    /// byte (as `windshield_rain_refracts_background_and_respects_dry_and_opt_in` checks).
    #[test]
    fn windshield_scratches_catch_the_sun_ahead() {
        let (w, h) = (160, 120);
        let frame = |glass: bool| -> Option<Vec<u8>> {
            let mut capture = Capture::for_test(w, h)?;
            capture.renderer_mut().set_temporal(false);
            let asset = Arc::new(GlbAsset::from_slice(&windshield_rain_scene()).unwrap());
            let view_layout = capture.renderer_mut().view_layout().clone();
            let pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
            let controller = pass.controller();
            capture.renderer_mut().add_pass(Box::new(pass));
            let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
            let pose = BodyTransform::from_geodetic(lat, lon, 300.0, 0.0, 0.0, 0.0);
            controller.set_pose(pose);
            controller.set_visibility(Visibility { glass, ..Visibility::default() });
            controller.set_windshield_rain(crate::WindshieldRain {
                enabled: true,
                drops_only: true,
                airspeed_mps: 0.0,
                slipstream_mps: 0.0,
            });
            let [_, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
            let up = (-down).as_vec3();
            let forward = pose.body_to_ecef * DVec3::X;
            // Looking aft through the pane, the sun ahead of the eye and a little to its side.
            let ahead = (-forward).as_vec3();
            let inputs = FrameInputs {
                eye_ecef: pose.position_ecef + forward * 1.15,
                forward: ahead,
                up,
                fov_y: 30.0f32.to_radians(),
                sun: (ahead * 0.9 + up * 0.4).normalize(),
                exposure: Exposure::Manual(10.0),
                dt: 1.0 / 60.0,
            };
            let mut pixels = Vec::new();
            for _ in 0..2 {
                pixels = capture.frame(&inputs).unwrap();
            }
            Some(pixels)
        };
        let Some(hidden) = frame(false) else { return };
        let scratched = frame(true).unwrap();
        let luma = |p: &[u8]| (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / 3.0;
        let brighter: Vec<usize> = hidden
            .chunks(4)
            .zip(scratched.chunks(4))
            .enumerate()
            .filter(|(_, (a, b))| luma(b) > luma(a) + 2.0)
            .map(|(i, _)| i)
            .collect();
        let darker =
            hidden.chunks(4).zip(scratched.chunks(4)).filter(|(a, b)| luma(b) + 0.5 < luma(a)).count();
        eprintln!("{} of {} pixels brighter, {darker} darker", brighter.len(), w * h);
        assert!(brighter.len() > 40, "the scratches catch the sun: {} pixels", brighter.len());
        assert!(brighter.len() < (w * h / 3) as usize, "only where scratches line up: {}", brighter.len());
        assert_eq!(darker, 0, "scratches only add light");
    }

    #[test]
    fn windshield_rain_refracts_background_and_respects_dry_and_opt_in() {
        let (w, h) = (160, 120);
        let vis_on = Visibility::default();
        let vis_no_glass = Visibility { glass: false, ..Visibility::default() };
        let enabled_parked = crate::WindshieldRain {
            enabled: true,
            drops_only: false,
            airspeed_mps: 0.0,
            slipstream_mps: 0.0,
        };
        let drops_only_parked = crate::WindshieldRain { drops_only: true, ..enabled_parked };

        let Some(dry_disabled) = render_windshield_rain_frames(
            w,
            h,
            0.0,
            crate::WindshieldRain::default(),
            vis_on.clone(),
            2,
            1.0 / 60.0,
        ) else {
            eprintln!("Skipping windshield rain capture: no GPU adapter");
            return;
        };
        let dry_enabled =
            render_windshield_rain_frames(w, h, 0.0, enabled_parked, vis_on.clone(), 2, 1.0 / 60.0).unwrap();
        assert_eq!(
            dry_disabled[1], dry_enabled[1],
            "dry windshield with rain enabled must match dry glass byte for byte"
        );

        // From inside the cockpit (`drops_only`), a dry windshield must add nothing: byte-for-byte
        // identical to hiding the exterior glass entirely.
        let dry_no_glass = render_windshield_rain_frames(
            w,
            h,
            0.0,
            crate::WindshieldRain::default(),
            vis_no_glass.clone(),
            2,
            1.0 / 60.0,
        )
        .unwrap();
        let dry_drops_only =
            render_windshield_rain_frames(w, h, 0.0, drops_only_parked, vis_on.clone(), 2, 1.0 / 60.0)
                .unwrap();
        assert_eq!(
            dry_no_glass[1], dry_drops_only[1],
            "drops_only dry cockpit glass must match hidden glass byte for byte"
        );

        // With rain active, `drops_only` still renders refracted raindrops over the backdrop while
        // `enabled: false` (cockpit lenses / airport kit) stays untouched.
        let wet_no_glass = render_windshield_rain_frames(
            w,
            h,
            0.85,
            crate::WindshieldRain::default(),
            vis_no_glass,
            2,
            1.0 / 60.0,
        )
        .unwrap();
        let wet_drops_only =
            render_windshield_rain_frames(w, h, 0.85, drops_only_parked, vis_on, 2, 1.0 / 60.0).unwrap();

        let mut changed = 0usize;
        let mut refracted = 0usize;
        for y in 16..(h as usize - 16) {
            for x in 16..(w as usize - 16) {
                let i = (y * w as usize + x) * 4;
                let dr = wet_drops_only[1][i].abs_diff(wet_no_glass[1][i]) as u32;
                let dg = wet_drops_only[1][i + 1].abs_diff(wet_no_glass[1][i + 1]) as u32;
                let db = wet_drops_only[1][i + 2].abs_diff(wet_no_glass[1][i + 2]) as u32;
                if dr + dg + db >= 20 {
                    changed += 1;
                }
                // Refracting across red/blue stripe edges swings R and B strongly in opposite ways.
                if dr + db >= 50 && dr.abs_diff(db) >= 15 {
                    refracted += 1;
                }
            }
        }
        let region_px = (w as usize - 32) * (h as usize - 32);
        eprintln!("windshield rain changed {changed}/{region_px} px, refracted {refracted} px");
        assert!(
            changed * 33 >= region_px,
            "expected at least 3% of windshield pixels affected by heavy rain, got {changed}/{region_px}"
        );
        assert!(
            refracted >= 150,
            "expected raindrops across stripes to refract opposite colours, got {refracted}"
        );
    }

    /// Once falling rain stops (`set_rain(0.0)`), a drying windshield (`set_surface_rain(Some(w))`)
    /// keeps refracting a fresh lit frame while smoothly shedding beads, then returns to
    /// byte-for-byte dry identity once `w == 0.0`.
    #[test]
    fn windshield_rain_fades_smoothly_while_drying_with_fresh_refraction() {
        let (w, h) = (160, 120);
        let Some(mut capture) = Capture::for_test(w, h) else {
            eprintln!("Skipping windshield drying capture: no GPU adapter");
            return;
        };
        capture.renderer_mut().set_temporal(false);
        let asset = Arc::new(GlbAsset::from_slice(&windshield_rain_scene()).unwrap());
        let view_layout = capture.renderer_mut().view_layout().clone();
        let pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        let controller = pass.controller();
        capture.renderer_mut().add_pass(Box::new(pass));

        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let pose = BodyTransform::from_geodetic(lat, lon, 300.0, 0.0, 0.0, 0.0);
        controller.set_pose(pose);
        let [_, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = (-down).as_vec3();
        let forward = pose.body_to_ecef * DVec3::X;
        let look = (-forward).as_vec3();
        let inputs = FrameInputs {
            eye_ecef: pose.position_ecef + forward * 1.15,
            forward: look,
            up,
            fov_y: 30.0f32.to_radians(),
            sun: (forward.as_vec3() * 0.55 + up * 0.83).normalize(),
            exposure: Exposure::Manual(10.0),
            dt: 1.0 / 60.0,
        };
        let ws =
            crate::WindshieldRain { enabled: true, drops_only: true, airspeed_mps: 0.0, slipstream_mps: 0.0 };
        controller.set_windshield_rain(ws);

        // Baseline dry frame with glass hidden.
        controller.set_visibility(Visibility { glass: false, ..Visibility::default() });
        capture.renderer_mut().set_rain(0.0);
        capture.renderer_mut().set_surface_rain(Some(0.0));
        let dry_hidden = capture.frame(&inputs).unwrap();

        // Render the drying state (`rain == 0.0`, `surface_rain == 0.30`, `drying == 1.0`) BEFORE
        // any falling rain has ever run, proving `forward_lit` is freshly copied from
        // `surface_rain > 0` alone and drying ramps apply while drying.
        controller.set_visibility(Visibility::default());
        capture.renderer_mut().set_rain(0.0);
        capture.renderer_mut().set_surface_rain(Some(0.30));
        controller.set_windshield_drying(1.0);
        let drying = capture.frame(&inputs).unwrap();

        // Heavy rain with no history: default surface_rain (None) and freshly stepped wetness
        // (instant wetting, drying == 0.0) must match byte for byte.
        let still = FrameInputs { dt: 0.0, ..inputs };
        capture.renderer_mut().set_rain(0.85);
        capture.renderer_mut().set_surface_rain(None);
        controller.set_windshield_drying(0.0);
        let heavy_default = capture.frame(&still).unwrap();
        let mut wetness = crate::WindshieldWetness::default();
        let instant = wetness.step(0.85, 0.0, 0.0, 0.0);
        capture.renderer_mut().set_surface_rain(Some(instant));
        controller.set_windshield_drying(wetness.drying(0.85));
        let heavy = capture.frame(&still).unwrap();
        assert_eq!(heavy, heavy_default, "instant wetting with no history must match default rain frame");

        // Finished drying: exact byte-for-byte dry identity.
        capture.renderer_mut().set_rain(0.0);
        capture.renderer_mut().set_surface_rain(Some(0.0));
        controller.set_windshield_drying(0.0);
        let dried = capture.frame(&inputs).unwrap();
        assert_eq!(dried, dry_hidden, "fully dried windshield must match hidden glass byte for byte");

        let count_diff = |frame: &[u8]| -> (usize, usize) {
            let (mut changed, mut refracted) = (0usize, 0usize);
            for y in 16..(h as usize - 16) {
                for x in 16..(w as usize - 16) {
                    let i = (y * w as usize + x) * 4;
                    let dr = frame[i].abs_diff(dry_hidden[i]) as u32;
                    let dg = frame[i + 1].abs_diff(dry_hidden[i + 1]) as u32;
                    let db = frame[i + 2].abs_diff(dry_hidden[i + 2]) as u32;
                    if dr + dg + db >= 20 {
                        changed += 1;
                    }
                    if dr + db >= 50 && dr.abs_diff(db) >= 15 {
                        refracted += 1;
                    }
                }
            }
            (changed, refracted)
        };
        let (heavy_px, heavy_ref) = count_diff(&heavy);
        let (drying_px, drying_ref) = count_diff(&drying);
        eprintln!(
            "windshield drying: heavy {heavy_px} px ({heavy_ref} refracted) -> drying {drying_px} px ({drying_ref} refracted) -> dried 0 px"
        );
        assert!(drying_px >= 60, "drying windshield should still show beads, got {drying_px}");
        assert!(drying_ref >= 30, "drying beads should still refract fresh lit frame, got {drying_ref}");
        assert!(
            drying_px < heavy_px,
            "drying windshield ({drying_px}) should show fewer beads than heavy rain ({heavy_px})"
        );
    }

    #[test]
    fn windshield_rain_flows_down_when_parked_and_up_in_cruise() {
        let (w, h) = (160, 120);
        let vis_on = Visibility::default();
        let vis_no_glass = Visibility { glass: false, ..Visibility::default() };
        let parked =
            crate::WindshieldRain { enabled: true, drops_only: true, airspeed_mps: 0.0, slipstream_mps: 0.0 };
        let cruise = crate::WindshieldRain {
            enabled: true,
            drops_only: true,
            airspeed_mps: 48.0,
            slipstream_mps: 14.0,
        };
        let Some(base_parked) = render_windshield_rain_frames(
            w,
            h,
            0.85,
            crate::WindshieldRain::default(),
            vis_no_glass.clone(),
            4,
            0.12,
        ) else {
            eprintln!("Skipping windshield rain motion capture: no GPU adapter");
            return;
        };
        let wet_parked = render_windshield_rain_frames(w, h, 0.85, parked, vis_on.clone(), 4, 0.12).unwrap();
        let base_cruise = render_windshield_rain_frames(
            w,
            h,
            0.85,
            crate::WindshieldRain::default(),
            vis_no_glass,
            4,
            0.02,
        )
        .unwrap();
        let wet_cruise = render_windshield_rain_frames(w, h, 0.85, cruise, vis_on, 4, 0.02).unwrap();

        // Compute per-pixel rain-only intensity delta (wet - dry glass) and find the vertical
        // row shift dy in [-14, +14] that maximizes correlation between frames[1] and frames[3].
        let best_dy = |wet: &[Vec<u8>], base: &[Vec<u8>]| -> i32 {
            let delta = |frame: &[u8], bg: &[u8]| -> Vec<f32> {
                (0..(w * h) as usize)
                    .map(|p| {
                        let i = p * 4;
                        frame[i].abs_diff(bg[i]) as f32
                            + frame[i + 1].abs_diff(bg[i + 1]) as f32
                            + frame[i + 2].abs_diff(bg[i + 2]) as f32
                    })
                    .collect()
            };
            let a = delta(&wet[1], &base[1]);
            let b = delta(&wet[3], &base[3]);
            let mut best = (0i32, f32::NEG_INFINITY);
            for dy in -14i32..=14 {
                let mut score = 0.0f32;
                for y in 20..(h as i32 - 20) {
                    let y2 = y + dy;
                    for x in 20..(w as i32 - 20) {
                        score += a[(y * w as i32 + x) as usize] * b[(y2 * w as i32 + x) as usize];
                    }
                }
                if score > best.1 {
                    best = (dy, score);
                }
            }
            best.0
        };

        let dy_parked = best_dy(&wet_parked, &base_parked);
        let dy_cruise = best_dy(&wet_cruise, &base_cruise);
        eprintln!("windshield rain vertical shift: parked dy={dy_parked} px, cruise dy={dy_cruise} px");
        assert!(dy_parked > 0, "parked raindrops should trickle downward (dy > 0), got {dy_parked}");
        assert!(dy_cruise < 0, "cruise raindrops should sweep upward (dy < 0), got {dy_cruise}");
    }

    #[test]
    fn pane_rain_velocity_follows_gravity_when_parked_and_airflow_in_cruise() {
        let parked =
            crate::WindshieldRain { enabled: true, drops_only: true, airspeed_mps: 0.0, slipstream_mps: 0.0 };
        let cruise = crate::WindshieldRain {
            enabled: true,
            drops_only: true,
            airspeed_mps: 45.0,
            slipstream_mps: 12.0,
        };
        let world_vel = |pane: &crate::pass::Pane, rain: crate::WindshieldRain| {
            let [v1, v2] = pane.rain_velocity(rain);
            pane.e1 * v1 + pane.e2 * v2
        };

        // Sloped front windshield: parked slides down-forward (+X, -Y); cruise sweeps up-aft (-X, +Y).
        let windshield = crate::pass::Pane::from_bounds(0..3, Vec3::ZERO, Vec3::new(0.64, 0.77, 0.0));
        let w_parked = world_vel(&windshield, parked);
        let w_cruise = world_vel(&windshield, cruise);
        assert!(w_parked.y < -0.05 && w_parked.x > 0.05, "parked windshield: {w_parked:?}");
        assert!(w_cruise.y > 0.3 && w_cruise.x < -0.3, "cruise windshield: {w_cruise:?}");
        assert!(w_parked.z.abs() < 1e-5 && w_cruise.z.abs() < 1e-5);

        // Left and right side windows: parked slides straight down (-Y); cruise sweeps predominantly aft (-X).
        for z_sign in [-1.0f32, 1.0] {
            let side = crate::pass::Pane::from_bounds(0..3, Vec3::ZERO, Vec3::new(0.0, 0.30, 0.95 * z_sign));
            let s_parked = world_vel(&side, parked);
            let s_cruise = world_vel(&side, cruise);
            assert!(s_parked.x.abs() < 1e-4 && s_parked.y < -0.15, "parked side ({z_sign}): {s_parked:?}");
            assert!(
                s_cruise.x < -1.0 && s_cruise.x.abs() > 5.0 * s_cruise.y.abs(),
                "cruise side ({z_sign}): {s_cruise:?}"
            );
        }
    }

    /// Renders left-seat cockpit captures on the restored `trainer180_exterior.glb` +
    /// `trainer180_cockpit.glb` (`dry`, `rain_parked_day`, `rain_cruise_day`, `rain_side_cruise`,
    /// `rain_night`) and verifies that dry `drops_only` matches hidden exterior glass byte for byte.
    #[test]
    #[ignore = "writes left-seat windshield rain look-review PNGs from VFS_ASSETS_OUT"]
    fn capture_trainer180_cockpit_windshield_rain() {
        let Some(ext_path) = resolve_trainer180_glb() else {
            eprintln!("Skipping cockpit windshield rain capture: trainer180_exterior.glb not found");
            return;
        };
        let cockpit_path = ext_path.with_file_name("trainer180_cockpit.glb");
        if !cockpit_path.is_file() {
            eprintln!("Skipping cockpit windshield rain capture: trainer180_cockpit.glb not found");
            return;
        }
        let ext_asset = Arc::new(GlbAsset::load_from_path(&ext_path).unwrap());
        let cockpit_asset = Arc::new(GlbAsset::load_from_path(&cockpit_path).unwrap());

        let (width, height) = (1280, 720);
        let Some(mut capture) = Capture::for_test(width, height) else {
            eprintln!("Skipping cockpit windshield rain capture: no GPU adapter");
            return;
        };
        capture.renderer_mut().set_temporal(false);
        let view_layout = capture.renderer_mut().view_layout().clone();
        let ext_pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, ext_asset);
        let ext_ctrl = ext_pass.controller();
        let cockpit_pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, cockpit_asset);
        let cockpit_ctrl = cockpit_pass.controller();
        capture.renderer_mut().add_pass(Box::new(ext_pass));
        capture.renderer_mut().add_pass(Box::new(cockpit_pass));

        let (lat, lon) = (42.3656 * DEG, -71.0096 * DEG);
        let pose = BodyTransform::from_geodetic(lat, lon, 120.0, 0.7, 0.0, 0.0);
        ext_ctrl.set_pose(pose);
        cockpit_ctrl.set_pose(pose);
        let hidden_cabin: Vec<String> =
            ["cabin_", "seat_", "yoke", "fuselage_lining", "fuselage_skin"].map(str::to_owned).to_vec();
        let vis_inside = Visibility { hidden_prefixes: hidden_cabin.clone(), ..Visibility::default() };
        let vis_no_glass =
            Visibility { glass: false, hidden_prefixes: hidden_cabin, ..Visibility::default() };
        cockpit_ctrl.set_visibility(Visibility::default());

        let eye_model = DVec3::new(0.02, 0.56, -0.27);
        let eye_ecef = pose.position_ecef + pose.body_to_ecef * (MODEL_TO_BODY_DMAT3 * eye_model);
        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up_world = (-down).as_vec3();

        let make_inputs = |yaw_rad: f64, pitch_rad: f64, night: bool, dt: f32| {
            let (sy, cy) = yaw_rad.sin_cos();
            let (sp, cp) = pitch_rad.sin_cos();
            let fwd_body = DVec3::new(cp * cy, cp * sy, -sp);
            let right_body = DVec3::new(-sy, cy, 0.0);
            let up_body = right_body.cross(fwd_body);
            let sun = if night {
                (east * 0.9 - up_world.as_dvec3() * 0.07 + north * 0.43).normalize().as_vec3()
            } else {
                (east * 0.55 + north * 0.25 + up_world.as_dvec3() * 0.65).normalize().as_vec3()
            };
            FrameInputs {
                eye_ecef,
                forward: (pose.body_to_ecef * fwd_body).as_vec3(),
                up: (pose.body_to_ecef * up_body).as_vec3(),
                fov_y: 50.0f32.to_radians(),
                sun,
                exposure: Exposure::Manual(if night { 3.5 } else { 12.5 }),
                dt,
            }
        };

        let out_dir = resolve_model_captures_dir().join("windshield-rain");
        let render_shot = |capture: &mut Capture,
                           rain: f32,
                           ws: crate::WindshieldRain,
                           vis: Visibility,
                           yaw: f64,
                           pitch: f64,
                           night: bool,
                           steps: usize| {
            capture.renderer_mut().set_rain(rain);
            ext_ctrl.set_visibility(vis);
            ext_ctrl.set_windshield_rain(ws);
            let inputs = make_inputs(yaw, pitch, night, 1.0 / 30.0);
            let mut pixels = Vec::new();
            for _ in 0..steps {
                pixels = capture.frame(&inputs).unwrap();
            }
            pixels
        };

        // 1. Dry left-seat view. Where no scratch is lit, drops_only exterior glass MUST match
        // hidden exterior glass byte-for-byte: checked at night. By day this shot's sun is ahead
        // and up, so the windshield's scratches catch it (`windshield_scratches`) and the dry
        // frame differs where they are lit; that one is written for the look only.
        let dry_drops =
            crate::WindshieldRain { enabled: true, drops_only: true, airspeed_mps: 0.0, slipstream_mps: 0.0 };
        let night_hidden = render_shot(
            &mut capture,
            0.0,
            crate::WindshieldRain::default(),
            vis_no_glass,
            0.0,
            -0.06,
            true,
            2,
        );
        let night_drops_only =
            render_shot(&mut capture, 0.0, dry_drops, vis_inside.clone(), 0.0, -0.06, true, 2);
        assert_eq!(
            night_hidden, night_drops_only,
            "dry cockpit drops_only with no scratch lit must match hidden glass byte for byte"
        );
        let dry_drops_only =
            render_shot(&mut capture, 0.0, dry_drops, vis_inside.clone(), 0.0, -0.06, false, 2);
        write_rgba_png(&out_dir.join("cockpit_dry_day.png"), width, height, &dry_drops_only);

        // 2. Heavy rain, parked (0 kt, idle).
        let parked_day = render_shot(
            &mut capture,
            0.85,
            crate::WindshieldRain { enabled: true, drops_only: true, airspeed_mps: 0.0, slipstream_mps: 0.0 },
            vis_inside.clone(),
            0.0,
            -0.06,
            false,
            10,
        );
        write_rgba_png(&out_dir.join("cockpit_rain_parked_day.png"), width, height, &parked_day);

        // 3. Heavy rain, cruise (87 kt = 45 m/s + 12 m/s prop wash).
        let cruise_day = render_shot(
            &mut capture,
            0.85,
            crate::WindshieldRain {
                enabled: true,
                drops_only: true,
                airspeed_mps: 45.0,
                slipstream_mps: 12.0,
            },
            vis_inside.clone(),
            0.0,
            -0.06,
            false,
            10,
        );
        write_rgba_png(&out_dir.join("cockpit_rain_cruise_day.png"), width, height, &cruise_day);

        // 4. Heavy rain, cruise looking out the left side window (-65 deg yaw).
        let side_cruise = render_shot(
            &mut capture,
            0.85,
            crate::WindshieldRain {
                enabled: true,
                drops_only: true,
                airspeed_mps: 45.0,
                slipstream_mps: 12.0,
            },
            vis_inside.clone(),
            -1.15,
            -0.04,
            false,
            10,
        );
        write_rgba_png(&out_dir.join("cockpit_rain_side_cruise.png"), width, height, &side_cruise);

        // 5. Heavy rain at night/dusk, cruise.
        let rain_night = render_shot(
            &mut capture,
            0.85,
            crate::WindshieldRain {
                enabled: true,
                drops_only: true,
                airspeed_mps: 45.0,
                slipstream_mps: 12.0,
            },
            vis_inside,
            0.0,
            -0.06,
            true,
            10,
        );
        write_rgba_png(&out_dir.join("cockpit_rain_night.png"), width, height, &rain_night);
        eprintln!("Wrote windshield rain cockpit captures to {}", out_dir.display());
    }

    #[test]
    #[ignore = "writes clear-day exterior three-quarter look-review PNG from VFS_ASSETS_OUT"]
    fn capture_trainer180_exterior_three_quarter_clear_day() {
        let Some(ext_path) = resolve_trainer180_glb() else {
            eprintln!("Skipping exterior three-quarter capture: trainer180_exterior.glb not found");
            return;
        };
        let ext_asset = Arc::new(GlbAsset::load_from_path(&ext_path).unwrap());
        let (width, height) = (1280, 720);
        let Some(mut capture) = Capture::for_test(width, height) else {
            eprintln!("Skipping exterior three-quarter capture: no GPU adapter");
            return;
        };
        capture.add_reference_ground();
        capture.renderer_mut().set_temporal(false);
        let view_layout = capture.renderer_mut().view_layout().clone();
        let ext_pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, ext_asset);
        let ext_ctrl = ext_pass.controller();
        capture.renderer_mut().add_pass(Box::new(ext_pass));

        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let pose = BodyTransform::from_geodetic(lat, lon, 1.35, 195.0 * DEG, 4.2 * DEG, 0.0);
        ext_ctrl.set_pose(pose);
        ext_ctrl.set_visibility(Visibility::default());
        capture
            .renderer_mut()
            .set_shadow_focus(Some(vfs_render::ShadowFocus { center_ecef: pose.position_ecef, radius: 8.0 }));

        let [_north, _east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up_d = -down;
        let up = up_d.as_vec3();
        let ac_fwd = pose.body_to_ecef * DVec3::X;
        let ac_right = pose.body_to_ecef * DVec3::Y;
        let sun = (ac_fwd.as_vec3() * 0.45 + ac_right.as_vec3() * 0.58 + up * 0.68).normalize();
        let target_ecef = pose.position_ecef + ac_fwd * -0.35 + up_d * 0.15;
        let eye_front = pose.position_ecef + ac_fwd * 5.6 + ac_right * 4.8 + up_d * 1.45;
        let inputs = FrameInputs {
            eye_ecef: eye_front,
            forward: (target_ecef - eye_front).as_vec3().normalize(),
            up,
            fov_y: 38.0f32.to_radians(),
            sun,
            exposure: Exposure::Manual(12.5),
            dt: 1.0 / 60.0,
        };
        let mut pixels = Vec::new();
        for _ in 0..3 {
            pixels = capture.frame(&inputs).unwrap();
        }
        let out_path =
            resolve_model_captures_dir().join("apillar-after-kbos-rain/exterior-three-quarter-clear-day.png");
        write_rgba_png(&out_path, width, height, &pixels);
        eprintln!("Wrote clear-day exterior three-quarter capture to {}", out_path.display());
    }

    #[test]
    fn visibility_hides_named_parts_with_everything_under_them_and_glass() {
        // One triangle drawn by four nodes: a panel with a knob under it, a wing and a glass window.
        let bin: Vec<u8> = [[0.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .iter()
            .flatten()
            .flat_map(|c| c.to_le_bytes())
            .collect();
        let json = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":36}],
            "bufferViews":[{"buffer":0,"byteLength":36}],
            "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[0,1,1]}],
            "materials":[{"name":"paint"},{"name":"glass","alphaMode":"BLEND"}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]},
              {"primitives":[{"attributes":{"POSITION":0},"material":1}]}],
            "nodes":[{"name":"cabin_panel","mesh":0,"children":[1]},{"name":"knob_trim","mesh":0},
              {"name":"wing","mesh":0},{"name":"window","mesh":1}],
            "scenes":[{"nodes":[0,2,3]}],"scene":0}"#;
        let asset = GlbAsset::from_slice(&glb_container(json.to_vec(), &bin)).unwrap();
        let shown = |visibility: &Visibility| {
            crate::pass::shown_draws(&asset, [(0, 0), (1, 0), (2, 0), (3, 1)], visibility)
        };
        assert_eq!(shown(&Visibility::default()), [true; 4]);
        let from_inside =
            Visibility { glass: false, hidden_prefixes: vec!["cabin_".into()], ..Visibility::default() };
        assert_eq!(shown(&from_inside), [false, false, true, false]);
        let knobs = Visibility { hidden_prefixes: vec!["knob".into()], ..Visibility::default() };
        assert_eq!(shown(&knobs), [true, false, true, true]);

        let controller = ModelController::default();
        assert_eq!(controller.visibility(), Visibility::default());
        controller.set_visibility(from_inside.clone());
        assert_eq!(controller.visibility(), from_inside);
    }

    #[test]
    fn a_minified_panel_never_samples_its_neighbour_at_any_mip_level() {
        let (width, height) = (512, 256);
        let Some(mut capture) = Capture::for_test(width, height) else {
            return;
        };
        if !capture.gpu().runs_capture_checks() {
            eprintln!("Skipping panel mip edge capture on software adapter ({})", capture.adapter());
            return;
        }
        let asset = Arc::new(GlbAsset::from_slice(&panel_quad_glb("gauge_face_asi")).unwrap());
        // The face's rect is the left half of a 256 px atlas; its edge lies on a texel boundary at
        // every level, as the cockpit atlas's edges do.
        let rects = std::collections::BTreeMap::from([("gauge_face_asi".to_owned(), [0.0, 0.0, 0.5, 1.0])]);

        // Two atlases with all five levels filled: the face's half is green in both, the other half
        // green in one and magenta in the other. A pixel that differs between them sampled the other half.
        const SIZE: u32 = 256;
        const LEVELS: u32 = 5;
        let atlas = |outside: [u8; 4]| {
            let gpu = capture.gpu();
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("panel mip edge atlas"),
                size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
                mip_level_count: LEVELS,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            for level in 0..LEVELS {
                let size = SIZE >> level;
                let pixels: Vec<u8> = (0..size * size)
                    .flat_map(|i| if i % size < size / 2 { [20, 160, 30, 255] } else { outside })
                    .collect();
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: level,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4 * size),
                        rows_per_image: Some(size),
                    },
                    wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
                );
            }
            texture.create_view(&wgpu::TextureViewDescriptor::default())
        };
        let plain = atlas([20, 160, 30, 255]);
        let marked = atlas([255, 0, 255, 255]);

        let view_layout = capture.renderer_mut().view_layout().clone();
        let model_pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        let controller = model_pass.controller();
        capture.renderer_mut().add_pass(Box::new(model_pass));
        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let pose = BodyTransform::from_geodetic(lat, lon, 100.0, 0.0, 0.0, 0.0);
        controller.set_pose(pose);
        let [_, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = (-down).as_vec3();
        let forward = pose.body_to_ecef * DVec3::X;

        // The 128-texel-wide face spans about 150 px at 1.6 m, so these distances step the
        // sampled level from 0 through 4 and past it.
        for distance in [1.6, 3.2, 6.4, 12.8, 25.6, 51.2] {
            let inputs = FrameInputs {
                eye_ecef: pose.position_ecef - forward * distance,
                forward: forward.as_vec3(),
                up,
                fov_y: 40.0f32.to_radians(),
                sun: (-forward.as_vec3() * 0.85 + up * 0.52).normalize(),
                exposure: Exposure::Manual(10.0),
                dt: 1.0 / 60.0,
            };
            let mut frames = Vec::new();
            for view in [&plain, &marked] {
                controller.set_panel(view.clone(), rects.clone());
                capture.frame(&inputs).unwrap();
                frames.push(capture.frame(&inputs).unwrap());
            }
            let face = frames[0]
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[1] > p[0].saturating_add(40) && p[1] > p[2].saturating_add(40))
                .count();
            assert!(face > 0, "the face drew no pixels at {distance} m");
            let bled = frames[0]
                .as_chunks::<4>()
                .0
                .iter()
                .zip(frames[1].as_chunks::<4>().0)
                .filter(|(a, b)| a[..3] != b[..3])
                .count();
            assert_eq!(
                bled, 0,
                "at {distance} m ({face} face px) the face sampled its neighbour in {bled} px"
            );
        }
    }

    #[test]
    fn emissive_texture_parses_and_modulates_emitted_radiance() {
        // Two-half 4x2 PNG: left two columns red (255, 0, 0), right two columns black (0, 0, 0).
        let mut png_bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_bytes, 4, 2);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("png header");
            let mut px = Vec::with_capacity(4 * 2 * 4);
            for _y in 0..2 {
                for x in 0..4 {
                    if x < 2 {
                        px.extend_from_slice(&[255, 0, 0, 255]);
                    } else {
                        px.extend_from_slice(&[0, 0, 0, 255]);
                    }
                }
            }
            writer.write_image_data(&px).expect("png pixels");
        }

        // Quad facing -X (towards an eye at -X looking +X): Y up, Z right.
        let positions: [[f32; 3]; 4] =
            [[0.0, -0.5, -0.5], [0.0, -0.5, 0.5], [0.0, 0.5, 0.5], [0.0, 0.5, -0.5]];
        let normals: [[f32; 3]; 4] = [[-1.0, 0.0, 0.0]; 4];
        let uvs: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];

        let mut bin = Vec::new();
        for p in positions {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let norm_off = bin.len();
        for n in normals {
            for c in n {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let uv_off = bin.len();
        for uv in uvs {
            for c in uv {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let idx_off = bin.len();
        for i in indices {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let png_off = bin.len();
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
                    {{"buffer": 0, "byteOffset": 0, "byteLength": 48}},
                    {{"buffer": 0, "byteOffset": {norm_off}, "byteLength": 48}},
                    {{"buffer": 0, "byteOffset": {uv_off}, "byteLength": 32}},
                    {{"buffer": 0, "byteOffset": {idx_off}, "byteLength": 24}},
                    {{"buffer": 0, "byteOffset": {png_off}, "byteLength": {png_len}}}
                ],
                "accessors": [
                    {{"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3"}},
                    {{"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3"}},
                    {{"bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2"}},
                    {{"bufferView": 3, "componentType": 5125, "count": 6, "type": "SCALAR"}}
                ],
                "images": [{{"name": "sign", "bufferView": 4, "mimeType": "image/png"}}],
                "textures": [{{"source": 0}}],
                "materials": [{{
                    "name": "mat_sign",
                    "emissiveFactor": [0.85, 0.85, 0.85],
                    "emissiveTexture": {{"index": 0}},
                    "pbrMetallicRoughness": {{
                        "baseColorTexture": {{"index": 0}},
                        "metallicFactor": 0.0,
                        "roughnessFactor": 0.5
                    }}
                }}],
                "meshes": [{{
                    "name": "sign_quad",
                    "primitives": [{{
                        "attributes": {{"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}},
                        "indices": 3,
                        "material": 0
                    }}]
                }}],
                "nodes": [{{"name": "sign_face", "mesh": 0}}],
                "scenes": [{{"nodes": [0]}}],
                "scene": 0
            }}"#,
            bin.len()
        );
        let mut json_bytes = json_str.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        for w in [0x4654_6C67u32, 2, total as u32, json_bytes.len() as u32, 0x4E4F_534Au32] {
            glb.extend_from_slice(&w.to_le_bytes());
        }
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);

        let asset = Arc::new(GlbAsset::from_slice(&glb).expect("parse emissiveTexture GLB"));
        assert_eq!(asset.materials[0].base_color_image, Some(0));
        assert_eq!(asset.materials[0].emissive_image, Some(0));

        let Some(mut capture) = Capture::for_test(64, 64) else {
            return;
        };
        let view_layout = capture.renderer_mut().view_layout().clone();
        let model_pass = AircraftModelPass::from_asset(capture.gpu(), &view_layout, asset);
        let controller = model_pass.controller();
        let mut emission = Emission::dark();
        emission.lamps.insert("sign_face".to_owned(), 200.0);
        controller.set_emission(emission);
        capture.renderer_mut().add_pass(Box::new(model_pass));

        let (lat, lon) = (43.6073 * DEG, -110.7377 * DEG);
        let pose = BodyTransform::from_geodetic(lat, lon, 100.0, 0.0, 0.0, 0.0);
        controller.set_pose(pose);
        let [_, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let up = (-down).as_vec3();
        let forward = pose.body_to_ecef * DVec3::X;

        // Night sun (below horizon) and dark-adapted exposure so only emissive radiance lights the sign.
        let inputs = FrameInputs {
            eye_ecef: pose.position_ecef - forward * 1.5,
            forward: forward.as_vec3(),
            up,
            fov_y: 45.0f32.to_radians(),
            sun: -up,
            exposure: Exposure::Manual(0.18 * 8192.0),
            dt: 1.0 / 60.0,
        };
        let _ = capture.frame(&inputs).expect("warm-up");
        let pixels = capture.frame(&inputs).expect("emissive frame");
        let px = |x: u32, y: u32| {
            let i = ((y * 64 + x) * 4) as usize;
            (pixels[i], pixels[i + 1], pixels[i + 2])
        };
        let left = px(24, 32);
        let right = px(40, 32);
        assert!(
            left.0 > 120 && left.0 > left.1.saturating_add(60) && left.0 > left.2.saturating_add(60),
            "left half of emissive sign should glow red, got {left:?}"
        );
        assert!(
            right.0 < 20 && right.1 < 20 && right.2 < 20,
            "right half of emissive sign should remain dark, got {right:?}"
        );
    }
}
