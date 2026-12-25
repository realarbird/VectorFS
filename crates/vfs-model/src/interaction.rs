//! Cockpit controls: the interaction map keyed by glTF node name, and picking a control with a ray.

use std::collections::BTreeMap;

use glam::Vec3;
use serde::Deserialize;

use crate::glb::GlbAsset;
use crate::joints::{JointName, JointValues, PartPose};

/// The Trainer 180's interaction map, as authored next to its Blender build script.
pub const TRAINER180_INTERACTION_MAP: &str =
    include_str!("../../../assets-src/aircraft/trainer180/interaction_map.toml");

/// A position a control settles into: a number on a lever's gate, or a named position such as a
/// magneto switch's `BOTH`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Detent {
    At(f64),
    Named(String),
}

/// How one cockpit control moves and what it drives. Fields nothing uses yet (sounds, guards,
/// radio digit carries and the like) stay in the file and are ignored here.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Interaction {
    pub label: String,
    /// Where in the cockpit it is, such as `flight`, `engine` or `radio`.
    pub zone: String,
    /// Which part of the simulation owns its value: `controls`, `autopilot`, `sim_system`,
    /// `avionics` or `visual_only`.
    pub domain: String,
    /// The value it drives, such as `controls.elevator`.
    pub channel: String,
    pub value_type: String,
    pub unit: String,
    /// `rotate` or `translate`, about or along `axis` in the node's parent frame.
    pub motion: String,
    pub axis: [f32; 3],
    /// How the mouse works it, such as `click_toggle`, `wheel_or_drag` or `yoke_2d`.
    pub gesture: String,
    /// The value's lowest and highest, such as `[0, 1]`.
    #[serde(default)]
    pub range: Option<[f64; 2]>,
    /// Which part of its value it sets, such as `freq_mhz`, where two controls share a channel.
    #[serde(default)]
    pub input_mode: Option<String>,
    /// How far the part turns or slides across `range`: radians or metres along `axis`.
    #[serde(default)]
    pub travel: Option<[f64; 2]>,
    /// The value one wheel notch moves it, and with the fine modifier held.
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub fine_step: Option<f64>,
    #[serde(default)]
    pub detents: Vec<Detent>,
    /// For a knob with named detents: how far the part turns at each, radians, in `detents` order.
    #[serde(default)]
    pub detent_angles: Vec<f64>,
    /// A position the control springs back from when let go, such as the key's `start`.
    #[serde(default)]
    pub spring_from: Option<Detent>,
    /// For a control held to run its value, such as an electric trim switch: how fast, per second.
    #[serde(default)]
    pub rate_per_sec: Option<f64>,
    /// A follower, such as the right seat's yoke, moves with this node, its value scaled by
    /// `linked_scale`: the left pedals move opposite the right ones.
    #[serde(default)]
    pub linked_from: Option<String>,
    #[serde(default)]
    pub linked_scale: Option<f64>,
    /// The value a momentary switch rests at whatever its channel says, such as a trim rocker's
    /// centre.
    #[serde(default)]
    pub spring_center_pose: Option<f64>,
}

impl Interaction {
    /// The gates a lever's value settles into, lowest first; empty for a control without them.
    pub fn numeric_detents(&self) -> Vec<f64> {
        let mut gates: Vec<f64> = self
            .detents
            .iter()
            .filter_map(|detent| match detent {
                Detent::At(value) => Some(*value),
                Detent::Named(_) => None,
            })
            .collect();
        gates.sort_by(f64::total_cmp);
        gates
    }

    /// The names of a knob's positions, such as a magneto switch's, in order; empty for a control
    /// without them.
    pub fn named_detents(&self) -> Vec<&str> {
        self.detents
            .iter()
            .filter_map(|detent| match detent {
                Detent::Named(name) => Some(name.as_str()),
                Detent::At(_) => None,
            })
            .collect()
    }

