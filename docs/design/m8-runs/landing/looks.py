"""Adds gate GN1's ten looks to the timing build (docs/design/m8-ground-pieces.md): VFS_HITCH_LOOKS=1. On the spot, 500 ft up:
30 s still, then ten times 60 degrees, as in limit.rs, to a side in half a second, 2 s there, back in half a second, 2 s there. Left and right in turn. Then GN3's climb to 3,000 m over the field."""
p="crates/vfs-app/src/hitches.rs"; t=open(p).read()
a='            if var("VFS_HITCH_SPIN", 0.0) > 0.0 && t >= up {\n'; assert t.count(a)==1
t=t.replace(a,'''            if var("VFS_HITCH_LOOKS", 0.0) > 0.0 && t >= up {
                const LOOKS: [&str; 10] = ["look 1", "look 2", "look 3", "look 4", "look 5", "look 6", "look 7", "look 8", "look 9", "look 10"];
                let s = t - up - 30.0;
                let (n, into) = ((s / 5.0).floor(), s.rem_euclid(5.0));
                let side = if (n as i64) % 2 == 0 { -60.0 } else { 60.0 };
                let (turned, phase) = if s < 0.0 { (0.0, "over the city") } else { (side * ((into * 2.0).min(1.0) - ((into - 2.5) * 2.0).clamp(0.0, 1.0)), LOOKS[(n as usize).min(9)]) };
                let i = ((up / 0.01) as usize).min(self.path.len() - 1);
                let last = Pose { heading: self.path[i - 1].heading + f64::to_radians(turned), pitch: 0.0, roll: 0.0, speed: 0.0, climb: 0.0, phase, ..self.path[i - 1] };
                *self.path.last_mut().unwrap() = last;
                if s > 49.9 {
                    // Gate GN3's climb: straight on at 120 kt and 20 m/s, to 3,000 m over the field.
                    let (c, b) = (s - 49.9, self.path[i - 1]);
                    let on = 120.0 * KT * c / EARTH;
                    *self.path.last_mut().unwrap() = Pose { lat: b.lat + on * b.heading.cos(), lon: b.lon + on * b.heading.sin() / b.lat.cos(), up: b.up + 20.0 * c, pitch: 0.15, roll: 0.0, speed: 120.0 * KT, climb: 20.0, phase: "climbing", ..b };
                    if b.up + 20.0 * c > 3000.0 { break; }
                }
                continue;
            }
'''+a); open(p,"w").write(t)

p="crates/vfs-terrain/src/lib.rs"; t=open(p).read()
a="        self.falls.above[0] = Falls::above(visit.draws.iter().map(|d| d.0));\n"; assert t.count(a)==1
t=t.replace(a,"""        // Nodes that wait for finer ground, as limit.rs counts them; and those of them that wait for a node there was before.
        let waits: Vec<TileKey> = visit.draws.iter().filter(|(k, pixels)| k.z < MAX_ZOOM && *pixels > SPLIT_PIXELS).map(|d| d.0).collect();
        let had = |k: &&TileKey| children(**k).iter().any(|c| !self.meshes.contains_key(c) && self.falls.gone.contains_key(c));
        vfs_render::hitch::count("waits", waits.len() as f64);
        vfs_render::hitch::count("waits for one it had", waits.iter().filter(had).count() as f64);
"""+a); open(p,"w").write(t)
