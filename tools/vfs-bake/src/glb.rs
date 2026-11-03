//! Binary glTF pass-through gate. The interaction rules follow assets-src/tools/validate-glb.mjs.
//! Geometry dimension, hinge alignment and airport-kit gates remain in that asset validator.
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
pub struct Validation {
    pub nodes: usize,
    pub controls: usize,
}
fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
fn document(bytes: &[u8]) -> Result<Value> {
    ensure!(bytes.len() >= 20 && &bytes[..4] == b"glTF", "not a binary glTF file");
    ensure!(
        word(bytes, 4) == 2 && word(bytes, 8) as usize == bytes.len(),
        "invalid GLB version or declared length"
    );
    let mut offset = 12;
    let mut json = None;
    let mut binary = None;
    while offset < bytes.len() {
        ensure!(bytes.len() - offset >= 8, "truncated GLB chunk header");
        let length = word(bytes, offset) as usize;
        let kind = word(bytes, offset + 4);
        ensure!(length.is_multiple_of(4), "GLB chunk length is not aligned");
        let start = offset + 8;
        let end = start.checked_add(length).context("GLB chunk length overflow")?;
        let chunk = bytes.get(start..end).context("truncated GLB chunk")?;
        if offset == 12 {
            ensure!(kind == 0x4e4f534a, "first GLB chunk must be JSON");
        }
        match kind {
            0x4e4f534a => {
                ensure!(
                    json.is_none() && length <= 16 * 1024 * 1024,
                    "duplicate or oversized GLB JSON chunk"
                );
                json = Some(serde_json::from_slice::<Value>(chunk).context("GLB JSON")?);
            }
            0x004e4942 => {
                ensure!(binary.is_none(), "duplicate GLB binary chunk");
                binary = Some(chunk);
            }
            _ => {} // Unknown extension chunks pass through byte-for-byte.
        }
        offset = end;
    }
    let doc = json.context("missing GLB JSON")?;
    let bin = binary.context("missing GLB binary chunk")?;
    ensure!(doc["asset"]["version"] == "2.0", "expected glTF asset version 2.0");
    if let Some(buffers) = doc.get("buffers") {
        let buffers = buffers.as_array().context("buffers must be an array")?;
        ensure!(buffers.len() <= 1, "pass-through expects one embedded GLB buffer");
        if let Some(buffer) = buffers.first() {
            ensure!(buffer.get("uri").is_none(), "external buffers are not supported by binary pass-through");
            let length = buffer["byteLength"].as_u64().context("invalid buffer byteLength")?;
            ensure!(
                length <= bin.len() as u64 && bin.len() as u64 - length <= 3,
                "GLB binary buffer length does not match"
            );
        }
    }
    if let Some(images) = doc.get("images") {
        for image in images.as_array().context("images must be an array")? {
            if let Some(uri) = image.get("uri") {
                ensure!(
                    uri.as_str().is_some_and(|s| s.starts_with("data:")),
                    "binary pass-through requires embedded or data-URI images"
                );
            }
        }
    }
    Ok(doc)
}
fn vector<const N: usize>(value: &Value) -> Result<[f64; N]> {
    let array = value.as_array().context("expected numeric vector")?;
    ensure!(array.len() == N, "expected {N}-component vector");
    let mut out = [0.0; N];
    for (dst, src) in out.iter_mut().zip(array) {
        *dst = src.as_f64().context("expected numeric vector component")?;
        ensure!(dst.is_finite(), "non-finite vector");
    }
    Ok(out)
}
fn field_vector<const N: usize>(node: &Value, key: &str, default: [f64; N]) -> Result<[f64; N]> {
    node.get(key).map(vector).unwrap_or(Ok(default))
}
fn length<const N: usize>(v: [f64; N]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}
fn close_vector<const N: usize>(a: &Value, b: &Value, tolerance: f64) -> Result<()> {
    let a = vector::<N>(a)?;
    let b = vector::<N>(b)?;
    ensure!(
        length(std::array::from_fn::<_, N, _>(|i| a[i] - b[i])) <= tolerance,
        "vector differs from interaction map"
    );
    Ok(())
}
fn multiply(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}
fn rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let u = [q[1] * v[2] - q[2] * v[1], q[2] * v[0] - q[0] * v[2], q[0] * v[1] - q[1] * v[0]];
    [
        v[0] + 2.0 * (q[3] * u[0] + q[1] * u[2] - q[2] * u[1]),
        v[1] + 2.0 * (q[3] * u[1] + q[2] * u[0] - q[0] * u[2]),
        v[2] + 2.0 * (q[3] * u[2] + q[0] * u[1] - q[1] * u[0]),
    ]
}
struct Tree<'a> {
    nodes: &'a [Value],
    parents: Vec<Option<usize>>,
    positions: Vec<[f64; 3]>,
    rotations: Vec<[f64; 4]>,
}
impl<'a> Tree<'a> {
    fn new(doc: &'a Value) -> Result<Self> {
        let nodes = doc["nodes"].as_array().context("glTF nodes must be an array")?;
        ensure!(!nodes.is_empty() && nodes.len() <= 65536, "node count outside 1..=65536");
        let mut parents = vec![None; nodes.len()];
        for (index, node) in nodes.iter().enumerate() {
            ensure!(
                node.is_object() && node.get("matrix").is_none(),
                "node {index}: expected TRS, not a matrix"
            );
            let scale = field_vector(node, "scale", [1.0; 3])?;
            ensure!(length(scale.map(|x| x - 1.0)) <= 1e-5, "node {index}: non-unit scale");
            field_vector(node, "translation", [0.0; 3])?;
            let rotation = field_vector(node, "rotation", [0.0, 0.0, 0.0, 1.0])?;
            ensure!((length(rotation) - 1.0).abs() <= 1e-5, "node {index}: non-unit quaternion");
            if let Some(children) = node.get("children") {
                for child in children.as_array().context("children must be an array")? {
                    let child = child.as_u64().context("invalid child index")?;
                    ensure!(child < (nodes.len() as u64), "child index outside node array");
                    let parent = &mut parents[child as usize];
                    ensure!(parent.is_none(), "node has more than one parent or duplicate child");
                    *parent = Some(index);
                }
            }
        }
        let mut tree = Self {
            nodes,
            parents,
            positions: vec![[0.0; 3]; nodes.len()],
            rotations: vec![[0.0, 0.0, 0.0, 1.0]; nodes.len()],
        };
        let mut state = vec![0u8; nodes.len()];
        // Iterative traversal bounds stack usage and rejects cycles, including disconnected ones.
        for start in 0..nodes.len() {
            let mut chain = Vec::new();
            let mut next = Some(start);
            while let Some(index) = next {
                if state[index] == 2 {
                    break;
                }
                ensure!(state[index] != 1, "cycle in glTF node hierarchy");
                state[index] = 1;
                chain.push(index);
                next = tree.parents[index];
            }
            for index in chain.into_iter().rev() {
                let local = field_vector(&nodes[index], "translation", [0.0; 3])?;
                let rotation = field_vector(&nodes[index], "rotation", [0.0, 0.0, 0.0, 1.0])?;
                if let Some(parent) = tree.parents[index] {
                    let offset = rotate(tree.rotations[parent], local);
                    tree.positions[index] = std::array::from_fn(|i| tree.positions[parent][i] + offset[i]);
                    tree.rotations[index] = multiply(tree.rotations[parent], rotation);
                } else {
                    tree.positions[index] = local;
                    tree.rotations[index] = rotation;
                }
                ensure!(
                    tree.positions[index].iter().all(|x| x.is_finite())
                        && tree.rotations[index].iter().all(|x| x.is_finite()),
                    "non-finite world transform"
                );
                state[index] = 2;
            }
        }
        Ok(tree)
    }
}
fn spec_checks(
    name: &str,
    spec: &Value,
    extras: &Value,
    specs: &serde_json::Map<String, Value>,
    names: &BTreeMap<String, usize>,
) -> Result<()> {
    for key in ["domain", "channel", "zone", "motion", "gesture"] {
        ensure!(
            spec[key].as_str().is_some_and(|x| !x.is_empty()),
            "{name}: missing {key} in interaction map"
        );
        ensure!(
            extras[format!("vfs_{key}")] == spec[key],
            "{name}: extras.vfs_{key} differs from interaction map"
        );
    }
    if spec["domain"] == "sim_system" {
        ensure!(
            ["norm", "rad", "m", "m/s", "Pa", "K", "kg", "bool", "enum"]
                .contains(&spec["unit"].as_str().unwrap_or("")),
            "{name}: sim_system requires an SI unit"
        );
    }
    if spec["motion"] != "none" {
        ensure!(
            (length(vector::<3>(&spec["axis"])?) - 1.0).abs() <= 1e-5,
            "{name}: axis must be a unit vector"
        );
        close_vector::<3>(&extras["vfs_axis"], &spec["axis"], 1e-4)
            .with_context(|| format!("{name}: axis"))?;
    }
    if let Some(travel) = spec.get("travel") {
        close_vector::<2>(&extras["vfs_travel"], travel, 1e-5).with_context(|| format!("{name}: travel"))?;
    }
    if let Some(detents) = spec.get("detents") {
        let detents = detents.as_array().context("detents must be an array")?;
        let actual = extras["vfs_detents"].as_array().with_context(|| format!("{name}: missing detents"))?;
        ensure!(actual.len() == detents.len(), "{name}: detent count mismatch");
        for (got, want) in actual.iter().zip(detents) {
            if let Some(want) = want.as_f64() {
                ensure!(
                    got.as_f64().is_some_and(|got| (got - want).abs() <= 1e-6),
                    "{name}: numeric detent mismatch"
                );
            } else {
                ensure!(got == want, "{name}: detent mismatch");
            }
        }
    }
    if let Some(angles) = spec.get("detent_angles") {
        let angles = angles.as_array().context("detent_angles must be an array")?;
        let detents = spec["detents"].as_array().context("detent angles require detents")?;
        let actual = extras["vfs_detent_angles"]
            .as_array()
            .with_context(|| format!("{name}: missing detent angles"))?;
        ensure!(
            angles.len() >= 2 && angles.len() == detents.len() && actual.len() == angles.len(),
            "{name}: detent angle count mismatch"
        );
        for (a, b) in actual.iter().zip(angles) {
            ensure!(
                (a.as_f64().context("numeric detent angle")? - b.as_f64().context("numeric map angle")?)
                    .abs()
                    <= 1e-5,
                "{name}: detent angle mismatch"
            );
        }
    }
    if spec["value_type"] == "enum"
        && let Some(spring) = spec.get("spring_return")
    {
        let detents = spec["detents"].as_array().context("enum spring requires detents")?;
        ensure!(detents.contains(spring), "{name}: spring_return is not a detent");
        if detents.len() > 2 {
            ensure!(
                spec.get("spring_from").is_some_and(|x| detents.contains(x)),
                "{name}: invalid spring_from"
            );
        }
    }
    if spec["gesture"] == "follower" {
        let leader = spec["linked_from"].as_str().context("follower missing linked_from")?;
        let leader_spec = specs.get(leader).context("follower leader missing from interaction map")?;
        ensure!(
            names.contains_key(leader) && extras["vfs_linked_from"] == leader,
            "{name}: missing or mismatched follower leader"
        );
        if spec["linked_scale"].as_f64().unwrap_or(1.0) < 0.0
            && let (Some(a), Some(b)) = (spec.get("travel"), leader_spec.get("travel"))
        {
            let a = vector::<2>(a)?;
            let b = vector::<2>(b)?;
            ensure!((a[1] - a[0]) * (b[1] - b[0]) > 0.0, "{name}: follower travel double inversion");
        }
    }
    Ok(())
}
/// Validate the binary container, node tree and interaction contract without modifying any byte.
/// Model-space axes compare directly; there is no extra coordinate-system conversion.
pub fn validate(bytes: &[u8], interaction_map: &str) -> Result<Validation> {
    let doc = document(bytes)?;
    let parsed: toml::Value = toml::from_str(interaction_map).context("interaction map TOML")?;
    let map = serde_json::to_value(parsed).context("finite interaction map")?;
    ensure!(
        map["schema_version"] == 1 && map["coordinate_space"] == "vfs-model-yup",
        "unsupported interaction-map schema or coordinate space"
    );
    let specs = map["nodes"].as_object().context("missing interaction-map nodes")?;
    ensure!(!specs.is_empty(), "interaction map has no nodes");
    let tree = Tree::new(&doc)?;
    let mut names = BTreeMap::new();
    for (index, node) in tree.nodes.iter().enumerate() {
        if let Some(name) = node.get("name") {
            let name = name.as_str().context("node name must be a string")?;
            if specs.contains_key(name) && names.contains_key(name) {
                bail!("duplicate interactive node {name}");
            }
            names.insert(name.to_owned(), index);
        }
    }
    for (name, spec) in specs {
        let &index = names.get(name).with_context(|| format!("missing interactive node {name}"))?;
        let q = tree.rotations[index];
        ensure!(
            length([q[0], q[1], q[2], 1.0 - q[3].abs()]) <= 1e-5,
            "{name}: non-identity world rest rotation"
        );
        if map["aircraft_id"] == "vfs-trainer-180" {
            let [x, y, z] = tree.positions[index];
            ensure!(
                (-1.2..=1.25).contains(&x) && (-0.45..=1.15).contains(&y) && (-0.65..=0.65).contains(&z),
                "{name}: pivot outside trainer cabin bounds"
            );
        }
        spec_checks(name, spec, &tree.nodes[index]["extras"], specs, &names)?;
    }
    for (child, parent) in [
        ("yoke", "yoke_column_left"),
        ("yoke_right", "yoke_column_right"),
        ("pedal_brake_left", "pedal_rudder_left"),
        ("pedal_brake_right", "pedal_rudder_right"),
    ] {
        if let Some(&index) = names.get(child) {
            ensure!(
                tree.parents[index].and_then(|i| tree.nodes[i]["name"].as_str()) == Some(parent),
                "{child}: expected parent {parent}"
            );
        }
    }
    Ok(Validation { nodes: tree.nodes.len(), controls: specs.len() })
}
