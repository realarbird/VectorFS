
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
            // Settling 40, a turn on the ground 180, a flight north-east 300 with a climb to 900 m, a turn 180.
            for (part, frames) in [("standing", 40), ("turning on the ground", 180), ("flying", 300), ("turning at 900 m", 180)] {
                let mut most = Most::default();
                let mut time = Vec::new();
                for i in 0..frames {
                    stand.frame += 1;
                    let frame = stand.frame;
                    let (flown, turned) = match part {
                        "standing" => (0, 0),
                        "turning on the ground" => (0, i + 1),
                        "flying" => (i + 1, 0),
                        _ => (300, i + 1),
                    };
                    let (heading, flown) = ((40.0 + 2.0 * f64::from(turned)) * DEG, f64::from(flown));
                    let lat = lat0 + 40.0 * flown * 0.7 / 6_370_000.0;
                    let lon = lon0 + 40.0 * flown * 0.7 / (6_370_000.0 * lat0.cos());
                    let here = surface.sample_height(lat, lon).height_ellipsoid;
                    let eye = DVec3::from(to_ecef(lat, lon, (here + 3.0).max(ground + 3.0 * (1.0 + flown))));
                    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
                    let forward = (north * heading.cos() + east * heading.sin() + down * 0.05).normalize().as_vec3();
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
                    for key in chosen.builds.iter().chain(&chosen.beside).map(|(key, _)| *key).chain(wants) {
                        stand.built.entry(key).or_insert_with(|| {
                            let built = mesh::build(&surface, &floors, key).unwrap();
                            let range = (f64::from(built.min_height), f64::from(built.max_height));
                            (Cell::new(frame), range, Terrain::bounds_between(key, range))
                        });
                    }
                    let excess = stand.built.len().saturating_sub(MESH_BUDGET);
                    if excess > 0 {
                        for key in let_go(stand.built.iter().map(|(key, (used, ..))| (*key, used.get())), frame, excess) {
                            stand.built.remove(&key);
                        }
                    }
                    most.built = most.built.max(stand.built.len());
                }
                time.sort_by(f64::total_cmp);
                println!(
                    "{size} {part}: at most {} drawn, {} with the shadows' own, {} gone through, {} in use, {} kept after letting go; choosing {:.1} ms in the middle",
                    most.drawn, most.casters, most.through, most.used, most.built, time[time.len() / 2]
                );
            }
        }
    }
}
