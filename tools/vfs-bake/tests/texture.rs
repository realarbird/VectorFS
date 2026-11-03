use block_compression::decode::{decode_block_bc5, decode_block_bc7};
use vfs_bake::texture::{Image, TextureKind, bake, decode_png, mip_chain};
#[test]
fn colour_mips_use_linear_light_alpha_weighting_and_all_odd_edge_texels() {
    let m = mip_chain(Image::new(2, 1, vec![0, 0, 0, 255, 255, 255, 255, 255]).unwrap(), TextureKind::Color)
        .unwrap();
    assert_eq!(m[1].rgba, [188, 188, 188, 255]);
    let m =
        mip_chain(Image::new(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 0]).unwrap(), TextureKind::Color).unwrap();
    assert_eq!(m[1].rgba, [255, 0, 0, 128]);
    let m = mip_chain(
        Image::new(3, 1, vec![0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255]).unwrap(),
        TextureKind::Color,
    )
    .unwrap();
    assert_eq!(m[1].rgba, [156, 156, 156, 255]);
}
#[test]
fn normal_mips_average_directions_renormalize_and_never_apply_srgb() {
    let m = mip_chain(
        Image::new(2, 1, vec![218, 128, 218, 255, 37, 128, 218, 255]).unwrap(),
        TextureKind::Normal,
    )
    .unwrap();
    assert!(m[1].rgba[0].abs_diff(128) <= 1 && m[1].rgba[1].abs_diff(128) <= 1);
    assert_eq!(m[1].rgba[2], 255);
    assert!(mip_chain(Image::new(1, 1, vec![128, 128, 0, 255]).unwrap(), TextureKind::Normal).is_err());
}
#[test]
fn native_ktx2_mips_have_valid_dfd_sizes_alignment_and_cpu_decodable_blocks() {
    for kind in [TextureKind::Color, TextureKind::Normal] {
        let colour = if kind == TextureKind::Color { [65, 120, 180, 255] } else { [128, 128, 255, 255] };
        let image = Image::new(7, 5, colour.repeat(35)).unwrap();
        let bytes = bake(image.clone(), kind).unwrap();
        assert_eq!(bytes, bake(image, kind).unwrap(), "repeatable offline encoding");
        let reader = ktx2::Reader::new(&bytes).unwrap();
        let h = reader.header();
        assert_eq!((h.pixel_width, h.pixel_height, h.level_count), (7, 5, 3));
        assert_eq!(h.format, Some(kind.format()));
        assert_eq!(h.type_size, 1);
        assert!(h.supercompression_scheme.is_none());
        let dfd = reader.basic_dfd().unwrap();
        assert_eq!(
            dfd.transfer_function,
            Some(if kind == TextureKind::Color {
                ktx2::TransferFunction::SRGB
            } else {
                ktx2::TransferFunction::Linear
            })
        );
        let mut previous_offset = u64::MAX;
        for (level, (mip, (w, h))) in reader.levels().zip([(7u32, 5u32), (3, 2), (1, 1)]).enumerate() {
            let start = ktx2::Header::LENGTH + level * ktx2::LevelIndex::LENGTH;
            let index = ktx2::LevelIndex::from_bytes(bytes[start..start + 24].try_into().unwrap());
            assert_eq!(index.byte_offset % 16, 0);
            assert!(index.byte_offset < previous_offset);
            previous_offset = index.byte_offset;
            assert_eq!(index.byte_length, u64::from(w.div_ceil(4) * h.div_ceil(4)) * 16);
            assert_eq!(index.byte_length, index.uncompressed_byte_length);
            if kind == TextureKind::Color {
                let mut pixels = [0u8; 64];
                decode_block_bc7(&mip.data[..16], &mut pixels, 16);
                for c in 0..4 {
                    assert!(pixels[c].abs_diff(colour[c]) <= 5);
                }
            } else {
                let mut pixels = [0u8; 32];
                decode_block_bc5(&mip.data[..16], &mut pixels, 8);
                assert!(pixels[0].abs_diff(128) <= 2 && pixels[1].abs_diff(128) <= 2);
            }
        }
    }
}
#[test]
fn malformed_images_are_rejected_before_compression() {
    assert!(Image::new(0, 1, vec![]).is_err());
    assert!(Image::new(1, 1, vec![0; 3]).is_err());
    assert!(Image::new(u32::MAX, 1, vec![]).is_err());
    assert!(decode_png(b"not a PNG").is_err());
    assert!(bake(Image { width: 1, height: 1, rgba: vec![] }, TextureKind::Color).is_err());
}
