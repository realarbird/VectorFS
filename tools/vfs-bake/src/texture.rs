//! sRGB colour and tangent-space normal mipmaps, compressed into native desktop KTX2.
use anyhow::{Context, Result, ensure};
use block_compression::{BC7Settings, CompressionVariant, encode::compress_rgba8};
use std::io::Cursor;

const MAX_PIXELS: u64 = 64 * 1024 * 1024;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureKind {
    Color,
    Normal,
}
impl TextureKind {
    pub fn format(self) -> ktx2::Format {
        match self {
            Self::Color => ktx2::Format::BC7_SRGB_BLOCK,
            Self::Normal => ktx2::Format::BC5_UNORM_BLOCK,
        }
    }
}
#[derive(Debug, Clone)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
impl Image {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self> {
        dimensions(width, height)?;
        ensure!(
            rgba.len() as u64 == u64::from(width) * u64::from(height) * 4,
            "RGBA buffer length does not match dimensions"
        );
        Ok(Self { width, height, rgba })
    }
}
fn dimensions(width: u32, height: u32) -> Result<()> {
    ensure!(
        width > 0 && height > 0 && width <= 16384 && height <= 16384,
        "texture dimensions must be in 1..=16384"
    );
    ensure!(u64::from(width) * u64::from(height) <= MAX_PIXELS, "texture exceeds 64 megapixels");
    Ok(())
}
pub fn decode_png(bytes: &[u8]) -> Result<Image> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().context("read PNG header")?;
    dimensions(reader.info().width, reader.info().height)?;
    ensure!(reader.info().animation_control.is_none(), "animated PNG is not supported");
    let mut data = vec![0; reader.output_buffer_size().context("PNG output size")?];
    let info = reader.next_frame(&mut data).context("decode PNG")?;
    ensure!(info.bit_depth == png::BitDepth::Eight, "expected decoded 8-bit PNG");
    let channels = info.color_type.samples();
    let mut rgba = Vec::with_capacity(info.width as usize * info.height as usize * 4);
    for p in data[..info.buffer_size()].chunks_exact(channels) {
        match info.color_type {
            png::ColorType::Rgb => rgba.extend_from_slice(&[p[0], p[1], p[2], 255]),
            png::ColorType::Rgba => rgba.extend_from_slice(p),
            png::ColorType::Grayscale => rgba.extend_from_slice(&[p[0], p[0], p[0], 255]),
            png::ColorType::GrayscaleAlpha => rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]]),
            png::ColorType::Indexed => unreachable!("EXPAND removes indexed colour"),
        }
    }
    Image::new(info.width, info.height, rgba)
}
fn linear(v: u8) -> f64 {
    let x = f64::from(v) / 255.0;
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}
fn byte(x: f64) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}
fn srgb(x: f64) -> u8 {
    byte(if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 })
}
fn normal(pixel: &[u8]) -> [f64; 3] {
    [f64::from(pixel[0]) / 127.5 - 1.0, f64::from(pixel[1]) / 127.5 - 1.0, f64::from(pixel[2]) / 127.5 - 1.0]
}
fn encode_normal(v: [f64; 3]) -> [u8; 4] {
    let length = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    if length < 1e-12 {
        return [128, 128, 255, 255];
    }
    [byte(v[0] / length * 0.5 + 0.5), byte(v[1] / length * 0.5 + 0.5), byte(v[2] / length * 0.5 + 0.5), 255]
}
/// Area-weighted box filtering includes every source texel, including odd-sized edges.
/// Colour is filtered in linear light with alpha weighting, then stored as straight sRGB.
/// Normal vectors are averaged and renormalized in linear vector space.
pub fn mip_chain(mut image: Image, kind: TextureKind) -> Result<Vec<Image>> {
    dimensions(image.width, image.height)?;
    ensure!(
        image.rgba.len() as u64 == u64::from(image.width) * u64::from(image.height) * 4,
        "invalid RGBA image"
    );
    if kind == TextureKind::Normal {
        for pixel in image.rgba.as_chunks_mut::<4>().0 {
            ensure!(pixel[2] >= 128, "BC5 normals must use the positive-Z tangent hemisphere");
            let encoded = encode_normal(normal(pixel));
            pixel.copy_from_slice(&encoded);
        }
    }
    let mut chain = vec![image];
    while chain.last().unwrap().width > 1 || chain.last().unwrap().height > 1 {
        let src = chain.last().unwrap();
        let width = (src.width / 2).max(1);
        let height = (src.height / 2).max(1);
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for y in 0..height {
            let y0 = f64::from(y) * f64::from(src.height) / f64::from(height);
            let y1 = f64::from(y + 1) * f64::from(src.height) / f64::from(height);
            for x in 0..width {
                let x0 = f64::from(x) * f64::from(src.width) / f64::from(width);
                let x1 = f64::from(x + 1) * f64::from(src.width) / f64::from(width);
                let mut sum = [0.0; 4];
                let mut area = 0.0;
                for sy in y0.floor() as u32..y1.ceil() as u32 {
                    let wy = (y1.min(f64::from(sy + 1)) - y0.max(f64::from(sy))).max(0.0);
                    for sx in x0.floor() as u32..x1.ceil() as u32 {
                        let weight = wy * (x1.min(f64::from(sx + 1)) - x0.max(f64::from(sx))).max(0.0);
                        let offset = (sy as usize * src.width as usize + sx as usize) * 4;
                        let p = &src.rgba[offset..offset + 4];
                        match kind {
                            TextureKind::Color => {
                                let alpha = f64::from(p[3]) / 255.0;
                                for c in 0..3 {
                                    sum[c] += linear(p[c]) * alpha * weight;
                                }
                                sum[3] += alpha * weight;
                            }
                            TextureKind::Normal => {
                                let v = normal(p);
                                for c in 0..3 {
                                    sum[c] += v[c] * weight;
                                }
                            }
                        }
                        area += weight;
                    }
                }
                match kind {
                    TextureKind::Color => {
                        let divisor = sum[3];
                        rgba.extend_from_slice(&[
                            srgb(if divisor > 0.0 { sum[0] / divisor } else { 0.0 }),
                            srgb(if divisor > 0.0 { sum[1] / divisor } else { 0.0 }),
                            srgb(if divisor > 0.0 { sum[2] / divisor } else { 0.0 }),
                            byte(sum[3] / area),
                        ]);
                    }
                    TextureKind::Normal => rgba.extend_from_slice(&encode_normal([sum[0], sum[1], sum[2]])),
                }
            }
        }
        chain.push(Image::new(width, height, rgba)?);
    }
    Ok(chain)
}
fn blocks(image: &Image, kind: TextureKind) -> Vec<u8> {
    let width = image.width.div_ceil(4) * 4;
    let height = image.height.div_ceil(4) * 4;
    let mut padded = vec![0; width as usize * height as usize * 4];
    for y in 0..height {
        for x in 0..width {
            let src = (y.min(image.height - 1) as usize * image.width as usize
                + x.min(image.width - 1) as usize)
                * 4;
            let dst = (y as usize * width as usize + x as usize) * 4;
            padded[dst..dst + 4].copy_from_slice(&image.rgba[src..src + 4]);
        }
    }
    let variant = match kind {
        TextureKind::Color => CompressionVariant::BC7(BC7Settings::alpha_basic()),
        TextureKind::Normal => CompressionVariant::BC5,
    };
    let mut out = vec![0; variant.blocks_byte_size(width, height)];
    compress_rgba8(variant, &padded, &mut out, width, height, width * 4);
    out
}
fn metadata(kind: TextureKind) -> Vec<u8> {
    let mut out = Vec::new();
    // Required lexicographic key order; PNG row order has a top-left origin.
    for (key, value) in [
        ("KTXorientation", "rd"),
        ("KTXwriter", concat!("VectorFS vfs-bake ", env!("CARGO_PKG_VERSION"))),
        (
            "vfs.kind",
            match kind {
                TextureKind::Color => "color",
                TextureKind::Normal => "normal-xy-positive-z",
            },
        ),
    ] {
        let size = key.len() + 1 + value.len() + 1;
        out.extend_from_slice(&(size as u32).to_le_bytes());
        out.extend_from_slice(key.as_bytes());
        out.push(0);
        out.extend_from_slice(value.as_bytes());
        out.push(0);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}
pub fn bake(image: Image, kind: TextureKind) -> Result<Vec<u8>> {
    let width = image.width;
    let height = image.height;
    let mips = mip_chain(image, kind)?;
    let format = kind.format();
    let (basic, type_size) = ktx2::dfd::Basic::from_format(format).context("KTX2 data format")?;
    let dfd = ktx2::dfd::Block::Basic(basic).to_vec();
    let kvd = metadata(kind);
    let start = ktx2::Header::LENGTH + mips.len() * ktx2::LevelIndex::LENGTH;
    let mut out = vec![0; start];
    out.extend_from_slice(&((dfd.len() + 4) as u32).to_le_bytes());
    out.extend_from_slice(&dfd);
    let kvd_offset = out.len();
    out.extend_from_slice(&kvd);
    let mut indices =
        vec![ktx2::LevelIndex { byte_offset: 0, byte_length: 0, uncompressed_byte_length: 0 }; mips.len()];
    // KTX2 stores smallest images first, while the level index starts with level zero.
    for (level, image) in mips.iter().enumerate().rev() {
        out.resize(out.len().next_multiple_of(16), 0);
        let data = blocks(image, kind);
        indices[level] = ktx2::LevelIndex {
            byte_offset: out.len() as u64,
            byte_length: data.len() as u64,
            uncompressed_byte_length: data.len() as u64,
        };
        out.extend_from_slice(&data);
    }
    let header = ktx2::Header {
        format: Some(format),
        type_size,
        pixel_width: width,
        pixel_height: height,
        pixel_depth: 0,
        layer_count: 0,
        face_count: 1,
        level_count: mips.len() as u32,
        supercompression_scheme: None,
        index: ktx2::Index {
            dfd_byte_offset: start as u32,
            dfd_byte_length: (dfd.len() + 4) as u32,
            kvd_byte_offset: kvd_offset as u32,
            kvd_byte_length: kvd.len() as u32,
            sgd_byte_offset: 0,
            sgd_byte_length: 0,
        },
    };
    out[..ktx2::Header::LENGTH].copy_from_slice(&header.as_bytes());
    for (level, index) in indices.iter().enumerate() {
        let offset = ktx2::Header::LENGTH + level * ktx2::LevelIndex::LENGTH;
        out[offset..offset + ktx2::LevelIndex::LENGTH].copy_from_slice(&index.as_bytes());
    }
    ktx2::Reader::new(&out).context("validate baked KTX2 container")?;
    Ok(out)
}
