use vfs_bake::detail::{self, Config, Rgb, SIZE};

/// A square RGB image `side` across from `pixel(x, y)`.
fn image(side: u32, pixel: impl Fn(u32, u32) -> [u8; 3]) -> Rgb {
    let pixels = (0..side * side).flat_map(|i| pixel(i % side, i / side)).collect();
    Rgb { width: side, height: side, pixels }
}
/// An OpenGL normal map pointing straight up.
fn flat(side: u32) -> Rgb {
    image(side, |_, _| [128, 128, 255])
}
fn texel(layer: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * SIZE + x) * 4) as usize;
    layer[at..at + 4].try_into().unwrap()
}

#[test]
fn a_layer_keeps_the_structure_and_drops_the_colour() {
    // Two greys in stripes 4 pixels wide at 1024, which halving to 512 keeps as stripes 2 wide.
    let (dark, light) = ([60, 60, 60], [180, 180, 180]);
    let color = image(1024, |x, _| if (x / 4) % 2 == 0 { dark } else { light });
    let layer = detail::layer(&color, &flat(1024)).unwrap();
    let ratios: Vec<f64> = layer.chunks(4).map(|p| f64::from(p[0]) / 128.0).collect();
    let mean = ratios.iter().sum::<f64>() / ratios.len() as f64;
    assert!((mean - 1.0).abs() < 0.01, "the ratio's mean is one: {mean}");
    let (low, high) = (texel(&layer, 0, 0)[0], texel(&layer, 2, 0)[0]);
    assert!(low < 64 && high > 192, "stripes kept: {low} and {high}");
    // A colour with the same luminance pattern gives the same layer: only structure is kept.
    let tinted = image(1024, |x, _| if (x / 4) % 2 == 0 { [90, 50, 40] } else { [255, 160, 150] });
    let other = detail::layer(&tinted, &flat(1024)).unwrap();
    assert!(texel(&other, 0, 0)[0] < 64 && texel(&other, 2, 0)[0] > 192);
    // A flat normal is 128, 128: no tilt.
    assert!(layer.chunks(4).all(|p| p[1] == 128 && p[2] == 128 && p[3] == 255));
}

#[test]
fn a_tilted_normal_keeps_its_east_and_north() {
    // Tilted towards the image's right (east) by about 0.6 and up (north) by about 0.3.
    let normal = image(512, |_, _| [204, 166, 225]);
    let layer = detail::layer(&image(512, |_, _| [128, 128, 128]), &normal).unwrap();
    let [_, x, y, _] = texel(&layer, 10, 10);
    let (x, y) = (f64::from(x) / 128.0 - 1.0, f64::from(y) / 128.0 - 1.0);
    assert!((x - 0.6).abs() < 0.05 && (y - 0.3).abs() < 0.05, "{x} {y}");
    // Mips keep the tilt of a uniform tilt, and every level is there down to 1x1.
    let chain = detail::mips(layer);
    assert_eq!(chain.len(), 10);
    assert_eq!(chain.last().unwrap().len(), 4);
    let last = chain.last().unwrap();
    assert!((i32::from(last[1]) - i32::from(texel(&chain[0], 0, 0)[1])).abs() <= 1);
}

#[test]
fn images_that_would_not_tile_or_match_are_refused() {
    let wide = Rgb { width: 1024, height: 512, pixels: vec![128; 1024 * 512 * 3] };
    assert!(detail::layer(&wide, &wide).is_err(), "2 to 1 would stretch or break the tiling");
    assert!(detail::layer(&image(768, |_, _| [1, 2, 3]), &flat(768)).is_err(), "not a multiple of 512");
    assert!(detail::layer(&image(1024, |_, _| [9, 9, 9]), &flat(512)).is_err(), "sizes differ");
    assert!(detail::layer(&image(512, |_, _| [0, 0, 0]), &flat(512)).is_err(), "black has no mean");
}

#[test]
fn the_texture_is_an_rgba8_array_with_every_mip() {
    let layers: Vec<(String, Vec<u8>)> = ["one", "two", "three"]
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let grey = 60 + 40 * i as u8;
            let color = image(512, move |x, y| if (x + y) % 2 == 0 { [grey; 3] } else { [grey / 2; 3] });
            (name.to_string(), detail::layer(&color, &flat(512)).unwrap())
        })
        .collect();
    let bytes = detail::bake(&layers).unwrap();
    let reader = ktx2::Reader::new(&bytes).unwrap();
    let header = reader.header();
    assert_eq!(header.format, Some(ktx2::Format::R8G8B8A8_UNORM));
    assert_eq!(
        (header.pixel_width, header.pixel_height, header.layer_count, header.level_count),
        (SIZE, SIZE, 3, 10)
    );
    let levels: Vec<_> = reader.levels().collect();
    assert_eq!(levels[0].data.len(), (SIZE * SIZE * 4 * 3) as usize);
    assert_eq!(levels[9].data.len(), 4 * 3, "one texel a layer at the last");
    // Each layer's last mip is its mean: one, as every layer's ratio averages one.
    for layer in levels[9].data.chunks(4) {
        assert!((i32::from(layer[0]) - 128).abs() <= 2, "{layer:?}");
    }
    let names = reader
        .key_value_data()
        .find(|(key, _)| *key == "vfs.layers")
        .map(|(_, value)| String::from_utf8_lossy(value).trim_end_matches('\0').to_owned());
    assert_eq!(names.as_deref(), Some("one,two,three"));
    assert!(detail::bake(&[]).is_err());
}

/// The sets the terrain uses: one layer for every WorldCover class but water and no data, each
/// class once, every set pinned.
#[test]
fn the_terrain_sets_cover_every_land_class_once() {
    let text =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets-src/terrain/detail.toml"))
            .unwrap();
    let config = Config::parse(&text).unwrap();
    assert_eq!(config.layer.len(), 8);
    let mut classes: Vec<u8> = config.layer.iter().flat_map(|l| l.classes.iter().copied()).collect();
    classes.sort_unstable();
    use vfs_world::landcover::class::*;
    assert_eq!(classes, [TREE, SHRUB, GRASS, CROP, BUILT, BARE, SNOW, WETLAND, MANGROVE, MOSS]);
    for layer in &config.layer {
        assert!(
            layer.sha256.len() == 64 && layer.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "{}",
            layer.asset
        );
        assert!(layer.bytes > 0 && !layer.name.is_empty());
    }
    assert_eq!(config.layer[0].name, "grass", "the order is vfs-terrain's DETAIL_LAYERS");
}