    /// How the part sits for `value`: for a knob with named detents, turned to the angle of the
    /// `value`th; otherwise turned or slid along `axis` in proportion to where `value` falls in
    /// `range`, clamped to its travel. A switch's range is 0 (false) to 1 (true). `None` for a
    /// control without a range and travel, or angles for each named detent.
    pub fn pose(&self, value: f64) -> Option<PartPose> {
        let part = |amount: f64| PartPose {
            slide: self.motion == "translate",
            axis: Vec3::from(self.axis),
            amount: amount as f32,
        };
        if !value.is_finite() {
            return None;
        }
        let named = self.named_detents().len();
        if named > 0 {
            if self.detent_angles.len() != named || value < 0.0 {
                return None;
            }
            return self.detent_angles.get(value.round() as usize).copied().map(part);
        }
        let gates = self.numeric_detents();
        if !gates.is_empty() && self.detent_angles.len() == gates.len() {
            // Its angles go with its numbers, lowest first.
            let nearest = (0..gates.len())
                .min_by(|&a, &b| (gates[a] - value).abs().total_cmp(&(gates[b] - value).abs()))?;
            return Some(part(self.detent_angles[nearest]));
        }
        let range = self.range.or((self.value_type == "bool").then_some([0.0, 1.0]));
        let ([low, high], [from, to]) = (range?, self.travel?);
        if high <= low {
            return None;
        }
        let along = ((value - low) / (high - low)).clamp(0.0, 1.0);
        Some(part(from + (to - from) * along))
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct InteractionMap {
    pub schema_version: u32,
    pub aircraft_id: String,
    pub nodes: BTreeMap<String, Interaction>,
}

impl InteractionMap {
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    pub fn trainer180() -> Self {
        Self::parse(TRAINER180_INTERACTION_MAP)
            .unwrap_or_else(|error| panic!("the Trainer 180 interaction map must parse: {error}"))
    }

    /// Moves every part driven by a flight control to where `value` says that control is, by
    /// channel name such as `controls.throttle`. Followers, like the right seat's pedals, move with
    /// the node they are linked from, scaled; momentary switches rest at their centre. A part that
    /// is also a [`JointName`] joint, like the pilot's yoke, sets that joint, so it and its
    /// follower turn alike.
    pub fn pose(&self, joints: &mut JointValues, value: impl Fn(&str) -> Option<f64>) {
        for (name, interaction) in &self.nodes {
            let Some(pose) = self.value_of(name, &value).and_then(|value| interaction.pose(value)) else {
                continue;
            };
            match JointName::from_node_name(name) {
                Some(joint) => joints.set(joint, pose.amount),
                None => joints.set_part(name, pose),
            }
        }
    }

    /// The value node `name` is posed at: its centre if it springs to one, else its channel's
    /// value through its chain of links, scaled. `None` for a broken or circular chain.
    fn value_of(&self, name: &str, value: &impl Fn(&str) -> Option<f64>) -> Option<f64> {
        let first = self.nodes.get(name)?;
        if let Some(centre) = first.spring_center_pose {
            return Some(centre);
        }
        let (mut node, mut scale) = (first, 1.0);
        for _ in 0..=self.nodes.len() {
            match &node.linked_from {
                Some(leader) => {
                    scale *= node.linked_scale.unwrap_or(1.0);
                    node = self.nodes.get(leader)?;
                }
                None => return value(&node.channel).map(|value| value * scale),
            }
        }
        None
    }

    /// The control `ray` first meets on `asset` posed by `joints`, with its interaction.
    pub fn pick(&self, asset: &GlbAsset, joints: &JointValues, ray: Ray) -> Option<(Pick, &Interaction)> {
        let pick = asset.pick(joints, ray, |name| self.nodes.contains_key(name))?;
        let interaction = &self.nodes[&asset.nodes[pick.node].name];
        Some((pick, interaction))
    }
}

/// A ray in model space (`+X` forward, `+Y` up, `+Z` right). `direction` need not be unit length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

/// Where a ray met an interactive control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    /// The interactive node, which may be an ancestor of the node whose triangle was hit.
    pub node: usize,
    /// Distance along the ray in units of `direction`'s length.
    pub distance: f32,
    pub point: Vec3,
}

impl GlbAsset {
    /// The interactive node `ray` first meets with the model posed by `joints`. The nearest
    /// triangle hit wins whatever node it belongs to, so a control behind a panel is not picked.
    /// That node, then each ancestor in turn, is offered to `interactive` by name; the first it
    /// accepts is picked, and a hit with no interactive ancestor picks nothing. Both faces count.
    pub fn pick(&self, joints: &JointValues, ray: Ray, interactive: impl Fn(&str) -> bool) -> Option<Pick> {
        if !(ray.origin.is_finite() && ray.direction.is_finite()) || ray.direction.length_squared() == 0.0 {
            return None;
        }
        let matrices = self.evaluate_node_matrices(joints);
        let mut nearest: Option<(usize, f32)> = None;
        for (index, node) in self.nodes.iter().enumerate() {
            let Some(mesh) = node.mesh_index.and_then(|mesh| self.meshes.get(mesh)) else { continue };
            for primitive in &mesh.primitives {
                let corner = |i: u32| {
                    primitive
                        .vertices
                        .get(i as usize)
                        .map(|v| matrices[index].transform_point3(Vec3::from(v.position)))
                };
                for &[i, j, k] in primitive.indices.as_chunks::<3>().0 {
                    let (Some(a), Some(b), Some(c)) = (corner(i), corner(j), corner(k)) else {
                        continue;
                    };
                    if let Some(t) = hit(ray, [a, b, c])
                        && nearest.is_none_or(|(_, best)| t < best)
                    {
                        nearest = Some((index, t));
                    }
                }
            }
        }
        let (hit_node, distance) = nearest?;
        let node = std::iter::successors(Some(hit_node), |&n| self.nodes[n].parent)
            .find(|&n| interactive(&self.nodes[n].name))?;
        Some(Pick { node, distance, point: ray.origin + ray.direction * distance })
    }
}

/// Möller–Trumbore: the ray parameter where it crosses the triangle, either face, if ahead.
fn hit(ray: Ray, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = ray.direction.cross(ac);
    let det = ab.dot(p);
    if det.abs() <= f32::EPSILON * ab.length() * ac.length() * ray.direction.length() {
        return None;
    }
    let to_origin = ray.origin - a;
    let u = to_origin.dot(p) / det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = to_origin.cross(ab);
    let v = ray.direction.dot(q) / det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = ac.dot(q) / det;
    (t > 0.0).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A binary glTF whose nodes each place one shared quad (0.2 m square in the YZ plane, facing
    /// -X) at `translation`, or hold children. `(name, translation, mesh, children)`.
    fn quads(nodes: &[(&str, [f32; 3], bool, &[usize])], roots: &[usize]) -> GlbAsset {
        let mut bin = Vec::new();
        for p in [[0.0_f32, -0.1, -0.1], [0.0, -0.1, 0.1], [0.0, 0.1, 0.1], [0.0, 0.1, -0.1]] {
            p.iter().for_each(|c| bin.extend_from_slice(&c.to_le_bytes()));
        }
        for i in [0_u32, 1, 2, 0, 2, 3] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let nodes: Vec<String> = nodes
            .iter()
            .map(|(name, [x, y, z], mesh, children)| {
                let mut node = format!(r#"{{"name":"{name}","translation":[{x},{y},{z}]"#);
                if *mesh {
                    node += r#","mesh":0"#;
                }
                if !children.is_empty() {
                    node += &format!(r#","children":{children:?}"#);
                }
                node + "}"
            })
            .collect();
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":72}}],
            "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":48}},{{"buffer":0,"byteOffset":48,"byteLength":24}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[0,-0.1,-0.1],"max":[0,0.1,0.1]}},
                {{"bufferView":1,"componentType":5125,"count":6,"type":"SCALAR"}}],
            "meshes":[{{"name":"quad","primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],
            "nodes":[{}],"scenes":[{{"nodes":{roots:?}}}],"scene":0}}"#,
            nodes.join(",")
        );
        let mut json = json.into_bytes();
        json.resize(json.len().next_multiple_of(4), b' ');
        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        for word in [0x4654_6C67_u32, 2, total as u32, json.len() as u32, 0x4E4F_534A] {
            glb.extend_from_slice(&word.to_le_bytes());
        }
        glb.extend_from_slice(&json);
        for word in [bin.len() as u32, 0x004E_4942] {
            glb.extend_from_slice(&word.to_le_bytes());
        }
        glb.extend_from_slice(&bin);
        GlbAsset::from_slice(&glb).unwrap()
    }

