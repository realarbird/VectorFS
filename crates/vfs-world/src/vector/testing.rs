use super::*;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
pub const FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/vector/kbos-14-4960-6059.pbf");
pub fn key() -> TileKey {
    TileKey { z: 14, x: 4960, y: 6059 }
}
pub fn generation() -> Generation {
    Generation::from_template(
        "https://tiles.openfreemap.org/planet/20261101_080013_pt/{z}/{x}/{y}.pbf".into(),
    )
    .unwrap()
}
pub struct Scratch(pub PathBuf);
impl Scratch {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = std::env::var_os("VFS_CACHE").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        std::fs::create_dir_all(&base).unwrap();
        let base = base.canonicalize().unwrap();
        let path = base.join(format!(
            "vector-tests-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
