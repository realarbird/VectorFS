#[path = "bc7old.rs"] #[allow(dead_code)] mod old;
#[path = "bc7new.rs"] #[allow(dead_code)] mod new;
#[path = "bc7skip.rs"] #[allow(dead_code)] mod skip;
const W: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
fn read(block: &[u8]) -> [[i32; 3]; 16] { let bits = u128::from_le_bytes(block.try_into().unwrap()); assert_eq!(bits & 0x7f, 0x40); let take = |at: u32, count: u32| ((bits >> at) & ((1 << count) - 1)) as i32;
 let end = |c: u32, k: u32| 2 * take(7 + 14 * c + 7 * k, 7) + take(63 + k, 1);
 std::array::from_fn(|i| { let i = i as u32; let w = W[if i == 0 { take(65, 3) } else { take(64 + 4 * i, 4) } as usize]; std::array::from_fn(|c| ((64 - w) * end(c as u32, 0) + w * end(c as u32, 1) + 32) >> 6) }) }
fn main() { let all = std::fs::read("tiles.rgba").unwrap();
 for (name, f) in [("old", old::compress as fn(&[u8], usize) -> Vec<u8>), ("new", new::compress), ("new, second pass only where needed", skip::compress)] {
  let mut best = f64::MAX; let mut coded = vec![]; for _ in 0..7 { let t = std::time::Instant::now(); coded = all.chunks_exact(262144).map(|t| f(t, 256)).collect(); best = best.min(t.elapsed().as_secs_f64()); }
  let (mut sq, mut n, mut over8, mut over12, mut worst) = (0_i64, 0_i64, 0, 0, 0);
  for (t, c) in all.chunks_exact(262144).zip(&coded) { for (b, block) in c.chunks_exact(16).enumerate() { let d = read(block); for i in 0..16 { let at = ((b / 64 * 4 + i / 4) * 256 + b % 64 * 4 + i % 4) * 4; for k in 0..3 { let e = (d[i][k] - i32::from(t[at + k])).abs(); sq += i64::from(e * e); n += 1; over8 += i32::from(e > 8); over12 += i32::from(e > 12); worst = worst.max(e); } } } }
  println!("{name}: {:.2} ms a picture, {:.2} dB, over 8: {:.3}%, over 12: {:.3}%, worst {worst}", best / coded.len() as f64 * 1e3, 10.0 * (65025.0 / (sq as f64 / n as f64)).log10(), 100.0 * over8 as f64 / n as f64, 100.0 * over12 as f64 / n as f64); } }
