use super::*;
use crate::vector::testing::*;
fn field(out: &mut Vec<u8>, tag: u32, bytes: &[u8]) {
    prost::encoding::encode_key(tag, prost::encoding::WireType::LengthDelimited, out);
    prost::encoding::encode_varint(bytes.len() as u64, out);
    out.extend(bytes);
}
fn tile(l: &Layer) -> Vec<u8> {
    let mut b = Vec::new();
    field(&mut b, 3, &l.encode_to_vec());
    b
}
fn selected(name: &str, kind: u32, geometry: Vec<u32>) -> Layer {
    Layer {
        name: Some(name.into()),
        version: Some(2),
        extent: Some(4096),
        features: vec![
            Feature { id: Some(u64::MAX), tags: Vec::new(), kind: Some(kind), geometry }.encode_to_vec(),
        ],
        ..Layer::default()
    }
}
fn decode(b: &[u8]) -> Result<VectorTile> {
    decode_tile(key(), "fixture", b)
}
fn zz(n: i32) -> u32 {
    ((n << 1) ^ (n >> 31)) as u32
}
fn ring(out: &mut Vec<u32>, cursor: &mut (i32, i32), p: &[(i32, i32)]) {
    out.extend([9, zz(p[0].0 - cursor.0), zz(p[0].1 - cursor.1), ((p.len() - 1) as u32) << 3 | 2]);
    *cursor = p[0];
    for q in &p[1..] {
        out.extend([zz(q.0 - cursor.0), zz(q.1 - cursor.1)]);
        *cursor = *q;
    }
    out.push(15);
}
#[test]
fn real_kbos_counts_hash_geometry_and_retained_attributes() {
    assert_eq!(hash(FIXTURE), "bb1b81b2460c38672e9e8271c2fa5c3bac3bc533200b44501549a2674cf587fd");
    let start = std::time::Instant::now();
    let t = decode(FIXTURE).unwrap();
    assert_eq!((t.buildings.len(), t.water.len(), t.landuse.len(), t.aeroways.len()), (2, 1, 2, 117));
    assert_eq!(t.dropped_features, 0);
    assert_eq!(t.buildings[0].id, Some(295302100));
    assert_eq!(t.buildings[0].attributes.render_height, Some(5.0));
    assert_eq!(t.buildings[1].attributes.render_height, Some(15.0));
    assert_eq!(t.buildings[0].attributes.render_min_height, Some(0.0));
    let Geometry::Polygons(p) = &t.buildings[0].geometry else { panic!() };
    assert_eq!(p[0].exterior[0], Point { x: -64, y: 1867 });
    assert_eq!(t.aeroways[0].id, Some(48241142));
    assert_eq!(t.aeroways[0].attributes.reference.as_deref(), Some("15R/33L"));
    let Geometry::Lines(lines) = &t.aeroways[0].geometry else { panic!() };
    assert_eq!(lines[0][0], Point { x: 8, y: 562 });
    assert_eq!(t.landuse[1].id, Some(15330439290));
    // The airport's grass, its wetlands and the beach by it.
    let cover =
        |class: &str| t.landcover.iter().filter(|f| f.attributes.class.as_deref() == Some(class)).count();
    assert_eq!((t.landcover.len(), cover("grass"), cover("wetland"), cover("sand")), (68, 60, 6, 2));
    assert!(t.landcover.iter().all(|f| matches!(f.geometry, Geometry::Polygons(_))));
    assert_eq!(t.landcover.iter().filter(|f| f.attributes.subclass.as_deref() == Some("beach")).count(), 2);
    assert_eq!(t.water[0].attributes.class.as_deref(), Some("ocean"));
    let kinds = t.aeroways.iter().fold([0; 3], |mut counts, f| {
        counts[match f.geometry {
            Geometry::Points(_) => 0,
            Geometry::Lines(_) => 1,
            Geometry::Polygons(_) => 2,
        }] += 1;
        counts
    });
    assert_eq!(kinds, [21, 94, 2]);
    assert!(
        t.buildings.iter().all(|f| f.extent == 4096 && f.attributes.render_height.is_none_or(f64::is_finite))
    );
    assert!(t.aeroways.iter().any(|f| f.attributes.class.as_deref() == Some("taxiway")));
    // The tile's roads and paths: 22 lines, one a footbridge.
    assert_eq!(t.transportation.len(), 22);
    assert!(t.transportation.iter().all(|f| matches!(f.geometry, Geometry::Lines(_))));
    let class =
        |c: &str| t.transportation.iter().filter(|f| f.attributes.class.as_deref() == Some(c)).count();
    assert_eq!(
        (class("path"), class("service"), class("minor"), class("tertiary"), class("pier")),
        (8, 6, 6, 1, 1)
    );
    assert_eq!(
        t.transportation.iter().filter(|f| f.attributes.brunnel.as_deref() == Some("bridge")).count(),
        1
    );
    assert_eq!(
        t.transportation.iter().filter(|f| f.attributes.service.as_deref() == Some("driveway")).count(),
        1
    );
    // Five one way along their lines, four paved and three unpaved.
    let oneway: Vec<i8> = t.transportation.iter().map(|f| f.attributes.oneway).filter(|o| *o != 0).collect();
    assert_eq!(oneway, [1; 5]);
    let surface =
        |s: &str| t.transportation.iter().filter(|f| f.attributes.surface.as_deref() == Some(s)).count();
    assert_eq!((surface("paved"), surface("unpaved")), (4, 3));
    eprintln!(
        "KBOS decode: {} PBF bytes, {} accounted decoded bytes, {:?}",
        FIXTURE.len(),
        t.decoded_bytes,
        start.elapsed()
    );
    assert!(t.decoded_bytes < MAX_RESIDENT_BYTES / 81);
}
#[test]
fn polygon_holes_multiple_exteriors_nondefault_extent_and_buffered_coords() {
    let mut commands = Vec::new();
    let mut cursor = (0, 0);
    ring(&mut commands, &mut cursor, &[(-5, -5), (100, -5), (100, 100), (-5, 100)]);
    ring(&mut commands, &mut cursor, &[(10, 10), (10, 20), (20, 20), (20, 10)]);
    ring(&mut commands, &mut cursor, &[(200, 200), (220, 200), (220, 220), (200, 220)]);
    let mut l = selected("building", 3, commands);
    l.extent = Some(256);
    let t = decode(&tile(&l)).unwrap();
    assert_eq!(t.buildings[0].id, Some(u64::MAX));
    assert_eq!(t.buildings[0].extent, 256);
    let Geometry::Polygons(p) = &t.buildings[0].geometry else { panic!() };
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].holes.len(), 1);
    assert_eq!(p[0].exterior[0], Point { x: -5, y: -5 });
}
#[test]
fn scalar_variants_missing_id_and_unknown_fields() {
    for v in [
        Value { float: Some(12.5), ..Value::default() },
        Value { double: Some(12.5), ..Value::default() },
        Value { int: Some(12), ..Value::default() },
        Value { uint: Some(12), ..Value::default() },
        Value { sint: Some(-12), ..Value::default() },
    ] {
        let mut l = selected("aeroway", 1, vec![9, 0, 0]);
        l.keys = vec!["unused".into()];
        l.values = vec![v.encode_to_vec()];
        let mut f = Feature::decode(l.features[0].as_slice()).unwrap();
        f.id = None;
        f.tags = vec![0, 0];
        l.features[0] = f.encode_to_vec();
        let t = decode(&tile(&l)).unwrap();
        assert!(t.aeroways[0].id.is_none());
    }
    let mut l = selected("aeroway", 1, vec![9, 0, 0]);
    l.keys = vec!["class".into()];
    l.values = vec![Value { string: Some("future-class".into()), ..Value::default() }.encode_to_vec()];
    let mut f = Feature::decode(l.features[0].as_slice()).unwrap();
    f.tags = vec![0, 0];
    l.features[0] = f.encode_to_vec();
    let t = decode(&tile(&l)).unwrap();
    assert_eq!(t.aeroways[0].attributes.class.as_deref(), Some("future-class"));
    assert!(decode(&[]).unwrap().aeroways.is_empty());
    let mut b = tile(&Layer { name: Some("ignored".into()), ..Layer::default() });
    field(&mut b, 44, b"arbitrary");
    assert!(decode(&b).is_ok());
    assert!(
        value(&Value { boolean: Some(true), ..Value::default() }.encode_to_vec()).unwrap().boolean.unwrap()
    );
}
#[test]
fn structural_limits_are_preflighted_before_allocation() {
    let base = selected("aeroway", 1, vec![9, 0, 0]);
    for l in [
        Layer { features: vec![Vec::new(); 65537], ..base.clone() },
        Layer { keys: vec![String::new(); 4097], ..base.clone() },
        Layer { values: vec![Vec::new(); 65537], ..base.clone() },
        Layer { keys: vec!["x".repeat(4097)], ..base.clone() },
        Layer { extent: Some(0), ..base.clone() },
        Layer { extent: Some((1 << 20) + 1), ..base.clone() },
        Layer { version: None, ..base.clone() },
        Layer { version: Some(1), ..base.clone() },
    ] {
        assert!(decode(&tile(&l)).is_err());
    }
    let mut b = Vec::new();
    for _ in 0..65 {
        field(&mut b, 3, &Layer { name: Some("other".into()), ..Layer::default() }.encode_to_vec());
    }
    assert!(matches!(decode(&b), Err(VectorError::Limit("layers"))));
    for tags in [vec![0], vec![0, 0], vec![0; 258]] {
        let mut l = base.clone();
        let mut f = Feature::decode(l.features[0].as_slice()).unwrap();
        f.tags = tags;
        l.features[0] = f.encode_to_vec();
        assert!(decode(&tile(&l)).is_err());
    }
    assert!(value(&Value { int: Some(1), uint: Some(1), ..Value::default() }.encode_to_vec()).is_err());
    assert!(value(&Value { double: Some(f64::NAN), ..Value::default() }.encode_to_vec()).is_err());
    assert!(decode(&vec![0; MAX_PBF_BYTES + 1]).is_err());
}
#[test]
fn invalid_command_order_overflow_and_resource_amplification() {
    for (kind, c) in [
        (1, vec![0]),
        (1, vec![15]),
        (1, vec![9, 0]),
        (2, vec![10, 0, 0]),
        (2, vec![9, 0, 0]),
        (3, vec![9, 0, 0, 18, 2, 0, 0, 2]),
        (3, vec![9, 0, 0, 18, 2, 0, 0, 2, 31]),
        (1, vec![9, zz(65537), 0]),
        (1, vec![9, u32::MAX, 0]),
    ] {
        assert!(decode(&tile(&selected("aeroway", kind, c))).is_err());
    }
    let mut commands = vec![((MAX_COORDINATES as u32 + 1) << 3) | 1];
    commands.resize(1 + (MAX_COORDINATES + 1) * 2, 0);
    assert!(decode(&tile(&selected("aeroway", 1, commands))).is_err());
    let mut n = MAX_COORDINATES - 1;
    assert!(geometry(1, &[17, 0, 0, 0, 0], 4096, &mut n).is_err());
    let mut c = Vec::new();
    let mut cursor = (0, 0);
    ring(&mut c, &mut cursor, &[(0, 0), (0, 10), (10, 10), (10, 0)]);
    assert!(decode(&tile(&selected("building", 3, c))).is_err());
}
#[test]
fn malformed_protobuf_and_sampled_truncations_never_panic() {
    for b in [&[0_u8][..], &[0x1a, 0xff][..], &[0x1b][..], &[0x1a, 1, 0][..], &[0xff; 11][..]] {
        assert!(decode(b).is_err());
    }
    for i in (0..FIXTURE.len()).step_by(137) {
        let _ = decode(&FIXTURE[..i]);
    }
    let mut random = 42_u64;
    for _ in 0..1024 {
        random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
        let mut b = FIXTURE.to_vec();
        let i = random as usize % b.len();
        b[i] ^= (random >> 32) as u8;
        let _ = decode(&b);
    }
}

