//! The terrain's near-ground detail texture: the CC0 material sets `assets-src/terrain/detail.toml`
//! lists, one layer each, as an uncompressed RGBA8 KTX2 array with every mip. A layer keeps a set's
//! structure, not its colour, which the imagery supplies: red is the set's linear luminance over
//! its mean, green and blue its tangent-space normal's x (east, the image's right) and y (north,
//! the image's up, OpenGL's convention). All three are stored so that 128 means no change: a
//! byte over 128 is the ratio, and that less one the normal component (in a shader reading it as
//! unorm, the value times 255/128). Alpha is 255.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;

/// Pixels across a layer.
pub const SIZE: u32 = 512;
/// The most layers a texture holds.
pub const MAX_LAYERS: usize = 16;

#[derive(Debug, Deserialize)]
pub struct Config {
    pub layer: Vec<Layer>,
}

#[derive(Debug, Deserialize)]
pub struct Layer {
    pub name: String,
    pub asset: String,
    pub bytes: u64,
    pub sha256: String,
    pub classes: Vec<u8>,
}

impl Config {
    pub fn parse(text: &str) -> Result<Self> {
        let config: Self = toml::from_str(text).context("detail config")?;
        ensure!(!config.layer.is_empty() && config.layer.len() <= MAX_LAYERS, "1 to {MAX_LAYERS} layers");
        Ok(config)
    }
}

/// An RGB image, 8 bits a channel.
#[derive(Debug, Clone)]
pub struct Rgb {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub fn decode_jpeg(bytes: &[u8]) -> Result<Rgb> {
    let options = zune_jpeg::zune_core::options::DecoderOptions::default()
        .jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGB);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(
        zune_jpeg::zune_core::bytestream::ZCursor::new(bytes),
        options,
    );
    let pixels = decoder.decode().map_err(|e| anyhow::anyhow!("decode JPEG: {e:?}"))?;
    let (width, height) = decoder.dimensions().context("JPEG dimensions")?;
    let (width, height) = (width as u32, height as u32);
    ensure!(pixels.len() == width as usize * height as usize * 3, "JPEG is not RGB");
    Ok(Rgb { width, height, pixels })
}

fn linear(v: u8) -> f64 {
    let c = f64::from(v) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// 128 is 1 (a ratio) or 0 (a normal component, offset by one).
fn encode(x: f64) -> u8 {
    (x * 128.0).round().clamp(0.0, 255.0) as u8
}
fn decode(v: u8) -> f64 {
    f64::from(v) / 128.0
}

/// A layer at its full size, [`SIZE`] square, from a set's colour and OpenGL normal images, both
/// square and a whole multiple of [`SIZE`] across: each pixel the mean over its block of the
/// source's luminance (over the whole image's mean) and of its normal (made unit again).
pub fn layer(color: &Rgb, normal: &Rgb) -> Result<Vec<u8>> {
    for image in [color, normal] {
        ensure!(
            image.width == image.height && image.width >= SIZE && image.width.is_multiple_of(SIZE),
            "images must be square and a multiple of {SIZE} across: {}x{}",
            image.width,
            image.height
        );
    }
    ensure!(color.width == normal.width, "colour and normal differ in size");
    let luminance: Vec<f64> = color
        .pixels
        .chunks(3)
        .map(|p| 0.2126 * linear(p[0]) + 0.7152 * linear(p[1]) + 0.0722 * linear(p[2]))
        .collect();
    let mean = luminance.iter().sum::<f64>() / luminance.len() as f64;
    ensure!(mean > 1e-4, "the colour image is black");
    let factor = (color.width / SIZE) as usize;
    let source = color.width as usize;
    let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE as usize {
        for x in 0..SIZE as usize {
            let (mut ratio, mut n) = (0.0, [0.0_f64; 3]);
            for dy in 0..factor {
                for dx in 0..factor {
                    let at = (y * factor + dy) * source + x * factor + dx;
                    ratio += luminance[at] / mean;
                    let p = &normal.pixels[at * 3..at * 3 + 3];
                    // 128 is zero, so a flat map has no tilt from its quantisation.
                    for (sum, &v) in n.iter_mut().zip(p) {
                        *sum += ((f64::from(v) - 128.0) / 127.0).clamp(-1.0, 1.0);
                    }
                }
            }
            let count = (factor * factor) as f64;
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
            out.extend_from_slice(&[
                encode(ratio / count),
                encode(n[0] / length + 1.0),
                encode(n[1] / length + 1.0),
                255,
            ]);
        }
    }
    Ok(out)
}

/// Every mip of a layer down to 1x1: ratios averaged, normals averaged and made unit again.
pub fn mips(level0: Vec<u8>) -> Vec<Vec<u8>> {
    let mut chain = vec![level0];
    let mut size = SIZE as usize;
    while size > 1 {
        let half = size / 2;
        let above = chain.last().unwrap();
        let mut next = Vec::with_capacity(half * half * 4);
        for y in 0..half {
            for x in 0..half {
                let (mut ratio, mut n) = (0.0, [0.0_f64; 3]);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = &above[((2 * y + dy) * size + 2 * x + dx) * 4..][..4];
                    ratio += decode(p[0]);
                    let (nx, ny) = (decode(p[1]) - 1.0, decode(p[2]) - 1.0);
                    let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
                    for (sum, v) in n.iter_mut().zip([nx, ny, nz]) {
                        *sum += v;
                    }
                }
                let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
                next.extend_from_slice(&[
                    encode(ratio / 4.0),
                    encode(n[0] / length + 1.0),
                    encode(n[1] / length + 1.0),
                    255,
                ]);
            }
        }
        chain.push(next);
        size = half;
    }
    chain
}

