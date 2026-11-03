use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
pub const MAP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets-src/aircraft/trainer180/interaction_map.toml"
));
pub fn scene() -> Value {
    let map: toml::Value = toml::from_str(MAP).unwrap();
    let map = serde_json::to_value(map).unwrap();
    let mut nodes = Vec::new();
    let mut ids = BTreeMap::new();
    for (name, spec) in map["nodes"].as_object().unwrap() {
        let mut extras = serde_json::Map::new();
        for key in [
            "domain",
            "channel",
            "zone",
            "motion",
            "gesture",
            "axis",
            "travel",
            "detents",
            "detent_angles",
            "linked_from",
        ] {
            if let Some(value) = spec.get(key) {
                extras.insert(format!("vfs_{key}"), value.clone());
            }
        }
        ids.insert(name.clone(), nodes.len());
        nodes.push(json!({"name":name,"extras":extras,"rotation":[0,0,0,1],"scale":[1,1,1]}));
    }
    for (child, parent) in [
        ("yoke", "yoke_column_left"),
        ("yoke_right", "yoke_column_right"),
        ("pedal_brake_left", "pedal_rudder_left"),
        ("pedal_brake_right", "pedal_rudder_right"),
    ] {
        nodes[ids[parent]]["children"] = json!([ids[child]]);
    }
    json!({"asset":{"version":"2.0","extras":{"preserve":"source-owned"}},"nodes":nodes,"buffers":[{"byteLength":0}],"extensionsUsed":["KHR_texture_transform"],"extras":{"unknownPayload":[1,2,3]}})
}
pub fn glb(doc: &Value) -> Vec<u8> {
    let mut json = serde_json::to_vec(doc).unwrap();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4e4f534au32.to_le_bytes());
    out.extend_from_slice(&json);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0x004e4942u32.to_le_bytes());
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(b"VFSX");
    out.extend_from_slice(&[9, 8, 7, 6]);
    let len = out.len() as u32;
    out[8..12].copy_from_slice(&len.to_le_bytes());
    out
}
pub fn node<'a>(doc: &'a mut Value, name: &str) -> &'a mut Value {
    doc["nodes"].as_array_mut().unwrap().iter_mut().find(|n| n["name"] == name).unwrap()
}
pub struct Scratch(pub PathBuf);
impl Scratch {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!(
            "vfs-bake-test-{}-{time}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
