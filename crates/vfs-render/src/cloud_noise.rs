//! The clouds' tiling 3D noise, built once on the CPU: red is the cloud shape (Worley cells eroding
//! billowy value noise), green the finer Worley detail that erodes edges. A port of the web build's
//! generator, seeded the same way, so the two builds' skies have the same character.

pub const NOISE_SIZE: usize = 64;

struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (f64::from(self.0) / 4_294_967_296.0) as f32
    }
}

struct Cells {
    cells: usize,
    points: Vec<f32>,
}

fn worley(x: f32, y: f32, z: f32, octave: &Cells) -> f32 {
    let n = octave.cells as i64;
    let (fx, fy, fz) = (x * n as f32, y * n as f32, z * n as f32);
    let (ix, iy, iz) = (fx.floor() as i64, fy.floor() as i64, fz.floor() as i64);
    let mut best = 9.0f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (cx, cy, cz) = ((ix + dx + n) % n, (iy + dy + n) % n, (iz + dz + n) % n);
                let at = ((cz * n + cy) * n * 3 + cx * 3) as usize;
                let px = (ix + dx) as f32 + octave.points[at] - fx;
                let py = (iy + dy) as f32 + octave.points[at + 1] - fy;
                let pz = (iz + dz) as f32 + octave.points[at + 2] - fz;
                best = best.min(px * px + py * py + pz * pz);
            }
        }
    }
    1.0 - best.sqrt().min(1.0)
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Periodic value noise on a 64³ lattice.
fn value(lattice: &[f32], x: f32, y: f32, z: f32, period: usize) -> f32 {
    let p = period as f32;
    let (fx, fy, fz) = (x * p, y * p, z * p);
    let (ix, iy, iz) = (fx.floor() as usize, fy.floor() as usize, fz.floor() as usize);
    let (tx, ty, tz) = (smooth(fx - ix as f32), smooth(fy - iy as f32), smooth(fz - iz as f32));
    let at = |dx: usize, dy: usize, dz: usize| {
        lattice[(((iz + dz) % period) * 64 + ((iy + dy) % period)) * 64 + ((ix + dx) % period)]
    };
    let edge = |dy, dz| at(0, dy, dz) + (at(1, dy, dz) - at(0, dy, dz)) * tx;
    let face = |dz| edge(0, dz) + (edge(1, dz) - edge(0, dz)) * ty;
    face(0) + (face(1) - face(0)) * tz
}

/// Two bytes per texel, red then green, x fastest.
pub fn build() -> Vec<u8> {
    let mut random = Lcg(7193);
    let octaves: Vec<Cells> = [5usize, 11, 23]
        .into_iter()
        .map(|cells| Cells { cells, points: (0..cells.pow(3) * 3).map(|_| random.next()).collect() })
        .collect();
    let lattice: Vec<f32> = (0..64usize.pow(3)).map(|_| random.next()).collect();
    let billow = |x, y, z| {
        value(&lattice, x, y, z, 4) * 0.55
            + value(&lattice, x, y, z, 8) * 0.28
            + value(&lattice, x, y, z, 16) * 0.17
    };
    let mut data = Vec::with_capacity(NOISE_SIZE.pow(3) * 2);
    let size = NOISE_SIZE as f32;
    for z in 0..NOISE_SIZE {
        for y in 0..NOISE_SIZE {
            for x in 0..NOISE_SIZE {
                let (u, v, w) = (x as f32 / size, y as f32 / size, z as f32 / size);
                let a = worley(u, v, w, &octaves[0]);
                let b = worley(u, v, w, &octaves[1]);
                let c = worley(u, v, w, &octaves[2]);
                let cells = a * 0.62 + b * 0.28 + c * 0.1;
                let soft = billow(u, v, w);
                data.push((((soft - (1.0 - cells) * 0.55) / 0.62).clamp(0.0, 1.0) * 255.0).round() as u8);
                data.push(((b * 0.6 + c * 0.4) * 255.0).round() as u8);
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_noise_is_repeatable_and_spans_its_range() {
        let a = build();
        assert_eq!(a.len(), NOISE_SIZE.pow(3) * 2);
        assert_eq!(a[..4096], build()[..4096]);
        let shape: Vec<u8> = a.iter().step_by(2).copied().collect();
        let detail: Vec<u8> = a.iter().skip(1).step_by(2).copied().collect();
        let mut sorted = shape.clone();
        sorted.sort_unstable();
        let percentile = |p: usize| sorted[(sorted.len() - 1) * p / 100];
        // Empty sky, solid cloud and everything between: some texels at zero, a middling
        // median and a bright upper tail, as the web build's generator gives.
        assert!(shape.iter().filter(|v| **v == 0).count() > shape.len() / 100);
        assert!((80..170).contains(&percentile(50)), "median {}", percentile(50));
        assert!(percentile(95) > 180, "95th percentile {}", percentile(95));
        let (low, high) = (detail.iter().min().copied(), detail.iter().max().copied());
        assert!(high.zip(low).is_some_and(|(h, l)| h - l > 150), "{low:?}..{high:?}");
    }

    #[test]
    fn the_noise_tiles_seamlessly() {
        // Worley and value noise are periodic over the cube, so opposite faces continue each other:
        // the jump across the wrap is no bigger than a step inside it.
        let a = build();
        let at = |x: usize, y: usize, z: usize| i32::from(a[((z * NOISE_SIZE + y) * NOISE_SIZE + x) * 2]);
        let n = NOISE_SIZE;
        let (mut wrap, mut inside) = (0i32, 0i32);
        for z in 0..n {
            for y in 0..n {
                wrap += (at(0, y, z) - at(n - 1, y, z)).abs();
                inside += (at(1, y, z) - at(0, y, z)).abs();
            }
        }
        assert!(wrap < inside * 2, "wrap {wrap} vs inside {inside}");
    }
}
