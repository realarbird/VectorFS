use super::*;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};
/// The vector tiles' folder under the cache root.
pub(crate) const CACHE_DIR: &str = "openfreemap/v1";
const MAX_HEADER: usize = 16 * 1024;
const MAX_ENVELOPE: usize = MAX_PBF_BYTES + MAX_HEADER + 4;
#[derive(Clone, Copy, Debug)]
pub struct CacheLimits {
    pub bytes: u64,
    pub entries: usize,
}
impl Default for CacheLimits {
    fn default() -> Self {
        Self { bytes: 200_000_000, entries: 8192 }
    }
}
impl CacheLimits {
    pub fn from_env() -> Result<Self> {
        let mut limits = Self::default();
        if let Some(s) = std::env::var_os("VFS_VECTOR_CACHE_MB") {
            let n = s
                .to_str()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|n| *n > 0)
                .ok_or(VectorError::Invalid("VFS_VECTOR_CACHE_MB"))?;
            limits.bytes =
                n.checked_mul(1024 * 1024).ok_or(VectorError::Invalid("VFS_VECTOR_CACHE_MB overflow"))?;
        }
        Ok(limits)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Policy {
    pub no_store: bool,
    pub must_validate: bool,
    pub fresh_until: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Header {
    pub schema: u8,
    pub key: TileKey,
    pub generation: Generation,
    pub hash: String,
    pub received: u64,
    pub validated: u64,
    pub etag: Option<String>,
    pub modified: Option<String>,
    pub policy: Policy,
}
#[derive(Debug)]
pub(super) struct Stored {
    pub header: Header,
    pub body: Vec<u8>,
}
impl Stored {
    pub fn validate(&self, key: TileKey, generation: &Generation) -> bool {
        self.header.schema == 1
            && self.header.key == key
            && self.header.generation == *generation
            && self.body.len() <= MAX_PBF_BYTES
            && self.header.hash == hash(&self.body)
            && self.header.etag.as_ref().is_none_or(|v| valid_validator(v))
            && self.header.modified.as_ref().is_none_or(|v| valid_validator(v))
            && !self.header.policy.no_store
    }
    fn encode(&self) -> Result<Vec<u8>> {
        let header = serde_json::to_vec(&self.header)?;
        if header.len() > MAX_HEADER || self.body.len() > MAX_PBF_BYTES {
            return Err(VectorError::Limit("cache envelope"));
        }
        let mut b = Vec::with_capacity(4 + header.len() + self.body.len());
        b.extend_from_slice(&(header.len() as u32).to_le_bytes());
        b.extend(header);
        b.extend(&self.body);
        Ok(b)
    }
    fn decode(bytes: &[u8]) -> Result<Self> {
        let n = u32::from_le_bytes(
            bytes.get(..4).ok_or(VectorError::Invalid("cache header"))?.try_into().unwrap(),
        ) as usize;
        if n > MAX_HEADER {
            return Err(VectorError::Limit("cache header"));
        }
        let header =
            serde_json::from_slice(bytes.get(4..4 + n).ok_or(VectorError::Invalid("cache header length"))?)?;
        let body = bytes[4 + n..].to_vec();
        Ok(Self { header, body })
    }
}
pub(super) fn valid_validator(v: &str) -> bool {
    v.len() <= 1024 && !v.is_empty() && v.bytes().all(|b| (32..=126).contains(&b))
}
#[derive(Clone)]
pub(super) struct Disk {
    pub root: PathBuf,
    limits: CacheLimits,
}
struct Entry {
    path: PathBuf,
    bytes: u64,
    modified: SystemTime,
    evictable: bool,
    tile: bool,
}
impl Disk {
    pub fn new(root: PathBuf, limits: CacheLimits) -> Result<Self> {
        if limits.bytes == 0 || limits.entries == 0 {
            return Err(VectorError::Invalid("empty disk budget"));
        }
        ensure_dir(&root)?;
        let disk = Self { root: root.canonicalize()?, limits };
        let _lock = disk.lock()?;
        let mut entries = disk.entries()?;
        for e in &entries {
            if owned_partial(&disk.root, &e.path) {
                fs::remove_file(&e.path)?;
            }
        }
        entries.retain(|e| !owned_partial(&disk.root, &e.path));
        entries.sort_by_key(|e| e.modified);
        let mut used: u64 = entries.iter().map(|e| e.bytes).sum();
        let mut count = entries.iter().filter(|e| e.tile).count();
        for e in entries.iter().filter(|e| e.evictable) {
            if used <= limits.bytes && count <= limits.entries {
                break;
            }
            fs::remove_file(&e.path)?;
            used -= e.bytes;
            count -= usize::from(e.tile);
        }
        if used > limits.bytes || count > limits.entries {
            return Err(VectorError::Limit("cache startup budget"));
        }
        Ok(disk)
    }
    fn lock(&self) -> Result<File> {
        let path = self.root.join(".lock");
        reject_symlink(&path)?;
        if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
            return Err(VectorError::Invalid("cache lock is not a file"));
        }
        let f = OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
        f.lock()?;
        Ok(f)
    }
    fn path(&self, g: &Generation, key: TileKey) -> Result<PathBuf> {
        if !valid_hash(&g.fingerprint) || vector_key(key)? != key {
            return Err(VectorError::Invalid("cache identity"));
        }
        Ok(self
            .root
            .join(&g.fingerprint)
            .join(key.z.to_string())
            .join(key.x.to_string())
            .join(format!("{}.vft", key.y)))
    }
    pub fn read(&self, g: &Generation, key: TileKey) -> Result<Option<Stored>> {
        let _lock = self.lock()?;
        let path = self.path(g, key)?;
        reject_components(&path)?;
        if !path.exists() {
            return Ok(None);
        }
        let result = read_bounded(&path, MAX_ENVELOPE).and_then(|b| Stored::decode(&b));
        match result {
            Ok(s) if s.validate(key, g) => {
                // Update disk LRU without rewriting content. Timestamp is not cache freshness.
                File::options()
                    .write(true)
                    .open(&path)?
                    .set_times(fs::FileTimes::new().set_modified(SystemTime::now()))?;
                Ok(Some(s))
            }
            _ => {
                fs::remove_file(path)?;
                Ok(None)
            }
        }
    }
    pub fn write(&self, s: &Stored) -> Result<()> {
        let _lock = self.lock()?;
        let path = self.path(&s.header.generation, s.header.key)?;
        if s.header.policy.no_store {
            reject_components(&path)?;
            if path.exists() {
                fs::remove_file(path)?;
            }
            return Ok(());
        }
        if !s.validate(s.header.key, &s.header.generation) {
            return Err(VectorError::Invalid("cache store identity"));
        }
        let bytes = s.encode()?;
        self.replace(&path, &bytes, true)
    }
    fn entries(&self) -> Result<Vec<Entry>> {
        fn walk(root: &Path, path: &Path, out: &mut Vec<Entry>, depth: usize) -> Result<()> {
            if depth > 4 || out.len() > 65536 {
                return Err(VectorError::Limit("cache directory inventory"));
            }
            for item in fs::read_dir(path)? {
                let item = item?;
                let t = item.file_type()?;
                if t.is_symlink() {
                    return Err(VectorError::Invalid("symlink in vector cache"));
                }
                if t.is_dir() {
                    walk(root, &item.path(), out, depth + 1)?;
                } else if t.is_file() && item.file_name() != ".lock" {
                    let p = item.path();
                    let extension = p.extension().and_then(|s| s.to_str()).unwrap_or("");
                    let tile = owned_tile_path(root, &p) && (extension == "vft" || extension == "partial");
                    let m = item.metadata()?;
                    out.push(Entry {
                        path: p,
                        bytes: m.len(),
                        modified: m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                        evictable: tile,
                        tile,
                    });
                }
            }
            Ok(())
        }
        let mut entries = Vec::new();
        walk(&self.root, &self.root, &mut entries, 0)?;
        Ok(entries)
    }
    fn replace(&self, path: &Path, bytes: &[u8], tile: bool) -> Result<()> {
        reject_components(path)?;
        ensure_dir(path.parent().unwrap())?;
        let mut entries = self.entries()?;
        // Under the cross-process root lock all *.partial writers have finished or crashed.
        for e in &entries {
            if owned_partial(&self.root, &e.path) {
                fs::remove_file(&e.path)?;
            }
        }
        entries.retain(|e| !owned_partial(&self.root, &e.path));
        let mut used: u64 = entries.iter().map(|e| e.bytes).sum();
        let mut count = entries.iter().filter(|e| e.tile).count();
        entries.sort_by_key(|e| e.modified);
        // Both the previous completed file and new temporary file count during replacement.
        for e in entries.iter().filter(|e| e.evictable && e.path != path) {
            if used + bytes.len() as u64 <= self.limits.bytes
                && count + usize::from(tile) <= self.limits.entries
            {
                break;
            }
            fs::remove_file(&e.path)?;
            used -= e.bytes;
            count -= usize::from(e.tile);
        }
        if used + bytes.len() as u64 > self.limits.bytes || count + usize::from(tile) > self.limits.entries {
            return Err(VectorError::Limit("disk cache"));
        }
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let partial = path.with_extension(format!(
            "{}-{}.partial",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut f = OpenOptions::new().write(true).create_new(true).open(&partial)?;
        let result = (|| -> Result<()> {
            f.write_all(bytes)?;
            f.sync_all()?;
            drop(f);
            // rename replaces on macOS; Windows requires removing the destination first. Under
            // our lock readers see old or new. A crash in this gap is a safe cache miss; ledger
            // replacement uses a separate append-only journal and never has this gap.
            #[cfg(windows)]
            if path.exists() {
                fs::remove_file(path)?;
            }
            fs::rename(&partial, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(partial);
        }
        result
    }
    pub fn metadata(&self) -> Result<Option<Generation>> {
        let _lock = self.lock()?;
        let path = self.root.join("generation.json");
        reject_components(&path)?;
        if !path.exists() {
            return Ok(None);
        }
        let b = read_bounded(&path, MAX_METADATA_BYTES as usize)?;
        let g: Generation = serde_json::from_slice(&b)?;
        if Generation::from_template(g.template.clone())? != g {
            return Err(VectorError::Invalid("stored generation"));
        }
        Ok(Some(g))
    }
    pub fn save_metadata(&self, g: &Generation) -> Result<()> {
        let _lock = self.lock()?;
        self.replace(&self.root.join("generation.json"), &serde_json::to_vec(g)?, false)
    }
    /// Append-only request journal. A torn tail fails closed. An unsettled reservation charges
    /// its full input ceiling after restart; only verified Content-Length permits settlement.
    pub(super) fn ledger(
        &self,
        region: &VectorRegion,
    ) -> Result<(PathBuf, Vec<Journal>, u64, BTreeSet<TileKey>)> {
        let path = self.root.join(format!("region-{}.ledger", region.id));
        reject_components(&path)?;
        let mut records = Vec::new();
        let mut reservations = BTreeMap::new();
        let mut keys = BTreeSet::new();
        if path.exists() {
            let b = read_bounded(&path, 8 * 1024 * 1024)?;
            if !b.is_empty() && b.last() != Some(&b'\n') {
                return Err(VectorError::Invalid("torn region ledger"));
            }
            for line in b.split(|b| *b == b'\n').filter(|b| !b.is_empty()) {
                let record: Journal = serde_json::from_slice(line)?;
                match &record {
                    Journal::Reserve { id, bytes, key } => {
                        if *bytes > MAX_INPUT_BYTES || reservations.insert(*id, (*bytes, false)).is_some() {
                            return Err(VectorError::Invalid("ledger reservation"));
                        }
                        if let Some(k) = key {
                            if !region.keys.contains(k) {
                                return Err(VectorError::Invalid("ledger key"));
                            }
                            keys.insert(*k);
                        }
                    }
                    Journal::Settle { id, bytes } => {
                        let entry =
                            reservations.get_mut(id).ok_or(VectorError::Invalid("unknown reservation"))?;
                        if entry.1 || *bytes > entry.0 {
                            return Err(VectorError::Invalid("invalid settlement"));
                        }
                        *entry = (*bytes, true);
                    }
                }
                records.push(record);
            }
        }
        let charged = reservations.values().map(|(n, _)| n).sum();
        Ok((path, records, charged, keys))
    }
    fn append(&self, path: &Path, record: &Journal) -> Result<()> {
        let mut b = serde_json::to_vec(record)?;
        b.push(b'\n');
        let used: u64 = self.entries()?.iter().map(|e| e.bytes).sum();
        if used + b.len() as u64 > self.limits.bytes {
            return Err(VectorError::Limit("ledger disk budget"));
        }
        let mut f = OpenOptions::new().create(true).append(true).open(path)?;
        f.write_all(&b)?;
        f.sync_all()?;
        Ok(())
    }
    pub fn reserve(&self, region: &VectorRegion, key: Option<TileKey>, bytes: u64) -> Result<u64> {
        let _lock = self.lock()?;
        let (path, records, charged, mut keys) = self.ledger(region)?;
        if let Some(k) = key {
            if !region.keys.contains(&k) {
                return Err(VectorError::Invalid("outside region"));
            }
            keys.insert(k);
        }
        if keys.len() > 3000 || bytes > MAX_INPUT_BYTES || charged.saturating_add(bytes) > 50_000_000 {
            return Err(VectorError::RegionBudgetExceeded);
        }
        let id = records.len() as u64;
        self.append(&path, &Journal::Reserve { id, bytes, key })?;
        Ok(id)
    }
    pub fn settle(&self, region: &VectorRegion, id: u64, bytes: u64) -> Result<()> {
        let _lock = self.lock()?;
        let (path, records, _, _) = self.ledger(region)?;
        let max = records
            .iter()
            .find_map(|r| match r {
                Journal::Reserve { id: i, bytes, .. } if *i == id => Some(*bytes),
                _ => None,
            })
            .ok_or(VectorError::Invalid("unknown reservation"))?;
        if bytes > max || records.iter().any(|r| matches!(r,Journal::Settle{id:i,..} if *i==id)) {
            return Err(VectorError::Invalid("invalid settlement"));
        }
        self.append(&path, &Journal::Settle { id, bytes })
    }
}
#[derive(Serialize, Deserialize)]
pub(super) enum Journal {
    Reserve { id: u64, bytes: u64, key: Option<TileKey> },
    Settle { id: u64, bytes: u64 },
}

/// Removes this cache's own files under `root`, under its lock: tiles, partials,
/// `generation.json` and the region ledgers, and the tile folders they leave empty. Anything else
/// stays. For `crate::cache::clear`, before any stream opens the cache.
pub(crate) fn clear(root: &Path) -> Result<usize> {
    let disk = Disk { root: root.canonicalize()?, limits: CacheLimits::default() };
    let _lock = disk.lock()?;
    let mut removed = 0;
    for e in disk.entries()? {
        let name = e.path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let at_root = e.path.parent() == Some(disk.root.as_path());
        let ledger =
            name.strip_prefix("region-").and_then(|s| s.strip_suffix(".ledger")).is_some_and(valid_hash);
        if e.tile || owned_partial(&disk.root, &e.path) || at_root && (name == "generation.json" || ledger) {
            fs::remove_file(&e.path)?;
            removed += 1;
            // A tile's x, z and generation folders, deepest first, while they are empty.
            if e.tile {
                for folder in e.path.ancestors().skip(1).take(3) {
                    if fs::remove_dir(folder).is_err() {
                        break;
                    }
                }
            }
        }
    }
    Ok(removed)
}
fn owned_partial(root: &Path, path: &Path) -> bool {
    if owned_tile_path(root, path) && path.extension().is_some_and(|s| s == "partial") {
        return true;
    }
    path.parent() == Some(root)
        && path
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix("generation."))
            .and_then(|s| s.strip_suffix(".partial"))
            .and_then(|s| s.split_once('-'))
            .is_some_and(|(pid, seq)| pid.parse::<u32>().is_ok() && seq.parse::<u64>().is_ok())
}
fn owned_tile_path(root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(root) else {
        return false;
    };
    let parts: Vec<_> = relative.iter().filter_map(|s| s.to_str()).collect();
    if parts.len() != 4 || !valid_hash(parts[0]) {
        return false;
    }
    let name: Vec<_> = parts[3].split('.').collect();
    let (Ok(x), Ok(y)) = (parts[2].parse::<u32>(), name[0].parse::<u32>()) else {
        return false;
    };
    path_zoom(parts[1], x, y)
        && ((name.len() == 2 && name[1] == "vft")
            || (name.len() == 3
                && name[2] == "partial"
                && name[1]
                    .split_once('-')
                    .is_some_and(|(pid, seq)| pid.parse::<u32>().is_ok() && seq.parse::<u64>().is_ok())))
}
fn reject_symlink(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => Err(VectorError::Invalid("symlink")),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
fn reject_components(path: &Path) -> Result<()> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(VectorError::Invalid("parent path"));
    }
    // Each ancestor is a complete filesystem path. Building paths one component at a time
    // probes a bare Windows verbatim drive prefix (\\?\C:) before its root separator:
    // that opens the volume, whose GetFileInformationByHandle fails with error 1.
    // Keep checking the complete root and every child, and propagate all actual path errors.
    // Strip trailing separators and non-leading '.' without resolving links: otherwise
    // lstat("link/") follows the link and ancestors() never visits "link" itself.
    let normalized: PathBuf = path.components().collect();
    let ancestors: Vec<_> = normalized.ancestors().collect();
    for ancestor in ancestors.into_iter().rev() {
        reject_symlink(ancestor)?;
    }
    Ok(())
}
fn ensure_dir(path: &Path) -> Result<()> {
    reject_components(path)?;
    fs::create_dir_all(path)?;
    reject_components(path)
}
pub(super) fn read_bounded(path: &Path, max: usize) -> Result<Vec<u8>> {
    reject_components(path)?;
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(VectorError::Invalid("not a file"));
    }
    let f = File::open(path)?;
    if !f.metadata()?.is_file() {
        return Err(VectorError::Invalid("not a file"));
    }
    let mut b = Vec::new();
    f.take(max as u64 + 1).read_to_end(&mut b)?;
    if b.len() > max {
        return Err(VectorError::Limit("file"));
    }
    Ok(b)
}

/// Read-only, hash-pinned region pack. Manifest paths are derived from validated XYZ keys;
/// the manifest cannot request network access or provide arbitrary file paths.
#[derive(Clone, Debug)]
pub struct LocalPack {
    root: PathBuf,
    pub(crate) generation: String,
    hashes: BTreeMap<TileKey, String>,
    pub attribution: String,
}
impl LocalPack {
    /// Manifest JSON: {"generation":"...", "attribution":"...", "tiles":[{"key":...,"sha256":"..."}]}.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        reject_components(root.as_ref())?;
        let root = root.as_ref().canonicalize()?;
        #[derive(Deserialize)]
        struct Manifest {
            generation: String,
            attribution: String,
            tiles: Vec<PackEntry>,
        }
        #[derive(Deserialize)]
        struct PackEntry {
            key: TileKey,
            sha256: String,
        }
        let m: Manifest = serde_json::from_slice(&read_bounded(&root.join("manifest.json"), 1024 * 1024)?)?;
        if m.generation.is_empty()
            || m.generation.len() > 256
            || m.attribution.is_empty()
            || m.attribution.len() > 4096
            || m.tiles.len() > 3000
        {
            return Err(VectorError::Invalid("local pack metadata"));
        }
        let mut hashes = BTreeMap::new();
        for entry in m.tiles {
            if vector_key(entry.key)? != entry.key
                || !valid_hash(&entry.sha256)
                || hashes.insert(entry.key, entry.sha256).is_some()
            {
                return Err(VectorError::Invalid("local pack identity"));
            }
        }
        Ok(Self { root, generation: m.generation, attribution: m.attribution, hashes })
    }
    pub(crate) fn read(&self, key: TileKey) -> Result<Vec<u8>> {
        let expected = self.hashes.get(&key).ok_or(VectorError::Invalid("tile absent from local pack"))?;
        let b = read_bounded(
            &self.root.join(key.z.to_string()).join(key.x.to_string()).join(format!("{}.pbf", key.y)),
            MAX_PBF_BYTES,
        )?;
        if hash(&b) != *expected {
            return Err(VectorError::Invalid("pack hash"));
        }
        Ok(b)
    }
}
#[cfg(test)]
mod tests;
