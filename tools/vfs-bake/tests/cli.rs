#[allow(dead_code)]
mod common;
use common::{MAP, Scratch, glb, node, scene};
use serde_json::json;
use std::{fs, process::Command};
#[test]
fn cli_bakes_png_and_preserves_glb_bytes_and_refuses_invalid_contract_output() {
    let temp = Scratch::new();
    let png = temp.0.join("source.png");
    let ktx = temp.0.join("texture.ktx2");
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(&[0, 0, 0, 255, 255, 255, 255, 255]).unwrap();
    }
    fs::write(&png, bytes).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_vfs-bake"))
        .args(["texture", "--kind", "color"])
        .arg(&png)
        .arg(&ktx)
        .output()
        .unwrap();
    assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
    let bytes = fs::read(&ktx).unwrap();
    assert_eq!(ktx2::Reader::new(&bytes).unwrap().header().format, Some(ktx2::Format::BC7_SRGB_BLOCK));
    let map = temp.0.join("interaction.toml");
    fs::write(&map, MAP).unwrap();
    let source = temp.0.join("cockpit.glb");
    let output = temp.0.join("baked/cockpit.glb");
    let bytes = glb(&scene());
    fs::write(&source, &bytes).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_vfs-bake"))
        .arg("gltf")
        .arg("--interaction-map")
        .arg(&map)
        .arg(&source)
        .arg(&output)
        .output()
        .unwrap();
    assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
    assert_eq!(fs::read(&output).unwrap(), bytes);
    let mut bad = scene();
    node(&mut bad, "yoke")["extras"]["vfs_domain"] = json!("wrong");
    fs::write(&source, glb(&bad)).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_vfs-bake"))
        .arg("gltf")
        .arg("--interaction-map")
        .arg(&map)
        .arg(&source)
        .arg(&output)
        .output()
        .unwrap();
    assert!(!status.status.success());
    assert_eq!(fs::read(&output).unwrap(), bytes, "invalid input must leave existing output intact");
}
