// EXPERIMENT: BC7 mode 6 for opaque photographs: one line of 16 colors to a block of 4 x 4, endpoints of 8 bits (the lowest always 1).
use std::time::Instant;
const W: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
fn quant(v: f32) -> i32 { (((v - 1.0) * 0.5).round() as i32).clamp(0, 127) }
fn wide(q: i32) -> i32 { q * 2 + 1 }
type P = [[f32; 3]; 16];
fn assign(px: &P, e: &[[i32; 3]; 2]) -> ([u8; 16], f32) {
    let (a, b) = (e[0].map(|q| wide(q) as f32), e[1].map(|q| wide(q) as f32));
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let mut out = [0u8; 16];
    let mut err = 0.0;
    for (o, p) in out.iter_mut().zip(px) {
        let t = if l > 0.0 { ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / l } else { 0.0 };
        let i = (t * 15.0).round().clamp(0.0, 15.0) as usize;
        *o = i as u8;
        let w = W[i] as f32 / 64.0;
        for c in 0..3 { let v = a[c] + d[c] * w - p[c]; err += v * v; }
    }
    (out, err)
}
pub fn encode(px: &P, refine: usize) -> [u8; 16] {
    let mut m = [0.0f32; 3];
    for p in px { for c in 0..3 { m[c] += p[c]; } }
    let m = m.map(|v| v / 16.0);
    let mut cov = [0.0f32; 6];
    for p in px { let d = [p[0] - m[0], p[1] - m[1], p[2] - m[2]];
        cov[0] += d[0] * d[0]; cov[1] += d[0] * d[1]; cov[2] += d[0] * d[2]; cov[3] += d[1] * d[1]; cov[4] += d[1] * d[2]; cov[5] += d[2] * d[2]; }
    let mut v = [0.9f32, 1.0, 0.7];
    for _ in 0..4 {
        let n = [cov[0] * v[0] + cov[1] * v[1] + cov[2] * v[2], cov[1] * v[0] + cov[3] * v[1] + cov[4] * v[2], cov[2] * v[0] + cov[4] * v[1] + cov[5] * v[2]];
        let s = n[0].abs().max(n[1].abs()).max(n[2].abs());
        if s < 1e-6 { break; }
        v = n.map(|x| x / s);
    }
    let l = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in px { let t = ((p[0] - m[0]) * v[0] + (p[1] - m[1]) * v[1] + (p[2] - m[2]) * v[2]) / l; lo = lo.min(t); hi = hi.max(t); }
    let at = |t: f32| [quant(m[0] + v[0] * t), quant(m[1] + v[1] * t), quant(m[2] + v[2] * t)];
    let mut e = [at(lo), at(hi)];
    let (mut idx, mut err) = assign(px, &e);
    for _ in 0..refine {
        let (mut aa, mut ab, mut bb) = (0.0f32, 0.0, 0.0);
        let (mut ax, mut bx) = ([0.0f32; 3], [0.0f32; 3]);
        for (i, p) in idx.iter().zip(px) {
            let w = W[*i as usize] as f32 / 64.0; let u = 1.0 - w;
            aa += u * u; ab += u * w; bb += w * w;
            for c in 0..3 { ax[c] += u * p[c]; bx[c] += w * p[c]; }
        }
        let det = aa * bb - ab * ab;
        if det.abs() < 1e-4 { break; }
        let n = [[0, 1, 2].map(|c| quant((ax[c] * bb - bx[c] * ab) / det)), [0, 1, 2].map(|c| quant((bx[c] * aa - ax[c] * ab) / det))];
        let (i2, e2) = assign(px, &n);
        if e2 >= err { break; }
        (e, idx, err) = (n, i2, e2);
    }
    if idx[0] >= 8 { e.swap(0, 1); for i in &mut idx { *i = 15 - *i; } }
    let mut bits: u128 = 0x40; let mut at = 7;
    let mut put = |v: u128, n: u32| { bits |= v << at; at += n; };
    for c in 0..3 { put(e[0][c] as u128, 7); put(e[1][c] as u128, 7); }
    put(127, 7); put(127, 7); put(1, 1); put(1, 1);
    put(idx[0] as u128, 3);
    for i in &idx[1..] { put(*i as u128, 4); }
    bits.to_le_bytes()
}
pub fn decode(b: &[u8; 16]) -> [[u8; 4]; 16] {
    let bits = u128::from_le_bytes(*b); let mut at = 7;
    let mut get = |n: u32| { let v = (bits >> at) & ((1 << n) - 1); at += n; v as i32 };
    let mut e = [[0i32; 4]; 2];
    for c in 0..4 { for k in 0..2 { e[k][c] = get(7); } }
    let p = [get(1), get(1)];
    for k in 0..2 { for c in 0..4 { e[k][c] = e[k][c] * 2 + p[k]; } }
    let mut out = [[0; 4]; 16];
    for (i, o) in out.iter_mut().enumerate() { let w = W[get(if i == 0 { 3 } else { 4 }) as usize]; for c in 0..4 { o[c] = (((64 - w) * e[0][c] + w * e[1][c] + 32) >> 6) as u8; } }
    out
}
// BC1, 5:6:5 endpoints on the main line, 4 colors: for comparison.
fn bc1(px: &P) -> [[u8; 4]; 16] {
    let b = encode(px, 1); let bits = u128::from_le_bytes(b);
    let g = |at: u32| ((bits >> at) & 127) as i32 * 2 + 1;
    let q = |v: i32, n: i32| { let m = (1 << n) - 1; ((v * m + 127) / 255) * 255 / m };
    let e = [[q(g(7), 5), q(g(21), 6), q(g(35), 5)], [q(g(14), 5), q(g(28), 6), q(g(42), 5)]];
    let cols: Vec<[i32; 3]> = (0..4).map(|i| [0, 1, 2].map(|c| (e[0][c] * (3 - i) + e[1][c] * i) / 3)).collect();
    px.map(|p| { let c = cols.iter().min_by_key(|c| (0..3).map(|k| (c[k] as f32 - p[k]).powi(2) as i64).sum::<i64>()).unwrap(); [c[0] as u8, c[1] as u8, c[2] as u8, 255] })
}
fn main() {
    let mut a = std::env::args().skip(1);
    let raw = std::fs::read(a.next().unwrap()).unwrap(); let (w, h): (usize, usize) = (a.next().unwrap().parse().unwrap(), a.next().unwrap().parse().unwrap());
    let block = |bx: usize, by: usize| -> P { let mut p = [[0.0; 3]; 16]; for y in 0..4 { for x in 0..4 { let i = ((by * 4 + y) * w + bx * 4 + x) * 3; p[y * 4 + x] = [raw[i] as f32, raw[i + 1] as f32, raw[i + 2] as f32]; } } p };
    for (name, kind) in [("bc7 once", 0), ("bc7 refined once", 1), ("bc7 refined 3x", 3), ("bc1", 9)] {
        let mut out = vec![0u8; w * h * 3]; let (mut se, mut worst, mut off8) = (0f64, 0i32, 0usize);
        let t = Instant::now(); let mut sum = 0u64;
        let mut coded = vec![];
        for by in 0..h / 4 { for bx in 0..w / 4 { let p = block(bx, by); if kind < 9 { let b = encode(&p, kind); sum = sum.wrapping_add(b[9] as u64); coded.push(b); } } }
        let ms = t.elapsed().as_secs_f64() * 1e3;
        for by in 0..h / 4 { for bx in 0..w / 4 { let p = block(bx, by); let d = if kind < 9 { decode(&coded[by * (w / 4) + bx]) } else { bc1(&p) };
            for y in 0..4 { for x in 0..4 { let i = ((by * 4 + y) * w + bx * 4 + x) * 3; for c in 0..3 { let e = d[y * 4 + x][c] as i32 - raw[i + c] as i32; se += (e * e) as f64; worst = worst.max(e.abs()); off8 += (e.abs() > 8) as usize; out[i + c] = d[y * 4 + x][c]; } } } } }
        let n = (w * h * 3) as f64;
        println!("{name}: {:.1} dB, worst {worst}, {:.3}% off by more than 8; {:.2} ms for a picture with its smaller copies ({sum})", 10.0 * (255.0 * 255.0 / (se / n)).log10(), 100.0 * off8 as f64 / n, ms / (w * h) as f64 * 87_381.0);
        std::fs::write(format!("{}.raw", name.replace(' ', "-")), &out).unwrap();
    }
}
