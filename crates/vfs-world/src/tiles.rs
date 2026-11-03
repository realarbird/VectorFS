//! Terrarium pixels and immutable tile identities. Decode is outside sampling.
use crate::error::WorldError;
use sha2::{Digest, Sha256};
use std::io::Cursor;
use vfs_core::{fdlibm::oracle as math, math::clamp};
pub const TILE_SIZE: usize = 256;
pub const CONTACT_ZOOM: u8 = 14;
pub const MAX_MERCATOR_LAT: f64 = 1.4844222297453324;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub struct TileKey {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}
impl TileKey {
    pub fn new(z: u8, x: u32, y: u32) -> Result<Self, WorldError> {
        if z > 22 || x >= (1 << z) || y >= (1 << z) {
            return Err(WorldError::Tile("invalid tile coordinates"));
        }
        Ok(Self { z, x, y })
    }
    pub fn at(lat: f64, lon: f64, z: u8) -> Result<Self, WorldError> {
        if z > 22 || !lat.is_finite() || !lon.is_finite() || lat.abs() > std::f64::consts::FRAC_PI_2 {
            return Err(WorldError::Tile("invalid lookup coordinates or zoom"));
        }
        let n = 1_u32 << z;
        Ok(Self {
            z,
            x: (mercator_u(lon) * f64::from(n)).floor() as u32,
            y: ((mercator_v(lat) * f64::from(n)).floor() as u32).min(n - 1),
        })
    }
    pub fn name(self) -> String {
        format!("{}/{}/{}", self.z, self.x, self.y)
    }
}
pub fn mercator_u(lon: f64) -> f64 {
    ((((lon + std::f64::consts::PI) / (2.0 * std::f64::consts::PI)) % 1.0) + 1.0) % 1.0
}
pub fn mercator_v(lat: f64) -> f64 {
    clamp(
        0.5 - math::asinh(math::tan(clamp(lat, -MAX_MERCATOR_LAT, MAX_MERCATOR_LAT)))
            / (2.0 * std::f64::consts::PI),
        0.0,
        1.0,
    )
}
pub fn inverse_mercator_v(v: f64) -> f64 {
    math::atan(math::sinh(std::f64::consts::PI * (1.0 - 2.0 * v)))
}
#[derive(Debug)]
pub struct TerrainTile {
    pub key: TileKey,
    pub name: String,
    content_hash: String,
    source_hash: Option<String>,
    pub(crate) heights: Box<[f32]>,
}
impl TerrainTile {
    pub fn heights(&self) -> &[f32] {
        &self.heights
    }
    pub fn content_hash(&self) -> &str {
        &self.content_hash
    }
    pub fn source_hash(&self) -> Option<&str> {
        self.source_hash.as_deref()
    }
    pub fn from_heights(key: TileKey, heights: Vec<f32>) -> Result<Self, WorldError> {
        TileKey::new(key.z, key.x, key.y)?;
        if heights.len() != TILE_SIZE * TILE_SIZE || !heights.iter().all(|v| v.is_finite()) {
            return Err(WorldError::Tile("invalid decoded heights"));
        }
        let mut digest = Sha256::new();
        for h in &heights {
            digest.update(h.to_bits().to_le_bytes());
        }
        Ok(Self {
            key,
            name: key.name(),
            content_hash: format!("{:x}", digest.finalize()),
            source_hash: None,
            heights: heights.into_boxed_slice(),
        })
    }
    pub fn from_png(key: TileKey, bytes: &[u8]) -> Result<Self, WorldError> {
        if bytes.len() > 1024 * 1024 {
            return Err(WorldError::Tile("encoded tile exceeds 1MiB"));
        }
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND);
        let mut reader = decoder.read_info()?;
        if reader.info().width != 256
            || reader.info().height != 256
            || reader.info().bit_depth != png::BitDepth::Eight
        {
            return Err(WorldError::Tile("expected 256x256 8-bit Terrarium PNG"));
        }
        let mut buffer =
            vec![0; reader.output_buffer_size().ok_or(WorldError::Tile("invalid PNG output size"))?];
        let info = reader.next_frame(&mut buffer)?;
        let channels = match info.color_type {
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            _ => return Err(WorldError::Tile("expected RGB/RGBA or expanded indexed PNG")),
        };
        let heights = buffer[..info.buffer_size()]
            .chunks_exact(channels)
            .map(|p| (f64::from(p[0]) * 256.0 + f64::from(p[1]) + f64::from(p[2]) / 256.0 - 32768.0) as f32)
            .collect();
        let mut tile = Self::from_heights(key, heights)?;
        tile.source_hash = Some(format!("{:x}", Sha256::digest(bytes)));
        Ok(tile)
    }
}