// Kept separate so /usr/bin/time can measure this executable with only these adversarial
// inputs. The fixture constructor emits compact bytes, not a Vec of heap message objects.
#[test]
fn adversarial_empty_children_memory_probe() {
    for tag in [2, 4] {
        let mut raw =
            Layer { name: Some("aeroway".into()), version: Some(2), extent: Some(4096), ..Layer::default() }
                .encode_to_vec();
        for _ in 0..65536 {
            field(&mut raw, tag, &[]);
        }
        let mut bytes = Vec::new();
        field(&mut bytes, 3, &raw);
        assert!(decode(&bytes).is_err());
        eprintln!("empty child preflight/decoder: tag {tag}, input {} bytes", bytes.len());
    }
}

fn square() -> Vec<u32> {
    let mut c = Vec::new();
    ring(&mut c, &mut (0, 0), &[(0, 0), (10, 0), (10, 10), (0, 10)]);
    c
}
fn degenerate() -> Vec<u32> {
    let mut c = Vec::new();
    ring(&mut c, &mut (0, 0), &[(0, 0), (10, 0), (20, 0)]);
    c
}
#[test]
fn a_zero_area_building_drops_only_itself_and_keeps_the_valid_neighbour() {
    let mut l = selected("building", 3, degenerate());
    l.features.extend(selected("building", 3, square()).features);
    let t = decode(&tile(&l)).unwrap();
    assert_eq!(t.dropped_features, 1);
    assert_eq!(t.buildings.len(), 1);
    assert_eq!(t.buildings[0].ordinal, 1);
}
#[test]
fn unknown_geometries_and_layer_schema_drift_drop_features_not_tiles() {
    for name in ["building", "water", "landuse", "landcover"] {
        for (kind, commands) in [(0, vec![12345]), (1, vec![9, 0, 0]), (2, vec![9, 0, 0, 10, 2, 0])] {
            let mut l = selected(name, kind, commands);
            l.features.extend(selected(name, 3, square()).features);
            let t = decode(&tile(&l)).unwrap();
            assert_eq!(t.dropped_features, 1);
            assert_eq!(t.buildings.len() + t.water.len() + t.landuse.len() + t.landcover.len(), 1);
        }
    }
    let mut l = selected("aeroway", 0, vec![12345]);
    l.features.extend(selected("aeroway", 1, vec![9, 0, 0]).features);
    let t = decode(&tile(&l)).unwrap();
    assert_eq!(t.dropped_features, 1);
    assert_eq!(t.aeroways.len(), 1);
    // Areas and points are in the transportation layer's schema: a pier's area is kept apart,
    // another area and a point are left out, none of them drift.
    let mut l = selected("transportation", 3, square());
    l.features.extend(selected("transportation", 1, vec![9, 0, 0]).features);
    l.features.extend(selected("transportation", 2, vec![9, 0, 0, 10, 2, 0]).features);
    l.features.extend(selected("transportation", 0, vec![12345]).features);
    l.features.extend(selected("transportation", 3, square()).features);
    l.keys = vec!["class".into()];
    l.values = vec![Value { string: Some("pier".into()), ..Value::default() }.encode_to_vec()];
    let mut pier = Feature::decode(l.features[4].as_slice()).unwrap();
    pier.tags = vec![0, 0];
    l.features[4] = pier.encode_to_vec();
    let t = decode(&tile(&l)).unwrap();
    assert_eq!(t.dropped_features, 1);
    assert_eq!(t.transportation.len(), 1);
    assert_eq!(t.transportation[0].ordinal, 2);
    assert_eq!(t.piers.len(), 1);
    assert_eq!((t.piers[0].ordinal, t.piers[0].attributes.class.as_deref()), (4, Some("pier")));
    assert!(matches!(t.piers[0].geometry, Geometry::Polygons(_)));
}
#[test]
fn feature_drops_never_hide_structural_failures_or_refund_coordinate_budget() {
    let mut commands = degenerate();
    commands.push(0);
    assert!(decode(&tile(&selected("building", 3, commands))).is_err());
    let mut unknown = selected("building", 0, vec![12345]);
    let mut f = Feature::decode(unknown.features[0].as_slice()).unwrap();
    f.tags = vec![0, 0];
    unknown.features[0] = f.encode_to_vec();
    assert!(decode(&tile(&unknown)).is_err());
    assert!(decode(&tile(&selected("building", 1, vec![9, 0]))).is_err());
    let mut orphan = Vec::new();
    let mut cursor = (0, 0);
    ring(&mut orphan, &mut cursor, &[(0, 0), (0, 10), (10, 10), (10, 0)]);
    ring(&mut orphan, &mut cursor, &[(20, 0), (30, 0), (40, 0)]);
    assert!(decode(&tile(&selected("building", 3, orphan))).is_err());
    let mut n = MAX_COORDINATES - 3;
    assert!(geometry(3, &degenerate(), 4096, &mut n).unwrap().is_none());
    assert_eq!(n, MAX_COORDINATES);
    assert!(matches!(geometry(1, &[9, 0, 0], 4096, &mut n), Err(VectorError::Limit("geometry coordinates"))));
}

/// A two-way road mapped with an explicit `oneway = 0` stays two-way.
#[test]
fn an_explicit_oneway_of_zero_is_both_ways() {
    assert_eq!([Some(1.0), Some(-1.0), Some(0.0), Some(-0.0), None].map(oneway), [1, -1, 0, 0, 0]);
}

#[test]
fn a_far_sea_tile_keeps_its_water_alone() {
    let mut b = tile(&selected("water", 3, square()));
    b.extend(tile(&selected("building", 3, square())));
    b.extend(tile(&selected("landcover", 3, square())));
    let far = TileKey { z: FAR_SEA_ZOOM, x: key().x >> 4, y: key().y >> 4 };
    let sea = decode_tile(far, "fixture", &b).unwrap();
    assert_eq!(sea.key, far);
    assert_eq!((sea.water.len(), sea.buildings.len(), sea.landcover.len()), (1, 0, 0));
    let near = decode(&b).unwrap();
    assert_eq!((near.water.len(), near.buildings.len(), near.landcover.len()), (1, 1, 1));
    for z in [9, 11, 12, 13] {
        assert!(decode_tile(TileKey { z, x: 0, y: 0 }, "fixture", &b).is_err(), "z{z}");
    }
}
