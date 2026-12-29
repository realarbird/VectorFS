
/// THROWAWAY (docs/design/m8-ground-flash-mend.md, "At the size of a real window"): how many pieces a
/// frame draws and has in use, by the size of the picture, on an airport's real heights. No card.
#[cfg(test)]
mod pictures_in_use {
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
    fn pictures_in_use_by_window_size() {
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
                    // Heights of the country round here alone, to spare the memory.
                    let n = f64::from(1_u32 << key.z);
                    let east = ((f64::from(kx) + 0.5) / n * 360.0 - 180.0 - place[1]).abs();
                    let north = ((std::f64::consts::PI * (1.0 - 2.0 * (f64::from(ky) + 0.5) / n)).sinh().atan() / DEG - place[0]).abs();
                    if key.z > 7 && (east > 3.0 || north > 2.2) {
                        continue;
                    }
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
            let pixels_per_radian = h / (2.0 * half_y.tan());
            let mut stand = Stand { built: HashMap::new(), frame: 0, gone_through: Cell::new(0) };
            // The pictures: a piece wants its own; `per_frame` arrive in a frame, the most wanted first.
            let per_frame = 5;
            let pieces_a_frame: usize = var("COUNT_BUILDS").parse().unwrap();
            for rule in var("COUNT_RULES").split(' ') {
                stand.built.clear();
                stand.frame = 0;
                let mut held: HashMap<TileKey, u64> = HashMap::new();
                let mut asked: HashMap<TileKey, u32> = HashMap::new();
                let (mut recent, mut limit) = (0_usize, 1400_usize);
                let mut requests = 0_usize;
                for (part, frames) in [("settling", 2400), ("a minute's standing", 3600), ("looking to the side and back", 900), ("a minute's climb and turn", 3600)] {
                    let (requests0, different0) = (requests, asked.len());
                    let (mut drawn, mut in_use, mut most_held, mut last, mut most_limit) = (0, 0, 0, 0, 0);
                    let mut flying = 0.0;
                    for i in 0..frames {
                        stand.frame += 1;
                        let frame = stand.frame;
                        let step = i % 90;
                        let turned = match (part, step) {
                            ("looking to the side and back", 0..15) => 2 * (step + 1),
                            ("looking to the side and back", 15..45) => 30,
                            ("looking to the side and back", 45..60) => 30 - 2 * (step - 44),
                            ("a minute's climb and turn", _) => i / 40,
                            _ => 0,
                        };
                        if part == "a minute's climb and turn" {
                            flying += 0.9;
                        }
                        let heading = (40.0 + 2.0 * f64::from(turned)) * DEG;
                        let (lat, lon) = (lat0 + flying * 0.7 / 6_370_000.0, lon0 + flying * 0.7 / (6_370_000.0 * lat0.cos()));
                        let here = surface.sample_height(lat, lon).height_ellipsoid;
                        let eye = DVec3::from(to_ecef(lat, lon, here + 3.0 + flying * 0.1));
                        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
                        let forward = (north * heading.cos() + east * heading.sin() + down * 0.05).normalize().as_vec3();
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
                        let mut chosen = Visit::default();
                        for root in roots() {
                            visit(&stand, root, &camera, &mut chosen);
                        }
                        // Under 128 pixels wide (32 steps of 4), the next coarser picture has a dot for each pixel.
                        let own = |key: TileKey, pixels: f64| {
                            if rule.contains("coarser") && pixels < 4.0 && key.z > 0 { vfs_world::stream::ancestor(key, key.z - 1) } else { key }
                        };
                        let of_drawn: Vec<(TileKey, f64)> = chosen.draws.iter().map(|&(key, pixels)| (own(key, pixels), pixels)).collect();
                        // An unbuilt piece stands in the list with the pixels of the one above it.
                        let of_unbuilt: Vec<(TileKey, f64)> = chosen.builds.iter().map(|&(key, pixels)| (own(key, pixels / 2.0), pixels)).collect();
                        // Used today: what a drawn piece shows, its own or the finest above it that's there.
                        for (key, _) in &of_drawn {
                            let best = (0..=key.z).rev().map(|z| vfs_world::stream::ancestor(*key, z)).find(|key| held.contains_key(key));
                            if let Some(used) = best.and_then(|key| held.get_mut(&key)) {
                                *used = frame;
                            }
                        }
                        if !rule.contains("today") {
                            for (key, _) in &of_unbuilt {
                                if let Some(used) = held.get_mut(key) {
                                    *used = frame;
                                }
                            }
                        }
                        let mut missing: HashMap<TileKey, f64> = HashMap::new();
                        for (key, pixels) in of_drawn.iter().chain(&of_unbuilt) {
                            if !held.contains_key(key) {
                                let at = missing.entry(*key).or_insert(*pixels);
                                *at = at.max(*pixels);
                            }
                        }
                        let mut missing: Vec<(TileKey, f64)> = missing.into_iter().collect();
                        missing.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                        for (key, _) in missing.into_iter().take(per_frame) {
                            held.insert(key, frame);
                            *asked.entry(key).or_default() += 1;
                            requests += 1;
                            last = i + 1;
                        }
                        let used = held.values().filter(|used| **used == frame).count();
                        recent = used.max(recent.saturating_sub(2));
                        if rule.contains("follow") {
                            limit = (2 * recent).max(1400);
                        }
                        if let Some(room) = rule.split("room").nth(1) {
                            limit = room.parse().unwrap();
                        }
                        most_limit = most_limit.max(limit);
                        let excess = held.len().saturating_sub(limit);
                        if excess > 0 {
                            let mut by_age: Vec<(u64, TileKey)> = held.iter().map(|(key, used)| (*used, *key)).filter(|(used, key)| used + 2 < frame && key.z > 2).collect();
                            by_age.sort_unstable();
                            for (_, key) in by_age.into_iter().take(excess) {
                                held.remove(&key);
                            }
                        }
                        (drawn, in_use, most_held) = (drawn.max(chosen.draws.len()), in_use.max(used), most_held.max(held.len()));
                        let mut builds: Vec<(TileKey, f64)> = chosen.builds.iter().chain(&chosen.beside).copied().collect();
                        builds.sort_by(|a, b| b.1.total_cmp(&a.1));
                        for (key, _) in builds.into_iter().take(pieces_a_frame) {
                            stand.built.entry(key).or_insert_with(|| {
                                let built = mesh::build(&surface, &floors, key).unwrap();
                                let range = (f64::from(built.min_height), f64::from(built.max_height));
                                (Cell::new(frame), range, Terrain::bounds_between(key, range))
                            });
                        }
                        let excess = stand.built.len().saturating_sub(12_000);
                        if excess > 0 {
                            for key in let_go(stand.built.iter().map(|(key, (used, ..))| (*key, used.get())), frame, excess) {
                                stand.built.remove(&key);
                            }
                        }
                    }
                    println!(
                        "{size}, {rule}, {part}: {drawn} drawn, {in_use} pictures in use, {most_held} held ({} MB plain, {} MB at 1 byte a dot), limit {most_limit}; {} asked for, {} of them new; the last at {:.0} s of {}",
                        most_held * 350 / 1000, most_held * 87 / 1000, requests - requests0, asked.len() - different0, f64::from(last) / 60.0, frames / 60
                    );
                }
            }
        }
    }
}
