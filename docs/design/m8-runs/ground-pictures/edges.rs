// The seams: how far the compressed dots are off along a picture's edge, against those inside it (GP6's check).
#[path = "bc7new.rs"] #[allow(dead_code)] mod new;
const W: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
fn read(block: &[u8]) -> [[i32; 3]; 16] { let bits = u128::from_le_bytes(block.try_into().unwrap()); assert_eq!(bits & 0x7f, 0x40); let take = |at: u32, count: u32| ((bits >> at) & ((1 << count) - 1)) as i32;
 let end = |c: u32, k: u32| 2 * take(7 + 14 * c + 7 * k, 7) + take(63 + k, 1);
 std::array::from_fn(|i| { let i = i as u32; let w = W[if i == 0 { take(65, 3) } else { take(64 + 4 * i, 4) } as usize]; std::array::from_fn(|c| ((64 - w) * end(c as u32, 0) + w * end(c as u32, 1) + 32) >> 6) }) }
fn main() { let all = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
 let mut s = [[0_i64; 5]; 3]; let mut worse = 0; let mut tiles = 0;
 for t in all.chunks_exact(262144) { let c = new::compress(t, 256); let mut own = [[0_i64; 2]; 2];
  for (b, block) in c.chunks_exact(16).enumerate() { let d = read(block); for i in 0..16 { let (x, y) = (b % 64 * 4 + i % 4, b / 64 * 4 + i / 4); let e = usize::from(!(x == 0 || y == 0 || x == 255 || y == 255));
   for k in 0..3 { let v = d[i][k] - i32::from(t[(y * 256 + x) * 4 + k]); let a = v.abs(); s[e][0] += 1; s[e][1] += i64::from(a); s[e][2] += i64::from(v); s[e][3] += i64::from(a > 8); s[e][4] += i64::from(a > 12); if e == 1 && (matches!(x % 4, 0 | 3) && y % 4 == y % 4 && (x % 4 == 0 || x % 4 == 3)) { s[2][0] += 1; s[2][1] += i64::from(a); s[2][2] += i64::from(v); s[2][3] += i64::from(a > 8); s[2][4] += i64::from(a > 12); } own[e][0] += 1; own[e][1] += i64::from(a); } } }
  tiles += 1; worse += i32::from(own[0][1] * own[1][0] > own[1][1] * own[0][0]); }
 for (n, s) in ["along the edges", "inside", "inside, in the same places of their blocks (first and last column)"].iter().zip(&s) { let n0 = s[0] as f64; println!("{n}: {} values, off by {:.4} in the middle (lighter by {:+.4}), over 8: {:.4}%, over 12: {:.4}%", s[0], s[1] as f64 / n0, s[2] as f64 / n0, 100.0 * s[3] as f64 / n0, 100.0 * s[4] as f64 / n0); }
 println!("{tiles} pictures, the edge worse than the inside in {worse}"); }
