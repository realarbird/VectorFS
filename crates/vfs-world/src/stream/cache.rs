//! A disk budget for a cache folder: Terrarium's, and land cover's and the snow maps'
//! (m8-cache-bounds.md). Walks and removals never run on a fetch/render/simulation caller.
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, Weak,
        mpsc::{SyncSender, sync_channel},
    },
    time::SystemTime,
};

const DEFAULT_LIMIT: u64 = 2 * 1024 * 1024 * 1024;
fn configured_limit(value: Option<&str>) -> u64 {
    limit_in_mib(value, DEFAULT_LIMIT)
}
/// A limit given as a whole number of MiB, or `default` for anything else.
pub(crate) fn limit_in_mib(value: Option<&str>, default: u64) -> u64 {
    value.and_then(|s| s.parse::<u64>().ok()).and_then(|mb| mb.checked_mul(1024 * 1024)).unwrap_or(default)
}
pub(super) fn limit_from_env() -> u64 {
    configured_limit(std::env::var("VFS_TERRARIUM_CACHE_MB").ok().as_deref())
}

#[derive(Default)]
struct Accounting {
    estimated: u64,
    written: u64,
    initialized: bool,
}
pub(crate) struct CacheBudget {
    accounting: Arc<Mutex<Accounting>>,
    trigger: SyncSender<()>,
    limit: u64,
}
impl CacheBudget {
    /// Pools for the same directory share accounting and one maintenance worker in this process.
    /// `name` begins its log lines, such as "Terrarium".
    pub(crate) fn for_root(root: PathBuf, limit: u64, name: &'static str) -> Arc<Self> {
        static REGISTRY: OnceLock<Mutex<HashMap<PathBuf, Weak<CacheBudget>>>> = OnceLock::new();
        let mut registry = REGISTRY.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
        registry.retain(|_, weak| weak.strong_count() != 0);
        if let Some(budget) = registry.get(&root).and_then(Weak::upgrade) {
            return budget;
        }
        let accounting = Arc::new(Mutex::new(Accounting::default()));
        let (trigger, receiver) = sync_channel(1);
        let budget = Arc::new(Self { accounting: accounting.clone(), trigger, limit });
        registry.insert(root.clone(), Arc::downgrade(&budget));
        std::thread::spawn(move || {
            // Startup always sweeps, including a cache left oversized by an earlier application.
            let mut again = true;
            while again || receiver.recv().is_ok() {
                let before = accounting.lock().unwrap_or_else(|p| p.into_inner()).written;
                let result = prune(&root, limit, name);
                let mut state = accounting.lock().unwrap_or_else(|p| p.into_inner());
                let arrived = state.written.saturating_sub(before);
                match result {
                    Ok(report) => {
                        // Conservatively count writes during the walk, even if the walk saw them.
                        // The mutex prevents losing a notification between this reset and a write.
                        state.estimated = report.after.saturating_add(arrived);
                        if report.removed != 0 {
                            log::debug!(
                                "{name} cache evicted {} files: {} -> {} bytes",
                                report.removed,
                                report.before,
                                report.after
                            );
                        }
                        if report.after > limit {
                            log::debug!(
                                "{name} cache remains over budget with protected or busy files: {} bytes",
                                report.after
                            );
                        }
                    }
                    Err(error) => log::warn!("{name} cache maintenance failed: {error}"),
                }
                state.initialized = true;
                // Do not spin when only protected partials/busy files keep the directory over cap.
                // Their completion (or the next completed download) will notify us again.
                again = arrived != 0 && state.estimated > limit;
            }
        });
        budget
    }
    /// The bytes counted as written since the budget was made.
    #[cfg(test)]
    pub(crate) fn counted(&self) -> u64 {
        self.accounting.lock().unwrap_or_else(|p| p.into_inner()).written
    }
    pub(crate) fn written(&self, bytes: u64) {
        let mut state = self.accounting.lock().unwrap_or_else(|p| p.into_inner());
        state.written = state.written.saturating_add(bytes);
        state.estimated = state.estimated.saturating_add(bytes);
        if state.initialized && state.estimated > self.limit {
            let _ = self.trigger.try_send(()); // Coalesce notifications while a sweep is running.
        }
    }
}

#[derive(Debug, Default)]
struct PruneReport {
    before: u64,
    after: u64,
    removed: usize,
}
struct Candidate {
    path: PathBuf,
    size: u64,
    modified: SystemTime,
}