    fn panel() -> GlbAsset {
        quads(
            &[
                ("near_switch", [0.5, 0.0, 0.0], true, &[]),
                ("far_switch", [1.0, 0.0, 0.0], true, &[]),
                ("knob_pivot", [0.8, 0.5, 0.0], false, &[3]),
                ("knob_cap", [0.0, 0.0, 0.0], true, &[]),
                ("far_lever", [1.0, 0.0, 0.6], true, &[]),
                ("glareshield", [0.3, 0.0, 0.6], true, &[]),
            ],
            &[0, 1, 2, 4, 5],
        )
    }

    fn controls(name: &str) -> bool {
        ["near_switch", "far_switch", "knob_pivot", "far_lever"].contains(&name)
    }

    fn pick(asset: &GlbAsset, origin: [f32; 3], direction: [f32; 3]) -> Option<(String, f32)> {
        let ray = Ray { origin: Vec3::from(origin), direction: Vec3::from(direction) };
        let pick = asset.pick(&JointValues::default(), ray, controls)?;
        assert!((pick.point - (ray.origin + ray.direction * pick.distance)).length() < 1e-6);
        // Distances to 1e-5, so f32 rounding of the node transforms does not matter.
        Some((asset.nodes[pick.node].name.clone(), (pick.distance * 1e5).round() / 1e5))
    }