/// The KTX2 array of `layers` (each a [`layer`]), with their names in its metadata.
pub fn bake(layers: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    ensure!(!layers.is_empty() && layers.len() <= MAX_LAYERS, "1 to {MAX_LAYERS} layers");
    let chains: Vec<Vec<Vec<u8>>> = layers.iter().map(|(_, level0)| mips(level0.clone())).collect();
    let levels = chains[0].len();
    let format = ktx2::Format::R8G8B8A8_UNORM;
    let (basic, type_size) = ktx2::dfd::Basic::from_format(format).context("KTX2 data format")?;
    let dfd = ktx2::dfd::Block::Basic(basic).to_vec();
    let names = layers.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(",");
    let mut kvd = Vec::new();
    // Required lexicographic key order; rows from the top (north).
    for (key, value) in [
        ("KTXorientation", "rd"),
        ("KTXwriter", concat!("VectorFS vfs-bake ", env!("CARGO_PKG_VERSION"))),
        ("vfs.kind", "terrain-detail"),
        ("vfs.layers", names.as_str()),
    ] {
        let size = key.len() + 1 + value.len() + 1;
        kvd.extend_from_slice(&(size as u32).to_le_bytes());
        kvd.extend_from_slice(key.as_bytes());
        kvd.push(0);
        kvd.extend_from_slice(value.as_bytes());
        kvd.push(0);
        kvd.resize(kvd.len().next_multiple_of(4), 0);
    }
    let start = ktx2::Header::LENGTH + levels * ktx2::LevelIndex::LENGTH;
    let mut out = vec![0; start];
    out.extend_from_slice(&((dfd.len() + 4) as u32).to_le_bytes());
    out.extend_from_slice(&dfd);
    let kvd_offset = out.len();
    out.extend_from_slice(&kvd);
    let mut indices =
        vec![ktx2::LevelIndex { byte_offset: 0, byte_length: 0, uncompressed_byte_length: 0 }; levels];
    // Smallest level first in the file; within a level, every layer in order.
    for level in (0..levels).rev() {
        out.resize(out.len().next_multiple_of(16), 0);
        let offset = out.len();
        for chain in &chains {
            out.extend_from_slice(&chain[level]);
        }
        let length = (out.len() - offset) as u64;
        indices[level] = ktx2::LevelIndex {
            byte_offset: offset as u64,
            byte_length: length,
            uncompressed_byte_length: length,
        };
    }
    let header = ktx2::Header {
        format: Some(format),
        type_size,
        pixel_width: SIZE,
        pixel_height: SIZE,
        pixel_depth: 0,
        layer_count: layers.len() as u32,
        face_count: 1,
        level_count: levels as u32,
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
