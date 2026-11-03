//! GeographicLib EGM96 grid, preserving the published 16-bit quantization.
use crate::error::WorldError;
use sha2::{Digest, Sha256};
use vfs_core::math::clamp;
#[derive(Debug)]
pub struct Geoid {
    width: usize,
    height: usize,
    offset: f64,
    scale: f64,
    values: Box<[u16]>,
    content_hash: String,
}
impl Geoid {
    pub fn content_hash(&self) -> &str {
        &self.content_hash
    }
    pub fn parse_pgm(bytes: &[u8]) -> Result<Self, WorldError> {
        if !bytes.starts_with(b"P5") {
            return Err(WorldError::Geoid("not binary PGM"));
        }
        let mut position = 2;
        let mut offset = f64::NAN;
        let mut scale = f64::NAN;
        let mut tokens = Vec::new();
        while tokens.len() < 3 && position < bytes.len() {
            let end = bytes[position..]
                .iter()
                .position(|c| *c == b'\n')
                .map(|n| position + n)
                .ok_or(WorldError::Geoid("unterminated header"))?;
            let line = std::str::from_utf8(&bytes[position..end])
                .map_err(|_| WorldError::Geoid("non-ASCII header"))?;
            position = end + 1;
            if line.starts_with('#') {
                let parts: Vec<_> = line.split_whitespace().collect();
                if parts.get(1) == Some(&"Offset") {
                    offset = parts.get(2).and_then(|v| v.parse().ok()).ok_or(WorldError::Geoid("offset"))?;
                }
                if parts.get(1) == Some(&"Scale") {
                    scale = parts.get(2).and_then(|v| v.parse().ok()).ok_or(WorldError::Geoid("scale"))?;
                }
            } else {
                for token in line.split_whitespace() {
                    tokens.push(token.parse::<usize>().map_err(|_| WorldError::Geoid("dimensions"))?);
                }
            }
            if position > 65536 {
                return Err(WorldError::Geoid("oversized header"));
            }
        }
        if tokens.len() != 3
            || tokens[0] != 1440
            || tokens[1] != 721
            || tokens[2] != 65535
            || !offset.is_finite()
            || !scale.is_finite()
            || scale <= 0.0
        {
            return Err(WorldError::Geoid("expected EGM96 15-minute 1440x721 grid"));
        }
        let count = tokens[0] * tokens[1];
        if bytes.len() - position != count * 2 {
            return Err(WorldError::Geoid("truncated or trailing raster bytes"));
        }
        let values = bytes[position..].as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).collect();
        Ok(Self {
            width: tokens[0],
            height: tokens[1],
            offset,
            scale,
            values,
            content_hash: format!("{:x}", Sha256::digest(bytes)),
        })
    }
    pub fn sample(&self, lat: f64, lon: f64) -> f64 {
        let fx = ((((lon * 180.0) / std::f64::consts::PI) % 360.0 + 360.0) % 360.0) * 4.0;
        let fy = clamp((90.0 - (lat * 180.0) / std::f64::consts::PI) * 4.0, 0.0, (self.height - 1) as f64);
        let x1 = fx.floor() as i64;
        let y1 = (fy.floor() as usize).min(self.height - 2) as i64;
        let tx = fx - x1 as f64;
        let ty = fy - y1 as f64;
        let row = |y: i64| {
            let r = y.clamp(0, self.height as i64 - 1) as usize * self.width;
            let at = |x: i64| f64::from(self.values[r + x.rem_euclid(self.width as i64) as usize]);
            cubic(at(x1 - 1), at(x1), at(x1 + 1), at(x1 + 2), tx)
        };
        self.offset + self.scale * cubic(row(y1 - 1), row(y1), row(y1 + 1), row(y1 + 2), ty)
    }
}
fn cubic(a: f64, b: f64, c: f64, d: f64, t: f64) -> f64 {
    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
}
