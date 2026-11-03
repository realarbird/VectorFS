#[allow(dead_code)]
mod common;
use common::{MAP, glb, node, scene};
use serde_json::json;
use vfs_bake::glb::validate;
#[test]
fn canonical_97_control_map_and_unknown_source_metadata_are_preserved() {
    let bytes = glb(&scene());
    let result = validate(&bytes, MAP).unwrap();
    assert_eq!(result.controls, 97);
    assert_eq!(result.nodes, 97);
}
#[test]
fn missing_duplicate_metadata_and_mechanical_hierarchy_fail() {
    let mut doc = scene();
    node(&mut doc, "yoke")["name"] = json!("missing_yoke");
    assert!(
        format!("{:#}", validate(&glb(&doc), MAP).unwrap_err()).contains("missing interactive node yoke")
    );
    let mut doc = scene();
    let duplicate = doc["nodes"][0].clone();
    doc["nodes"].as_array_mut().unwrap().push(duplicate);
    assert!(validate(&glb(&doc), MAP).is_err());
    let mut doc = scene();
    node(&mut doc, "yoke")["extras"]["vfs_channel"] = json!("wrong");
    assert!(validate(&glb(&doc), MAP).is_err());
    let mut doc = scene();
    node(&mut doc, "yoke_column_left")["children"] = json!([]);
    assert!(validate(&glb(&doc), MAP).is_err());
    let mut doc = scene();
    node(&mut doc, "yoke")["rotation"] = json!([0, 0, 0.1, 0.99498743710662]);
    assert!(validate(&glb(&doc), MAP).is_err());
    let mut doc = scene();
    node(&mut doc, "yoke")["scale"] = json!([1, 2, 1]);
    assert!(validate(&glb(&doc), MAP).is_err());
}
#[test]
fn source_tolerances_spring_membership_si_units_and_follower_sign_are_enforced() {
    let mut doc = scene();
    let travel = node(&mut doc, "yoke")["extras"]["vfs_travel"][0].as_f64().unwrap();
    node(&mut doc, "yoke")["extras"]["vfs_travel"][0] = json!(travel + 0.000005);
    validate(&glb(&doc), MAP).unwrap();
    node(&mut doc, "yoke")["extras"]["vfs_travel"][0] = json!(travel + 0.00002);
    assert!(validate(&glb(&doc), MAP).is_err());
    let mut map: toml::Value = toml::from_str(MAP).unwrap();
    map["nodes"]["selector_fuel_tank"]["unit"] = toml::Value::String("gal".into());
    assert!(validate(&glb(&scene()), &toml::to_string(&map).unwrap()).is_err());
    let mut map: toml::Value = toml::from_str(MAP).unwrap();
    map["nodes"]["sw_annun_test_dim"]["spring_return"] = toml::Value::String("missing".into());
    assert!(validate(&glb(&scene()), &toml::to_string(&map).unwrap()).is_err());
    let mut map: toml::Value = toml::from_str(MAP).unwrap();
    map["nodes"]["yoke_right"]["linked_scale"] = toml::Value::Float(-1.0);
    let travel = map["nodes"]["yoke_right"]["travel"].as_array_mut().unwrap();
    travel.reverse();
    let mut doc = scene();
    let a = node(&mut doc, "yoke_right")["extras"]["vfs_travel"].as_array_mut().unwrap();
    a.reverse();
    assert!(validate(&glb(&doc), &toml::to_string(&map).unwrap()).is_err());
}
#[test]
fn malformed_binary_lengths_cycles_and_bad_child_indices_are_rejected() {
    let bytes = glb(&scene());
    for n in [0, 4, 12, 19, bytes.len() - 1] {
        assert!(validate(&bytes[..n], MAP).is_err());
    }
    let mut wrong = bytes.clone();
    wrong[16..20].copy_from_slice(&0x004e4942u32.to_le_bytes());
    assert!(validate(&wrong, MAP).is_err());
    let mut doc = scene();
    doc["nodes"][0]["children"] = json!([0]);
    assert!(validate(&glb(&doc), MAP).is_err());
    let mut doc = scene();
    doc["nodes"][0]["children"] = json!([999999]);
    assert!(validate(&glb(&doc), MAP).is_err());
}

#[test]
fn external_image_dependencies_are_rejected_before_copying() {
    let mut doc = scene();
    doc["images"] = json!([{"uri":"textures/missing.png"}]);
    assert!(validate(&glb(&doc), MAP).is_err());
    doc["images"] = json!([{"uri":"data:image/png;base64,AAAA"}]);
    validate(&glb(&doc), MAP).unwrap();
}