    #[test]
    fn a_ray_picks_the_nearer_of_two_controls_and_resolves_a_mesh_to_its_control() {
        let asset = panel();
        assert_eq!(pick(&asset, [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]), Some(("near_switch".into(), 0.5)));
        assert_eq!(pick(&asset, [0.7, 0.0, 0.0], [1.0, 0.0, 0.0]), Some(("far_switch".into(), 0.3)));
        assert_eq!(pick(&asset, [0.7, 0.0, 0.0], [2.0, 0.0, 0.0]), Some(("far_switch".into(), 0.15)));
        // The cap is a mesh on a child node; the pivot above it is the control.
        assert_eq!(pick(&asset, [0.0, 0.55, 0.05], [1.0, 0.0, 0.0]), Some(("knob_pivot".into(), 0.8)));
    }

    #[test]
    fn a_ray_between_behind_or_through_something_else_picks_nothing() {
        let asset = panel();
        assert_eq!(
            pick(&asset, [0.0, 0.25, 0.0], [1.0, 0.0, 0.0]),
            None,
            "between the switches and the knob"
        );
        assert_eq!(pick(&asset, [0.0, 0.0, 0.0], [-1.0, 0.0, 0.0]), None, "the controls are behind");
        assert_eq!(pick(&asset, [0.0, 0.0, 0.6], [1.0, 0.0, 0.0]), None, "the glareshield hides the lever");
        assert_eq!(pick(&asset, [0.5, 0.0, 0.6], [1.0, 0.0, 0.0]), Some(("far_lever".into(), 0.5)));
        assert_eq!(pick(&asset, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]), None, "no direction");
    }

    #[test]
    fn the_trainer180_map_parses_and_every_control_is_in_the_built_cockpit() {
        let map = InteractionMap::trainer180();
        assert_eq!((map.schema_version, map.aircraft_id.as_str()), (1, "vfs-trainer-180"));
        assert_eq!(map.nodes.len(), 97);
        for (name, control) in &map.nodes {
            assert!(["rotate", "translate"].contains(&control.motion.as_str()), "{name}: {}", control.motion);
            assert!((Vec3::from(control.axis).length() - 1.0).abs() < 1e-4, "{name} axis {:?}", control.axis);
        }
        let Some(path) = cockpit() else {
            eprintln!("Skipping the cockpit check: trainer180_cockpit.glb is not built");
            return;
        };
        let asset = GlbAsset::load_from_path(&path).unwrap();
        let missing: Vec<_> =
            map.nodes.keys().filter(|name| !asset.nodes.iter().any(|node| &node.name == *name)).collect();
        assert!(missing.is_empty(), "controls missing from the cockpit: {missing:?}");
    }

    #[test]
    fn from_the_pilots_eye_rays_at_controls_pick_controls() {
        let Some(path) = cockpit() else {
            eprintln!("Skipping cockpit picking: trainer180_cockpit.glb is not built");
            return;
        };
        let (map, asset) = (InteractionMap::trainer180(), GlbAsset::load_from_path(&path).unwrap());
        let joints = JointValues::default();
        let matrices = asset.evaluate_node_matrices(&joints);
        let eye = Vec3::new(0.04, 0.54, -0.25);
        let (mut aimed, mut itself, mut other) = (0, 0, 0);
        for (index, node) in asset.nodes.iter().enumerate() {
            if !map.nodes.contains_key(&node.name) {
                continue;
            }
            // Aim at the centre of the control's own triangles, wherever in its subtree they are.
            let mut sum = Vec3::ZERO;
            let mut count = 0.0;
            let mut stack = vec![index];
            while let Some(n) = stack.pop() {
                if let Some(mesh) = asset.nodes[n].mesh_index.and_then(|m| asset.meshes.get(m)) {
                    for vertex in mesh.primitives.iter().flat_map(|p| &p.vertices) {
                        sum += matrices[n].transform_point3(Vec3::from(vertex.position));
                        count += 1.0;
                    }
                }
                stack.extend(
                    asset.nodes[n]
                        .children
                        .iter()
                        .filter(|&&c| !map.nodes.contains_key(&asset.nodes[c].name)),
                );
            }
            if count == 0.0 {
                continue;
            }
            aimed += 1;
            match map.pick(&asset, &joints, Ray { origin: eye, direction: sum / count - eye }) {
                Some((pick, _)) if pick.node == index => itself += 1,
                Some(_) => other += 1,
                None => {}
            }
        }
        eprintln!(
            "cockpit picking: {aimed} controls aimed at, {itself} picked themselves, {other} another control"
        );
        assert!(aimed > 80, "only {aimed} controls have triangles");
        assert!(itself * 2 > aimed, "only {itself} of {aimed} controls were picked when aimed at");
    }

    #[test]
    fn a_posed_part_moves_and_is_picked_where_it_moved_to() {
        let asset = panel();
        let mut joints = JointValues::default();
        joints.set_part("near_switch", PartPose { slide: true, axis: Vec3::Y, amount: 1.0 });
        let ray = Ray { origin: Vec3::ZERO, direction: Vec3::X };
        let picked = |joints: &JointValues, ray| {
            asset.pick(joints, ray, controls).map(|p| asset.nodes[p.node].name.clone())
        };
        assert_eq!(
            picked(&joints, ray).as_deref(),
            Some("far_switch"),
            "the near switch slid out of the way"
        );
        assert_eq!(picked(&joints, Ray { origin: Vec3::Y, ..ray }).as_deref(), Some("near_switch"));
        // A quarter turn about +Y swings the cap's offset from +X to -Z.
        joints.set_part(
            "knob_pivot",
            PartPose { slide: false, axis: Vec3::Y, amount: std::f32::consts::FRAC_PI_2 },
        );
        let matrices = asset.evaluate_node_matrices(&joints);
        let pivot = asset.nodes.iter().position(|n| n.name == "knob_pivot").unwrap();
        assert!((matrices[pivot].transform_point3(Vec3::X) - Vec3::new(0.8, 0.5, -1.0)).length() < 1e-5);
    }

    #[test]
    fn flight_controls_pose_their_parts_across_their_travel() {
        let map = InteractionMap::trainer180();
        let throttle = &map.nodes["plunger_throttle"];
        assert_eq!(
            (throttle.range, throttle.travel, throttle.step),
            (Some([0.0, 1.0]), Some([-0.075, 0.0]), Some(0.02))
        );
        let idle = throttle.pose(0.0).unwrap();
        assert!(idle.slide && idle.axis == Vec3::X && (idle.amount + 0.075).abs() < 1e-7, "{idle:?}");
        assert!((throttle.pose(0.5).unwrap().amount + 0.0375).abs() < 1e-7);
        assert_eq!(throttle.pose(7.0).unwrap().amount, 0.0, "clamped to full travel");
        assert_eq!(throttle.pose(f64::NAN), None);
        assert_eq!(map.nodes["lever_flaps"].numeric_detents(), [0.0, 1.0 / 3.0, 1.0]);
        let magnetos = &map.nodes["switch_ignition_key"];
        assert!(!magnetos.detents.is_empty() && magnetos.numeric_detents().is_empty(), "named positions");

        let mut joints = JointValues::default();
        map.pose(&mut joints, |channel| (channel == "controls.rudder").then_some(1.0));
        for (pedal, forward) in [
            ("pedal_rudder_right", 0.075),
            ("pedal_copilot_right", 0.075),
            ("pedal_rudder_left", -0.075),
            ("pedal_copilot_left", -0.075),
        ] {
            let amount = joints.part(pedal).unwrap().amount;
            assert!(
                (amount - forward).abs() < 1e-7,
                "{pedal} at {amount}: right rudder pushes the right pedals in"
            );
        }
        assert_eq!(joints.part("plunger_throttle"), None, "only the channels given are posed");

        let mut trimmed = JointValues::default();
        map.pose(&mut trimmed, |channel| (channel == "controls.trim").then_some(1.0));
        assert_eq!(trimmed.part("sw_yoke_trim_left").unwrap().amount, 0.0, "the rocker rests centred");
        assert!(trimmed.part("wheel_elevator_trim").unwrap().amount > 21.0, "the wheel does not");

        let mut rolled = JointValues::default();
        rolled.set(JointName::Yoke, 45_f32.to_radians());
        map.pose(&mut rolled, |channel| (channel == "controls.aileron").then_some(1.0));
        assert!(
            (rolled.get(JointName::Yoke) - std::f32::consts::FRAC_PI_3).abs() < 1e-6,
            "the pilot's yoke joint takes the map's roll"
        );
        assert!((rolled.part("yoke_right").unwrap().amount - std::f32::consts::FRAC_PI_3).abs() < 1e-6);

        let mut circular = map.clone();
        let link = |from: &str| Some(from.to_owned());
        circular.nodes.get_mut("pedal_rudder_left").unwrap().linked_from = link("pedal_copilot_left");
        circular.nodes.get_mut("pedal_copilot_left").unwrap().linked_from = link("pedal_rudder_left");
        let mut joints = JointValues::default();
        circular.pose(&mut joints, |_| Some(1.0));
        assert_eq!(joints.part("pedal_rudder_left"), None, "a circular link poses nothing");
        assert!(joints.part("pedal_rudder_right").is_some());
        let trim = &map.nodes["wheel_elevator_trim"];
        assert!(
            !trim.pose(-1.0).unwrap().slide && (trim.pose(-1.0).unwrap().amount + 21.991_15).abs() < 1e-4
        );
    }

    #[test]
    fn knobs_turn_to_their_named_detents_and_switches_across_their_travel() {
        let map = InteractionMap::trainer180();
        let key = &map.nodes["switch_ignition_key"];
        assert_eq!(key.named_detents(), ["off", "right", "left", "both", "start"]);
        assert_eq!(key.spring_from, Some(Detent::Named("start".to_owned())));
        let both = key.pose(3.0).unwrap();
        assert!(!both.slide && (both.amount - std::f32::consts::FRAC_PI_2).abs() < 1e-6, "{both:?}");
        assert_eq!(key.pose(2.6).unwrap(), both, "the nearest detent");
        assert_eq!((key.pose(5.0), key.pose(-1.0)), (None, None), "no sixth or negative position");
        let selector = &map.nodes["selector_fuel_tank"];
        assert_eq!(selector.named_detents(), ["left", "both", "right"]);
        assert!((selector.pose(0.0).unwrap().amount + std::f32::consts::FRAC_PI_2).abs() < 1e-6);

        let valve = &map.nodes["pull_fuel_shutoff"];
        let (shut, open) = (valve.pose(0.0).unwrap(), valve.pose(1.0).unwrap());
        assert!(shut.slide && (shut.amount - 0.04).abs() < 1e-7 && open.amount == 0.0, "true is pushed in");
        let master = &map.nodes["rocker_master_bat"];
        assert!(master.pose(1.0).unwrap().amount > 0.0 && master.pose(0.0).unwrap().amount < 0.0);
        let mut broken = key.clone();
        broken.detent_angles.pop();
        assert_eq!(broken.pose(0.0), None, "a missing angle poses nothing");
    }

    #[test]
    fn the_pilots_and_copilots_yokes_turn_alike_in_the_built_cockpit() {
        let Some(path) = cockpit() else {
            eprintln!("Skipping the yoke check: trainer180_cockpit.glb is not built");
            return;
        };
        let asset = GlbAsset::load_from_path(&path).unwrap();
        let map = InteractionMap::trainer180();
        let mut joints = JointValues::default();
        joints.set(JointName::Yoke, 45_f32.to_radians());
        map.pose(&mut joints, |channel| (channel == "controls.aileron").then_some(1.0));
        let matrices = asset.evaluate_node_matrices(&joints);
        let up = |name: &str| {
            let index = asset.nodes.iter().position(|node| node.name == name).unwrap();
            matrices[index].y_axis.truncate().normalize()
        };
        let error = up("yoke").dot(up("yoke_right")).clamp(-1.0, 1.0).acos().to_degrees();
        assert!(error < 1e-3, "the yokes disagree by {error} degrees at full roll");
    }

    /// From both the left and right design eye points, every ray through the cockpit's windshield
    /// A-pillars, grab handles, and center post must meet that part strictly before the exterior's
    /// `fuselage_glass` so exterior raindrops and glint never win the depth test over the framing.
    #[test]
    fn windshield_pillars_and_center_post_sit_inside_exterior_glass_from_both_seats() {
        let (Some(cockpit_path), Some(exterior_path)) = (cockpit(), exterior()) else {
            eprintln!("Skipping windshield pillar check: built trainer180 GLBs not found");
            return;
        };
        let cockpit_asset = GlbAsset::load_from_path(&cockpit_path).unwrap();
        let exterior_asset = GlbAsset::load_from_path(&exterior_path).unwrap();
        let rest = JointValues::default();
        let node_tris = |asset: &GlbAsset, name: &str| -> Vec<[Vec3; 3]> {
            let matrices = asset.evaluate_node_matrices(&rest);
            let mut tris = Vec::new();
            for (index, node) in asset.nodes.iter().enumerate() {
                if node.name != name {
                    continue;
                }
                let Some(mesh) = node.mesh_index.and_then(|m| asset.meshes.get(m)) else {
                    continue;
                };
                for primitive in &mesh.primitives {
                    let corner = |i: u32| {
                        primitive
                            .vertices
                            .get(i as usize)
                            .map(|v| matrices[index].transform_point3(Vec3::from(v.position)))
                    };
                    for &[i, j, k] in primitive.indices.as_chunks::<3>().0 {
                        if let (Some(a), Some(b), Some(c)) = (corner(i), corner(j), corner(k)) {
                            tris.push([a, b, c]);
                        }
                    }
                }
            }
            assert!(!tris.is_empty(), "node '{name}' has no triangles");
            tris
        };
        let closest_hit = |ray: Ray, tris: &[[Vec3; 3]]| -> Option<f32> {
            tris.iter().filter_map(|&tri| hit(ray, tri)).reduce(f32::min)
        };

        let glass = node_tris(&exterior_asset, "fuselage_glass");
        let eyes = [("left", Vec3::new(0.02, 0.56, -0.27)), ("right", Vec3::new(0.02, 0.56, 0.27))];
        let parts = [
            "windshield_apillar_left",
            "windshield_apillar_right",
            "apillar_grab_handle_left",
            "apillar_grab_handle_right",
            "windshield_center_post",
        ];

        let mut failures = Vec::new();
        for (seat, eye) in eyes {
            for part_name in parts {
                let tris = node_tris(&cockpit_asset, part_name);
                let mut total = 0usize;
                let mut bad = 0usize;
                let mut min_margin_m = f32::INFINITY;
                for &[a, b, c] in &tris {
                    let centroid = (a + b + c) / 3.0;
                    // Sample centroid, inset vertices, and inset edge midpoints so boundary grazing
                    // rays still hit strictly inside each triangle.
                    let samples = [
                        centroid,
                        a.lerp(centroid, 1e-3),
                        b.lerp(centroid, 1e-3),
                        c.lerp(centroid, 1e-3),
                        a.midpoint(b).lerp(centroid, 1e-3),
                        b.midpoint(c).lerp(centroid, 1e-3),
                        c.midpoint(a).lerp(centroid, 1e-3),
                    ];
                    for sample in samples {
                        let delta = sample - eye;
                        let dist = delta.length();
                        if dist <= 1e-5 {
                            continue;
                        }
                        let ray = Ray { origin: eye, direction: delta / dist };
                        let Some(t_part) = closest_hit(ray, &tris) else { continue };
                        total += 1;
                        if let Some(t_glass) = closest_hit(ray, &glass) {
                            let margin = t_glass - t_part;
                            min_margin_m = min_margin_m.min(margin);
                            if margin <= 0.0 {
                                bad += 1;
                            }
                        }
                    }
                }
                assert!(total > 0, "{seat} eye cast no rays onto {part_name}");
                eprintln!(
                    "windshield fit [{seat:5} eye] {part_name:26}: {bad}/{total} behind glass, min margin {:+.1} mm",
                    min_margin_m * 1000.0
                );
                if bad > 0 {
                    failures.push(format!(
                        "{seat} eye -> {part_name}: {bad}/{total} rays hit exterior glass before part (worst {:+.1} mm)",
                        min_margin_m * 1000.0
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "exterior windshield glass sits in front of cockpit framing:\n{}",
            failures.join("\n")
        );
    }

    fn cockpit() -> Option<std::path::PathBuf> {
        let dir = std::env::var_os("VFS_ASSETS_OUT").map(std::path::PathBuf::from)?;
        Some(dir.join("trainer180").join("trainer180_cockpit.glb")).filter(|path| path.is_file())
    }

    fn exterior() -> Option<std::path::PathBuf> {
        let dir = std::env::var_os("VFS_ASSETS_OUT").map(std::path::PathBuf::from)?;
        Some(dir.join("trainer180").join("trainer180_exterior.glb")).filter(|path| path.is_file())
    }
}