fn prune(root: &Path, limit: u64, name: &str) -> io::Result<PruneReport> {
    let mut directories = vec![root.to_owned()];
    let mut candidates = Vec::new();
    let mut report = PruneReport::default();
    while let Some(directory) = directories.pop() {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                directories.push(entry.path());
            } else if kind.is_file() {
                let metadata = match entry.metadata() {
                    Ok(metadata) => metadata,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error),
                };
                report.before = report.before.saturating_add(metadata.len());
                let path = entry.path();
                // Partial bytes count against the budget, but an eviction pass never removes them.
                if path.extension().is_some_and(|extension| extension == "partial") {
                    continue;
                }
                candidates.push(Candidate { path, size: metadata.len(), modified: metadata.modified()? });
            }
            // Symlinks are neither followed nor removed.
        }
    }
    report.after = report.before;
    if report.after <= limit {
        return Ok(report);
    }
    candidates.sort_by(|a, b| a.modified.cmp(&b.modified).then_with(|| a.path.cmp(&b.path)));
    for candidate in candidates {
        if report.after <= limit {
            break;
        }
        let metadata = match fs::symlink_metadata(&candidate.path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                report.after = report.after.saturating_sub(candidate.size);
                continue;
            }
            Err(_) => continue,
        };
        // A download can atomically replace a path while we walk; do not evict the new version
        // based on the old version's age. Its completion notification schedules a later pass.
        if !metadata.is_file()
            || metadata.len() != candidate.size
            || metadata.modified()? != candidate.modified
        {
            continue;
        }
        match fs::remove_file(&candidate.path) {
            Ok(()) => {
                report.after = report.after.saturating_sub(candidate.size);
                report.removed += 1;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                report.after = report.after.saturating_sub(candidate.size)
            }
            Err(error) => log::debug!("{name} tile busy during eviction: {error}"),
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::{File, FileTimes},
        time::{Duration, UNIX_EPOCH},
    };
    /// Terrarium's sweep, as these tests have always called it.
    fn prune(root: &Path, limit: u64) -> io::Result<PruneReport> {
        super::prune(root, limit, "Terrarium")
    }
    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            // Tests run in parallel and the clock can read the same for two of them.
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let path =
                std::env::temp_dir().join(format!("vectorfs-cache-{}-{nanos}-{unique}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn tile(&self, name: &str, size: usize, age: u64) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, vec![42; size]).unwrap();
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(age)))
                .unwrap();
            path
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn evicts_oldest_mtime_first_and_protects_partial_files() {
        let dir = Scratch::new();
        let oldest = dir.tile("14/123/456", 40, 1);
        let middle = dir.tile("14/123/457", 40, 2);
        let newest = dir.tile("14/124/456", 40, 3);
        let partial = dir.tile("14/124/457.partial", 10, 0);
        let result = prune(&dir.0, 100).unwrap();
        assert_eq!((result.before, result.after, result.removed), (130, 90, 1));
        assert!(!oldest.exists());
        assert!(middle.exists());
        assert!(newest.exists());
        assert_eq!(fs::read(partial).unwrap(), vec![42; 10]);
        let again = prune(&dir.0, 100).unwrap();
        assert_eq!((again.after, again.removed), (90, 0));
    }
    #[test]
    fn oversized_tile_is_evicted_but_active_partial_can_temporarily_exceed_cap() {
        let dir = Scratch::new();
        let tile = dir.tile("14/1/2", 128, 1);
        let partial = dir.tile("14/1/3.partial", 80, 0);
        let result = prune(&dir.0, 64).unwrap();
        assert_eq!(result.after, 80);
        assert!(!tile.exists());
        assert_eq!(fs::read(partial).unwrap().len(), 80);
        assert_eq!(prune(&dir.0.join("absent"), 64).unwrap().after, 0);
    }
    #[test]
    fn default_override_and_invalid_limits_are_bounded() {
        assert_eq!(configured_limit(None), 2 * 1024 * 1024 * 1024);
        assert_eq!(configured_limit(Some("64")), 64 * 1024 * 1024);
        assert_eq!(configured_limit(Some("0")), 0);
        for bad in ["", "-1", "invalid", "18446744073709551615"] {
            assert_eq!(configured_limit(Some(bad)), DEFAULT_LIMIT);
        }
    }
    #[test]
    fn worker_sweeps_at_startup_and_after_completed_writes() {
        let dir = Scratch::new();
        let oldest = dir.tile("14/1/1", 40, 1);
        let middle = dir.tile("14/1/2", 80, 2);
        let budget = CacheBudget::for_root(dir.0.clone(), 100, "Terrarium");
        let shared = CacheBudget::for_root(dir.0.clone(), 100, "Terrarium");
        assert!(Arc::ptr_eq(&budget, &shared), "same directory must share one budget");
        let wait = |gone: &Path| {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while gone.exists() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(!gone.exists(), "background sweep did not evict {}", gone.display());
        };
        wait(&oldest);
        let newest = dir.tile("14/1/3", 80, 3);
        shared.written(80);
        wait(&middle);
        assert!(newest.exists());
    }
    #[cfg(unix)]
    #[test]
    fn eviction_does_not_follow_symlinks_out_of_the_cache() {
        let cache = Scratch::new();
        let outside = Scratch::new();
        let keep = outside.tile("unrelated", 80, 0);
        std::os::unix::fs::symlink(&outside.0, cache.0.join("linked")).unwrap();
        assert_eq!(prune(&cache.0, 0).unwrap().removed, 0);
        assert!(keep.exists());
    }
}
