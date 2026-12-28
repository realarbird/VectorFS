#[path="/home/user/VectorFS/.cache/runtime/wt-flash/crates/vfs-terrain/src/bc7.rs"] mod bc7;
// usage: bc7t RAW_RGB W H : a real photograph, block by block against its compressed copy, and the time
fn main(){ let a:Vec<String>=std::env::args().collect(); let raw=std::fs::read(&a[1]).unwrap(); let (w,h):(usize,usize)=(a[2].parse().unwrap(),a[3].parse().unwrap());
 let mut tiles=vec![]; for ty in 0..h/256 { for tx in 0..w/256 { let mut v=Vec::with_capacity(256*256*4); for y in 0..256 { for x in 0..256 { let i=((ty*256+y)*w+tx*256+x)*3; v.extend_from_slice(&[raw[i],raw[i+1],raw[i+2],255]); } } tiles.push(v); } }
 let t=std::time::Instant::now(); let coded:Vec<_>=tiles.iter().map(|t|bc7::compress(t,256)).collect(); let ms=t.elapsed().as_secs_f64()*1e3/tiles.len() as f64;
 let mut out=std::fs::File::create(&a[4]).unwrap(); use std::io::Write; for c in &coded { out.write_all(c).unwrap(); }
 println!("{} pictures, {:.2} ms each, {:.2} ms with the smaller copies", tiles.len(), ms, ms*5463.0/4096.0); }
