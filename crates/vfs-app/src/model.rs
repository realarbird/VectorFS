//! The drawn aircraft model, and the empty stand-in that keeps glTF import available without one.

use std::path::PathBuf;
use std::sync::Arc;

use vfs_model::{AircraftModelPass, GlbAsset};
use vfs_render::Gpu;

/// The exterior model `assets-src` builds: `VFS_ASSETS_OUT/trainer180/trainer180_exterior.glb`.
pub fn exterior() -> Option<PathBuf> {
    let path =
        PathBuf::from(std::env::var_os("VFS_ASSETS_OUT")?).join("trainer180").join("trainer180_exterior.glb");
    path.exists().then_some(path)
}

/// The aircraft model pass for `path`. When there is no path or the model does not load, an empty
/// model stands in, so a GLB can still be imported from the developer overlay. The reason comes
/// back with it, to show there.
pub fn pass(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    path: Option<PathBuf>,
) -> (AircraftModelPass, Option<String>) {
    let reason = match path {
        Some(path) => match AircraftModelPass::load_from_path(gpu, layout, &path) {
            Ok(pass) => return (pass, None),
            Err(error) => format!("{} did not load: {error}", path.display()),
        },
        None => "no exterior is built. Build it with assets-src and set VFS_ASSETS_OUT".to_owned(),
    };
    log::warn!("aircraft model: {reason}");
    (AircraftModelPass::from_asset(gpu, layout, empty()), Some(reason))
}

/// A glTF asset with nothing in it.
fn empty() -> Arc<GlbAsset> {
    let asset = GlbAsset::from_slice(&glb(br#"{"asset":{"version":"2.0"}}"#, &[]));
    Arc::new(asset.unwrap_or_else(|error| panic!("an empty glTF must parse: {error}")))
}

/// A binary glTF container holding `json` and, when it is not empty, `bin`.
fn glb(json: &[u8], bin: &[u8]) -> Vec<u8> {
    const MAGIC: u32 = 0x4654_6C67;
    const JSON: u32 = 0x4E4F_534A;
    const BIN: u32 = 0x004E_4942;
    let json_len = json.len().next_multiple_of(4);
    let bin_len = bin.len().next_multiple_of(4);
    let mut total = 12 + 8 + json_len;
    if !bin.is_empty() {
        total += 8 + bin_len;
    }
    let mut out = Vec::with_capacity(total);
    for word in [MAGIC, 2, total as u32, json_len as u32, JSON] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(json);
    out.resize(12 + 8 + json_len, b' ');
    if !bin.is_empty() {
        out.extend_from_slice(&(bin_len as u32).to_le_bytes());
        out.extend_from_slice(&BIN.to_le_bytes());
        out.extend_from_slice(bin);
        out.resize(total, 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use vfs_core::geodesy::{ned_basis, to_ecef};
    use vfs_core::math::DEG;
    use vfs_model::ModelStatus;
    use vfs_render::glam::DVec3;
    use vfs_render::{Capture, Exposure, FrameInputs};

    /// One triangle with normals and indices.
    fn triangle() -> Vec<u8> {
        let mut bin = Vec::new();
        for value in
            [0.0_f32, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0]
        {
            bin.extend_from_slice(&value.to_le_bytes());
        }
        for index in [0_u32, 1, 2] {
            bin.extend_from_slice(&index.to_le_bytes());
        }
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],
            "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":36}},
                {{"buffer":0,"byteOffset":72,"byteLength":12}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[0,1,1]}},
                {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
                {{"bufferView":2,"componentType":5125,"count":3,"type":"SCALAR"}}],
            "meshes":[{{"name":"triangle","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"indices":2}}]}}],
            "nodes":[{{"name":"triangle","mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
            bin.len()
        );
        glb(json.as_bytes(), &bin)
    }

    #[test]
    fn a_glb_imports_when_the_built_exterior_is_missing_or_does_not_load() {
        let dir = std::env::temp_dir().join(format!("vfs-app-model-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let broken = dir.join("broken.glb");
        let imported = dir.join("triangle.glb");
        std::fs::write(&broken, b"not a binary glTF").unwrap();
        std::fs::write(&imported, triangle()).unwrap();

        for start in [None, Some(broken.clone())] {
            let Ok(mut capture) = Capture::new(64, 64) else {
                eprintln!("Skipping model import test: no GPU adapter");
                break;
            };
            if capture.gpu().is_software_adapter() {
                eprintln!("Skipping model import test on software adapter ({})", capture.adapter());
                break;
            }
            let mut made = None;
            capture.add_pass_with(|gpu, layout| {
                let (pass, reason) = pass(gpu, layout, start.clone());
                made = Some((pass.controller(), reason));
                Box::new(pass)
            });
            let (controller, reason) = made.unwrap();
            let reason = reason.expect("a missing or broken exterior is reported");
            assert!(
                reason.contains(if start.is_some() { "did not load" } else { "no exterior" }),
                "{reason}"
            );
            assert_eq!(controller.status(), ModelStatus::Idle);

            controller.load(imported.clone());
            let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
            let [north, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
            let inputs = FrameInputs {
                eye_ecef: DVec3::from(to_ecef(lat, lon, 2_000.0)),
                forward: north.as_vec3(),
                up: (-down).as_vec3(),
                fov_y: 60.0 * DEG as f32,
                sun: (-down).as_vec3(),
                exposure: Exposure::Manual(10.0),
                dt: 1.0 / 60.0,
            };
            // The file decodes on a worker; each frame's prepare uploads whatever it has finished.
            let deadline = Instant::now() + Duration::from_secs(20);
            while !matches!(controller.status(), ModelStatus::Ready { .. } | ModelStatus::Failed(_)) {
                assert!(Instant::now() < deadline, "import never finished: {:?}", controller.status());
                capture.frame(&inputs).unwrap();
            }
            match controller.status() {
                ModelStatus::Ready { triangles, .. } => assert_eq!(triangles, 1),
                status => panic!("the import failed after starting with {start:?}: {status:?}"),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
