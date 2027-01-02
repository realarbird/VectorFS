// The loader's work on one picture: the smaller copies and the compression, as they are and faster. Same bytes, or it says so.
#[path = "bc7old.rs"]
#[allow(dead_code)]
mod old;
#[path = "bc7new.rs"]
#[allow(dead_code)]
mod new;
use std::sync::OnceLock;
use std::time::Instant;
const SIZE: usize = 256;
fn table() -> &'static [f32; 256] {
    static T: OnceLock<[f32; 256]> = OnceLock::new();
    T.get_or_init(|| std::array::from_fn(|i| { let c = i as f32 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }))
}
fn linear_to_srgb(c: f32) -> u8 {
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}
const STEPS: usize = 4096;
struct Back { near: [u8; STEPS + 1], from: [f32; 257] }
fn back() -> &'static Back {
    static T: OnceLock<Back> = OnceLock::new();
    T.get_or_init(|| {
        let from = std::array::from_fn(|v| {
            if v == 0 { return 0.0 } else if v == 256 { return f32::INFINITY }
            let (mut under, mut at) = (0_u32, 1.0_f32.to_bits());
            while at - under > 1 { let mid = under + (at - under) / 2; if usize::from(linear_to_srgb(f32::from_bits(mid))) >= v { at = mid } else { under = mid } }
            f32::from_bits(at)
        });
        Back { near: std::array::from_fn(|i| linear_to_srgb(i as f32 / STEPS as f32)), from }
    })
}
fn by_table(t: &Back, c: f32) -> u8 {
    let mut v = t.near[(c * STEPS as f32) as usize];
    while c >= t.from[usize::from(v) + 1] { v += 1 }
    v
}
fn mips(base: Vec<u8>, to: impl Fn(f32) -> u8) -> Vec<Vec<u8>> {
    let table = table();
    let mut levels = vec![base];
    let mut size = SIZE;
    while size > 1 {
        let half = size / 2;
        let source = levels.last().map(Vec::as_slice).unwrap_or_default();
        let mut next = vec![0_u8; half * half * 4];
        for y in 0..half { for x in 0..half { for channel in 0..4 {
            let texel = |dx: usize, dy: usize| source[((2 * y + dy) * size + 2 * x + dx) * 4 + channel];
            let out = &mut next[(y * half + x) * 4 + channel];
            if channel == 3 { let sum: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|&(dx, dy)| u32::from(texel(dx, dy))).sum(); *out = (sum / 4) as u8; }
            else { let sum: f32 = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|&(dx, dy)| table[texel(dx, dy) as usize]).sum(); *out = to(sum * 0.25); }
        } } }
        levels.push(next); size = half;
    }
    levels
}
fn main() {
    // PICTURE.rgba: square tiles of 256, one after the other
    let all = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let tiles: Vec<Vec<u8>> = all.chunks_exact(SIZE * SIZE * 4).map(<[u8]>::to_vec).collect();
    if std::env::args().nth(2).is_some() {
        let mut off = 0_u64;
        for b in 0..=1.0_f32.to_bits() { let c = f32::from_bits(b); off += u64::from(by_table(back(), c) != linear_to_srgb(c)) }
        println!("every f32 from 0 to 1: {off} differ");
    }
    let mut best = [f64::MAX; 4];
    let mut kept = (vec![], vec![], vec![], vec![]);
    for _ in 0..7 {
        let t = Instant::now(); let a: Vec<_> = tiles.iter().map(|t| mips(t.clone(), linear_to_srgb)).collect(); best[0] = best[0].min(t.elapsed().as_secs_f64());
        let t = Instant::now(); let b: Vec<_> = tiles.iter().map(|t| mips(t.clone(), |c| by_table(back(), c))).collect(); best[1] = best[1].min(t.elapsed().as_secs_f64());
        let t = Instant::now(); let c: Vec<Vec<Vec<u8>>> = a.iter().map(|l| l.iter().enumerate().map(|(i, p)| old::compress(p, SIZE >> i)).collect()).collect(); best[2] = best[2].min(t.elapsed().as_secs_f64());
        let t = Instant::now(); let d: Vec<Vec<Vec<u8>>> = a.iter().map(|l| l.iter().enumerate().map(|(i, p)| new::compress(p, SIZE >> i)).collect()).collect(); best[3] = best[3].min(t.elapsed().as_secs_f64());
        kept = (a, b, c, d);
    }
    let n = tiles.len() as f64;
    println!("{} tiles; ms each: copies {:.2}, by table {:.2} (same bytes: {}); compressing {:.2}, faster {:.2} (same bytes: {})", tiles.len(), best[0] / n * 1e3, best[1] / n * 1e3, kept.0 == kept.1, best[2] / n * 1e3, best[3] / n * 1e3, kept.2 == kept.3);
}
