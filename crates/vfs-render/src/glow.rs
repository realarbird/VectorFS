//! The light lamps send up, as it falls on a cloud layer's base: the glow map.
//!
//! Each lit lamp's [`Uplight`] goes into the texel under it, as lux: the flux going up per square
//! metre of ground. The map lies on the cloud shadow map's plane, centred on its origin, so its
//! texels stay put as the eye moves; it is drawn again only when the lamps, the plane or the
//! number lit change. Its mips average it over wider and wider squares: the light on a point of
//! the base comes from the ground round the point under it, half from within the base's height
//! and nine tenths from within three heights, so the shaders read the level whose texels are
//! `GLOW_SPREAD` heights across.

use std::sync::Arc;

use glam::DVec3;

use crate::Uplight;
use crate::gpu::Gpu;

/// Texels across the glow map, and its levels, down to one texel.
pub(crate) const GLOW_SIZE: u32 = 256;
pub(crate) const GLOW_LEVELS: u32 = 9;
/// How far the map reaches from its centre to an edge, metres: twice as far as the eye goes from
/// the plane's origin before it moves, so it reaches at least 30 km round the eye; 470 m texels.
pub(crate) const GLOW_REACH_M: f64 = 60_000.0;
/// The level the shaders read has texels this many times the base's height above the ground
/// across, the light's spread on the base. An estimate between the half and the nine tenths.
pub(crate) const GLOW_SPREAD: f64 = 2.5;
const GLOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The map's texture, zeroed, and a view of all its levels.
pub(crate) fn glow_texture(gpu: &Gpu) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cloud glow"),
        size: wgpu::Extent3d { width: GLOW_SIZE, height: GLOW_SIZE, depth_or_array_layers: 1 },
        mip_level_count: GLOW_LEVELS,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: GLOW_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// The level of the map whose texels are `GLOW_SPREAD` times `height` across, the base's height
/// above the ground, metres.
pub(crate) fn glow_level(height: f64) -> f32 {
    let texel = 2.0 * GLOW_REACH_M / f64::from(GLOW_SIZE);
    (GLOW_SPREAD * height.max(1.0) / texel).log2().clamp(0.0, f64::from(GLOW_LEVELS - 1)) as f32
}

/// The lamps the passes sent up light from, and what the map was last drawn from.
#[derive(Default)]
pub(crate) struct Glow {
    sources: Arc<[Uplight]>,
    generation: u64,
    built: Option<(u64, DVec3, usize)>,
}

impl Glow {
    /// Takes a new set of lamps.
    pub fn set(&mut self, sources: Arc<[Uplight]>) {
        self.sources = sources;
        self.generation += 1;
    }

    /// Draws the map into `texture` again if what it shows has changed, for the plane through
    /// `origin` with its `east` and `north` and the sun towards `sun`: whether any lamp is lit.
    pub fn update(
        &mut self,
        gpu: &Gpu,
        texture: &wgpu::Texture,
        origin: DVec3,
        [east, north]: [DVec3; 2],
        sun: DVec3,
    ) -> bool {
        // The sun's height at the plane's origin, for every lamp on it: within 60 km of it the
        // ground's up turns by half a degree.
        let rise = sun.normalize_or_zero().dot(origin.normalize_or(DVec3::Z)) as f32;
        let lit = || self.sources.iter().filter(move |s| rise < s.on_below);
        let count = lit().count();
        let key = (self.generation, origin, count);
        if count > 0 && self.built != Some(key) {
            let mut level = exitance(lit(), origin, [east, north]);
            let mut size = GLOW_SIZE as usize;
            for mip in 0..GLOW_LEVELS {
                let bytes: Vec<u16> = level.iter().flat_map(|t| t.map(f16_bits)).collect();
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: mip,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytemuck::cast_slice(&bytes),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(size as u32 * 8),
                        rows_per_image: Some(size as u32),
                    },
                    wgpu::Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 },
                );
                if size > 1 {
                    level = halve(&level, size);
                    size /= 2;
                }
            }
            self.built = Some(key);
        }
        count > 0
    }
}

/// The light going up from the `lit` lamps per square metre in each texel of the map on the plane
/// through `origin`, lux, its first row along the north edge. The outermost texels are left
/// dark, so the map has no edge to clamp to.
fn exitance<'a>(
    lit: impl Iterator<Item = &'a Uplight>,
    origin: DVec3,
    [east, north]: [DVec3; 2],
) -> Vec<[f32; 4]> {
    let size = GLOW_SIZE as usize;
    let texel = 2.0 * GLOW_REACH_M / size as f64;
    let mut map = vec![[0.0f32; 4]; size * size];
    for lamp in lit {
        let d = lamp.ecef - origin;
        let x = (d.dot(east) + GLOW_REACH_M) / texel;
        let y = (GLOW_REACH_M - d.dot(north)) / texel;
        let inside = 1.0..(size - 1) as f64;
        if !inside.contains(&x) || !inside.contains(&y) {
            continue;
        }
        let at = &mut map[y as usize * size + x as usize];
        for (texel_lux, lumens) in at.iter_mut().zip(lamp.lumens) {
            *texel_lux += (f64::from(lumens) / (texel * texel)) as f32;
        }
    }
    map
}

