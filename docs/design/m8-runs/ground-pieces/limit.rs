
/// THROWAWAY (docs/design/m8-ground-flash-mend.md, "At the size of a real window"): how many pieces a
/// frame draws and has in use, by the size of the picture, on an airport's real heights. No card.
#[cfg(test)]
mod window_size {
    use super::*;
    use vfs_core::geodesy::{ned_basis, to_ecef};
    use vfs_core::math::DEG;
    use vfs_world::geoid::Geoid;
    use vfs_world::tiles::TerrainTile;

    struct Stand {
        built: HashMap<TileKey, (Cell<u64>, (f64, f64), (DVec3, f64))>,
        frame: u64,
        gone_through: Cell<usize>,
    }

    impl Pieces for Stand {
        fn built(&self, key: TileKey) -> bool {
            self.built.get(&key).inspect(|(used, ..)| used.set(self.frame)).is_some()
        }
        fn current(&self, key: TileKey) -> bool {
            self.gone_through.set(self.gone_through.get() + 1);
            self.built(key)
        }
        fn bounds(&self, key: TileKey) -> (DVec3, f64) {
            if let Some((.., bounds)) = self.built.get(&key) {
                return *bounds;
            }
            let range = (0..=key.z)
                .rev()
                .find_map(|z| self.built.get(&vfs_world::stream::ancestor(key, z)))
                .map_or(ANY_HEIGHT, |(_, range, _)| *range);
            Terrain::bounds_between(key, range)
        }
    }

    #[derive(Default, Clone, Copy)]
    struct Most {
        drawn: usize,
        casters: usize,
        through: usize,
        used: usize,
        built: usize,
    }

