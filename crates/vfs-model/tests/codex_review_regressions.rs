use vfs_model::{GlbAsset, InteractionMap, JointName, JointValues};

#[test]
fn rudder_followers_respect_the_authored_negative_scale() {
    let map = InteractionMap::trainer180();
    let mut joints = JointValues::default();
    map.pose(&mut joints, |channel| (channel == "controls.rudder").then_some(1.0));
    let right = joints.part("pedal_rudder_right").unwrap().amount;
    let left = joints.part("pedal_rudder_left").unwrap().amount;
    assert!((right + left).abs() < 1e-6, "linked_scale=-1, but right={right}, left={left}");
}

#[test]
fn the_pilot_and_follower_yokes_rotate_together() {
    let path = std::path::PathBuf::from(std::env::var_os("VFS_ASSETS_OUT").expect("built assets"))
        .join("trainer180/trainer180_cockpit.glb");
    let asset = GlbAsset::load_from_path(&path).unwrap();
    let map = InteractionMap::trainer180();
    let mut joints = JointValues::default();
    joints.set(JointName::Yoke, 45_f32.to_radians());
    map.pose(&mut joints, |channel| (channel == "controls.aileron").then_some(1.0));
    let matrices = asset.evaluate_node_matrices(&joints);
    let axis = |name| {
        let index = asset.nodes.iter().position(|node| node.name == name).unwrap();
        matrices[index].y_axis.truncate().normalize()
    };
    let a = axis("yoke");
    let b = axis("yoke_right");
    let dot = a.dot(b).clamp(-1.0, 1.0);
    assert!((1.0 - dot).abs() < 1e-6, "linked_scale=1, but follower angular error={}deg", dot.acos().to_degrees());
}

#[test]
fn built_pedal_roots_move_in_opposite_directions() {
    let path = std::path::PathBuf::from(std::env::var_os("VFS_ASSETS_OUT").unwrap()).join("trainer180/trainer180_cockpit.glb");
    let asset=GlbAsset::load_from_path(&path).unwrap();
    let map=InteractionMap::trainer180();
    let base=asset.evaluate_node_matrices(&JointValues::default());
    let mut joints=JointValues::default();
    map.pose(&mut joints, |channel| (channel=="controls.rudder").then_some(1.0));
    let moved=asset.evaluate_node_matrices(&joints);
    for (name, expected) in [("pedal_rudder_right",0.075_f32),("pedal_copilot_right",0.075),("pedal_rudder_left",-0.075),("pedal_copilot_left",-0.075)] {
        let i=asset.nodes.iter().position(|n| n.name==name).unwrap();
        let dx=moved[i].w_axis.x-base[i].w_axis.x;
        assert!((dx-expected).abs()<1e-6,"{name}: moved{dx}, expected{expected}");
    }
}