/// The next level down of the `size`-square `level`: each texel the mean of the four above it.
fn halve(level: &[[f32; 4]], size: usize) -> Vec<[f32; 4]> {
    let half = size / 2;
    let mut out = vec![[0.0f32; 4]; half * half];
    for y in 0..half {
        for x in 0..half {
            let at = |dx: usize, dy: usize| level[(2 * y + dy) * size + 2 * x + dx];
            let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
            out[y * half + x] = std::array::from_fn(|c| four.iter().map(|t| t[c]).sum::<f32>() / 4.0);
        }
    }
    out
}

/// `x`, finite and not negative, as a half float's bits, rounded to the nearest; past the
/// largest, the largest.
fn f16_bits(x: f32) -> u16 {
    let x = x.max(0.0);
    let bits = x.to_bits();
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mantissa = bits & 0x7f_ffff;
    if exponent >= 31 {
        return 0x7bff;
    }
    if exponent <= 0 {
        // Subnormal: the mantissa, with its leading one, shifted down by what the exponent lacks.
        if exponent < -10 {
            return 0;
        }
        let full = mantissa | 0x80_0000;
        let shift = (14 - exponent) as u32;
        let rounded = (full + (1 << (shift - 1))) >> shift;
        return rounded as u16;
    }
    let half = ((exponent as u32) << 10) | (mantissa >> 13);
    // Round to the nearest; a carry into the exponent is the right next value.
    (half + ((mantissa >> 12) & 1)).min(0x7bff) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_f16(bits: u16) -> f32 {
        let exponent = i32::from((bits >> 10) & 0x1f);
        let mantissa = f32::from(bits & 0x3ff);
        if exponent == 0 {
            mantissa * 2f32.powi(-24)
        } else {
            (1.0 + mantissa / 1024.0) * 2f32.powi(exponent - 15)
        }
    }

    /// Half floats keep about three significant figures from city light (a lux) down to a dark
    /// road's (a thousandth), and the largest past their range.
    #[test]
    fn half_floats_keep_the_glows_range() {
        assert_eq!(f16_bits(0.0), 0);
        assert_eq!(f16_bits(1.0), 0x3c00);
        assert_eq!(f16_bits(65_504.0), 0x7bff);
        assert_eq!(f16_bits(1.0e9), 0x7bff);
        for x in [1.0e-6f32, 3.3e-5, 1.0e-3, 0.024, 0.7, 1.0, 12.5, 3000.0] {
            let back = from_f16(f16_bits(x));
            let tolerance = if x < 6.1e-5 { 6.0e-8 } else { x * 1.0e-3 };
            assert!((back - x).abs() <= tolerance, "{x} came back {back}");
        }
    }

    /// A lamp's light goes into the texel under it as lux, the levels below keep the mean, and a
    /// lamp in the outermost texels or past the map is left out.
    #[test]
    fn the_map_holds_each_lamps_light_per_square_metre() {
        let origin = DVec3::new(6.37e6, 0.0, 0.0);
        let (east, north) = (DVec3::Y, DVec3::Z);
        let lamp = |e: f64, n: f64| Uplight {
            ecef: origin + east * e + north * n,
            lumens: [2000.0, 1000.0, 0.0],
            on_below: 0.0,
        };
        let lamps = [lamp(1000.0, 2000.0), lamp(1100.0, 2050.0), lamp(59_900.0, 0.0), lamp(0.0, 70_000.0)];
        let map = exitance(lamps.iter(), origin, [east, north]);
        let texel = 2.0 * GLOW_REACH_M / f64::from(GLOW_SIZE);
        let size = GLOW_SIZE as usize;
        let x = ((1000.0 + GLOW_REACH_M) / texel) as usize;
        let y = ((GLOW_REACH_M - 2000.0) / texel) as usize;
        let lux = map[y * size + x];
        assert!((f64::from(lux[0]) - 4000.0 / (texel * texel)).abs() < 1e-6, "{lux:?}");
        assert!((lux[1] - lux[0] / 2.0).abs() < 1e-9);
        let total: f32 = map.iter().map(|t| t[0]).sum();
        assert!((total - lux[0]).abs() < 1e-9, "only the two near lamps are on the map");
        let mut level = map;
        let mut s = size;
        while s > 1 {
            level = halve(&level, s);
            s /= 2;
        }
        assert!((level[0][0] - total / (size * size) as f32).abs() < 1e-9);
    }

    /// The shaders read the map's lux in the frame's units.
    #[test]
    fn the_shaders_glow_unit_is_the_frames() {
        let unit = format!("const GLOW_UNIT: f32 = 1.0 / {:.1};", crate::frame::NITS_PER_UNIT);
        assert!(crate::clouds::CLOUD_SHADOW.text.contains(&unit), "{unit}");
    }

    /// From a base 1 000 m up the level is one whose texels are 2.5 km across, and never past the
    /// map's levels.
    #[test]
    fn the_level_read_spreads_the_light_by_the_bases_height() {
        let texel = 2.0 * GLOW_REACH_M / f64::from(GLOW_SIZE);
        let level = glow_level(1_000.0);
        assert!((texel * 2f64.powf(f64::from(level)) - 2_500.0).abs() < 1.0, "{level}");
        assert_eq!(glow_level(10.0), 0.0);
        assert_eq!(glow_level(1.0e7), (GLOW_LEVELS - 1) as f32);
    }
}