    #[test]
    #[ignore = "needs a cache of heights"]
    fn pieces_in_use_by_window_size() {
        let var = |name: &str| std::env::var(name).unwrap();
        let place: Vec<f64> = var("COUNT_AT").split(',').map(|v| v.parse().unwrap()).collect();
        let (lat0, lon0) = (place[0] * DEG, place[1] * DEG);
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let mut surface =
            SurfaceSnapshot::new(Arc::new(Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap()));
        let mut tiles = 0;
        let root = std::path::PathBuf::from(var("COUNT_CACHE")).join("terrarium");
        for z in std::fs::read_dir(&root).unwrap().flatten() {
            for x in std::fs::read_dir(z.path()).unwrap().flatten() {
                for y in std::fs::read_dir(x.path()).unwrap().flatten() {
                    let n = |e: &std::fs::DirEntry| e.file_name().to_str().and_then(|n| n.parse::<u32>().ok());
                    let (Some(kz), Some(kx), Some(ky)) = (n(&z), n(&x), n(&y)) else { continue };
                    let key = TileKey { z: kz as u8, x: kx, y: ky };
                    let bytes = std::fs::read(y.path()).unwrap();
                    if let Ok(tile) = TerrainTile::from_png_mended(key, &bytes) {
                        surface.insert_tile(Arc::new(tile)).unwrap();
                        tiles += 1;
                    }
                }
            }
        }
        let floors = WaterFloors::new();
        let ground = surface.sample_height(lat0, lon0).height_ellipsoid;
        println!("{tiles} tiles of heights; the ground is at {ground:.0} m");
        for size in var("COUNT_SIZES").split(' ') {
            let (w, h) = size.split_once('x').unwrap();
            let (w, h): (f64, f64) = (w.parse().unwrap(), h.parse().unwrap());
            let (half_y, aspect) = (25.0 * DEG, w / h);
            let half_x = (half_y.tan() * aspect).atan();
            let half_diagonal = ((half_y.tan() * (1.0 + aspect * aspect).sqrt()).atan()) as f32;
            let pixels_per_radian = h / (2.0 * half_y.tan());
            let mut stand = Stand { built: HashMap::new(), frame: 0, gone_through: Cell::new(0) };
            let mut caster_builds: Vec<TileKey> = Vec::new();
            let mut drawn_last: HashMap<TileKey, u64> = HashMap::new();
            // Settling 60, then ten looks 60 degrees to the side and back at 900 m, each way 15 frames and 15 held.
            let old = std::env::var("COUNT_OLD").is_ok();
            let rule = var("COUNT_BUDGET");
            let mut budget: usize = rule.parse().unwrap_or(4000);
            let (mut lowest, mut highest, mut going) = (usize::MAX, 0, Vec::new());
            let rate: u32 = std::env::var("COUNT_RATE").map_or(60, |v| v.parse().unwrap());
            let mut clock = std::time::Instant::now();
            let mut follows = room::Room::new(4_000..=12_000, clock);
            let (mut made, mut falls, mut waits, mut most_waits) = (0, 0, 0, 0);
            let mut replaced: HashSet<TileKey> = HashSet::new();
            for (part, frames) in [("settling", 420), ("looking to the side and back", 600), ("120 frames at the sky, then 180 at the ground, twice", 600), ("flying on for a minute at 120 kt", 3600)] {
                (made, falls, waits, most_waits) = (0, 0, 0, 0);
                let mut most = Most::default();
                let mut print = 0xcbf2_9ce4_8422_2325_u64;
                let mut note = |what: u64, key: TileKey| {
                    for v in [what, u64::from(key.z), u64::from(key.x), u64::from(key.y)] {
                        print = (print ^ v).wrapping_mul(0x100_0000_01b3);
                    }
                };
                let mut time = Vec::new();
                for i in 0..frames {
                    stand.frame += 1;
                    let frame = stand.frame;
                    let step = i % 60;
                    let turned = match (part, step) {
                        ("settling", _) | (_, 45..) => 0,
                        ("120 frames at the sky, then 180 at the ground, twice", _) => 0,
                        ("flying on for a minute at 120 kt", _) => 0,
                        (_, 0..15) => 2 * (step + 1),
                        (_, 15..30) => 30,
                        _ => 30 - 2 * (step - 29),
                    };
                    let flown = 300;
                    let (heading, flown) = ((40.0 + 2.0 * f64::from(turned)) * DEG, f64::from(flown));
                    let on = if part.starts_with("flying") { 61.7 / 60.0 * f64::from(i) } else { 0.0 };
                    let lat = lat0 + (40.0 * flown * 0.7 + on * 0.766) / 6_370_000.0;
                    let lon = lon0 + (40.0 * flown * 0.7 + on * 0.643) / (6_370_000.0 * lat0.cos());
                    let here = surface.sample_height(lat, lon).height_ellipsoid;
                    let eye = DVec3::from(to_ecef(lat, lon, (here + 3.0).max(ground + 3.0 * (1.0 + flown))));
                    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
                    let pitch = if part.starts_with("120") && i % 300 < 120 { -3.0 } else { 0.05 };
                    let forward = (north * heading.cos() + east * heading.sin() + down * pitch).normalize().as_vec3();
                    let sun = (-north * 0.7 - down * 0.6 + east * 0.3).normalize().as_vec3();
                    let right = forward.cross((-down).as_vec3()).normalize();
                    let up = right.cross(forward);
                    let side = |across: glam::Vec3, half: f64| {
                        (forward * half.sin() as f32 + across * half.cos() as f32).extend(0.0)
                    };
                    let camera = Camera {
                        eye,
                        planes: [side(right, half_x), side(-right, half_x), side(up, half_y), side(-up, half_y)],
                        pixels_per_radian,
                        horizon: (eye.length() > OCCLUDER_RADIUS)
                            .then(|| (eye.length_squared() - OCCLUDER_RADIUS * OCCLUDER_RADIUS).sqrt()),
                    };
                    let begun = std::time::Instant::now();
                    let mut chosen = Visit::default();
                    stand.gone_through.set(0);
                    for root in roots() {
                        visit(&stand, root, &camera, &mut chosen);
                    }
                    most.through = most.through.max(stand.gone_through.get());
                    let wants = std::mem::take(&mut caster_builds);
                    let drawn: HashMap<TileKey, u32> = chosen.draws.iter().map(|(key, _)| (*key, 0)).collect();
                    let waiting: Vec<TileKey> = (chosen.draws.iter())
                        .filter(|(key, pixels)| key.z < MAX_ZOOM && *pixels > SPLIT_PIXELS)
                        .map(|(key, _)| *key)
                        .collect();
                    waits += usize::from(!waiting.is_empty());
                    most_waits = most_waits.max(waiting.len());
                    falls += usize::from(waiting.iter().any(|key| replaced.contains(key)));
                    replaced = ancestors_of(&drawn);
                    let mut extras: HashSet<TileKey> = HashSet::new();
                    for (c, far) in vfs_render::CASCADE_SPLITS.iter().enumerate() {
                        let near = if c == 0 { 0.5 } else { vfs_render::CASCADE_SPLITS[c - 1] };
                        let (matrix, texel) = vfs_render::cascade(eye, forward, sun, near, *far, half_diagonal);
                        let volume = CasterVolume { eye, matrix, texel: f64::from(texel) };
                        let node = |key: TileKey| caster_node(&stand, key);
                        let (receivers, above) = if c == 0 {
                            (drawn.clone(), ancestors_of(&drawn))
                        } else {
                            cascade_receivers(eye, CASTER_SPLIT_MARGIN * f64::from(near), &drawn, &node)
                        };
                        let selected = select_casters(&volume, &receivers, &above, &node);
                        extras.extend(selected.receivers.iter().chain(&selected.extras).filter(|k| !drawn.contains_key(k)));
                        caster_builds.extend_from_slice(&selected.wants);
                    }
                    time.push(begun.elapsed().as_secs_f64() * 1e3);
                    let used = stand.built.values().filter(|(used, ..)| used.get() + 1 >= frame).count();
                    most.drawn = most.drawn.max(drawn.len());
                    most.casters = most.casters.max(drawn.len() + extras.len());
                    most.used = most.used.max(used);
                    let mut builds: Vec<(TileKey, f64)> = chosen.builds.iter().chain(&chosen.beside).copied().collect();
                    builds.sort_by(|a, b| b.1.total_cmp(&a.1));
                    // As the game counts them: before this frame's building.
                    let now = stand.built.values().filter(|(used, ..)| used.get() == frame).count();
                    let mut room = 12;
                    for key in builds.iter().map(|(key, _)| *key).chain(wants) {
                        if room == 0 {
                            break;
                        }
                        if !stand.built.contains_key(&key) {
                            note(frame * 2, key);
                        }
                        stand.built.entry(key).or_insert_with(|| {
                            (room, made) = (room - 1, made + 1);
                            drawn_last.insert(key, frame);
                            let built = mesh::build(&surface, &floors, key).unwrap();
                            let range = (f64::from(built.min_height), f64::from(built.max_height));
                            (Cell::new(frame), range, Terrain::bounds_between(key, range))
                        });
                    }
                    if old {
                        drawn_last.extend(drawn.keys().chain(&extras).map(|key| (*key, frame)));
                    }
                    if rule == "follow" {
                        clock += std::time::Duration::from_secs(1) / rate;
                        budget = follows.next(now, clock);
                    }
                    (lowest, highest) = (lowest.min(budget), highest.max(budget));
                    let before = stand.built.len();
                    let started = std::time::Instant::now();
                    let excess = stand.built.len().saturating_sub(budget);
                    if excess > 0 && old {
                        let mut by_age: Vec<(u64, TileKey)> = (stand.built.keys())
                            .map(|key| (drawn_last.get(key).copied().unwrap_or(0), *key))
                            .filter(|(at, key)| at + 2 < frame && key.z > ROOT_ZOOM)
                            .collect();
                        by_age.sort_unstable();
                        for (_, key) in by_age.into_iter().take(excess) {
                            stand.built.remove(&key);
                        }
                    } else if excess > 0 {
                        for key in let_go(stand.built.iter().map(|(key, (used, ..))| (*key, used.get())), frame, excess) {
                            note(frame * 2 + 1, key);
                            stand.built.remove(&key);
                        }
                    }
                    if before > budget {
                        going.push(started.elapsed().as_secs_f64() * 1e3);
                    }
                    most.built = most.built.max(stand.built.len());
                }
                going.sort_by(f64::total_cmp);
                let let_go = going.get(going.len() / 2).map_or(0.0, |v| *v);
                println!(
                    "{size}, limit {rule}, {part}: {made} built, {waits} of {frames} frames waiting, {most_waits} pieces at most, {falls} falls; limit {lowest} to {highest}, {} kept ({} MB); letting go in {} frames, {let_go:.2} ms in the middle, {:.2} at worst; print {print:016x}",
                    most.built, most.built * 39 / 1000, going.len(), going.last().map_or(0.0, |v| *v)
                );
                (lowest, highest) = (usize::MAX, 0);
                going.clear();
            }
        }
    }
}
