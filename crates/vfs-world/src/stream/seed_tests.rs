//! m8-offline-seed.md gate 2, elevation: the cache first, then the seed, then the network, with
//! temporary cache and seed folders and a stand-in network that records what it's asked.
use super::*;

/// Temporary cache and seed roots, removed on drop.
struct Folders {
    root: PathBuf,
}

impl Folders {
    fn new(name: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("vfs-seed-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("cache")).unwrap();
        std::fs::create_dir_all(root.join("seed")).unwrap();
        Self { root }
    }
    fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }
    fn seed(&self) -> PathBuf {
        self.root.join("seed")
    }
    /// Every file under the cache root.
    fn cached_files(&self) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let mut folders = vec![self.cache()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() { folders.push(path) } else { files.push(path) }
            }
        }
        files
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn put(root: &Path, key: TileKey, bytes: &[u8]) {
    let path = root.join(TERRARIUM_DIR).join(tile_path(key));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A tile's stand-in decoding: bytes that begin "tile" are a tile, anything else is damaged.
fn decode(_key: TileKey, bytes: &[u8]) -> Result<Vec<u8>, WorldError> {
    if bytes.starts_with(b"tile") { Ok(bytes.to_vec()) } else { Err(WorldError::Tile("not a tile")) }
}

/// The network's stand-in: what it answers, and the URLs it was asked for.
struct Network {
    answer: Result<Vec<u8>, &'static str>,
    asked: Mutex<Vec<String>>,
}

impl Network {
    fn answering(bytes: &[u8]) -> Self {
        Self { answer: Ok(bytes.to_vec()), asked: Mutex::default() }
    }
    fn failing() -> Self {
        Self { answer: Err("no network"), asked: Mutex::default() }
    }
    fn get(&self, url: &str) -> Result<Vec<u8>, WorldError> {
        self.asked.lock().unwrap().push(url.to_owned());
        self.answer.clone().map_err(|e| WorldError::Fetch(e.into()))
    }
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

/// Terrarium over the folders as the app reads it: the budget, the seed layer and `load`.
struct Reader {
    source: TileSource,
    budget: Arc<CacheBudget>,
    seed: Option<SeedLayer>,
}

impl Reader {
    fn new(folders: &Folders, seeded: bool) -> Self {
        let source = terrarium(Some(folders.cache()), seeded.then(|| folders.seed()));
        let budget = CacheBudget::for_root(source.cache.clone().unwrap(), u64::MAX, "Terrarium");
        let seed = source.seed.clone().map(|root| SeedLayer::new(root, "elevation"));
        Self { source, budget, seed }
    }
    fn load(&self, key: TileKey, network: &Network) -> Result<Vec<u8>, WorldError> {
        load(&self.source, key, Some(&self.budget), self.seed.as_ref(), &decode, &|url| network.get(url))
    }
    fn seed(&self) -> &SeedLayer {
        self.seed.as_ref().unwrap()
    }
}

fn key() -> TileKey {
    TileKey::at(43.6073_f64.to_radians(), (-110.7377_f64).to_radians(), CONTACT_ZOOM).unwrap()
}

/// Gate 2(a): a tile in the seed and not in the cache is read from the seed; nothing is written
/// to the cache, the budget counts nothing and the network isn't asked.
#[test]
fn a_tile_only_in_the_seed_is_read_from_it_writing_and_counting_nothing() {
    let folders = Folders::new("elevation-a");
    put(&folders.seed(), key(), b"tile from the seed");
    let reader = Reader::new(&folders, true);
    let network = Network::answering(b"tile from the network");
    assert_eq!(reader.load(key(), &network).unwrap(), b"tile from the seed");
    assert!(network.asked().is_empty(), "the network isn't asked");
    assert!(folders.cached_files().is_empty(), "nothing is written to the cache");
    assert_eq!(reader.budget.counted(), 0, "the budget counts nothing");
    assert!(reader.seed().was_hit());
    assert_eq!(reader.seed().warnings(), 0);
}

/// Gate 2(b): a tile in both is read from the cache, and the seed isn't read.
#[test]
fn a_tile_in_the_cache_and_the_seed_is_read_from_the_cache() {
    let folders = Folders::new("elevation-b");
    put(&folders.cache(), key(), b"tile from the cache");
    put(&folders.seed(), key(), b"tile from the seed");
    let reader = Reader::new(&folders, true);
    let network = Network::answering(b"tile from the network");
    assert_eq!(reader.load(key(), &network).unwrap(), b"tile from the cache");
    assert!(network.asked().is_empty());
    assert!(!reader.seed().was_hit(), "the seed isn't read on a cache hit");
}

/// Gate 2(c): a tile in neither is fetched, as now: the network is asked for Terrarium's URL, and
/// the tile is kept in the cache and counted.
#[test]
fn a_tile_in_neither_is_fetched_and_kept() {
    let folders = Folders::new("elevation-c");
    let reader = Reader::new(&folders, true);
    let network = Network::answering(b"tile from the network");
    assert_eq!(reader.load(key(), &network).unwrap(), b"tile from the network");
    let k = key();
    assert_eq!(
        network.asked(),
        [format!("https://elevation-tiles-prod.s3.amazonaws.com/terrarium/{}/{}/{}.png", k.z, k.x, k.y)]
    );
    let kept = folders.cache().join(TERRARIUM_DIR).join(tile_path(k));
    assert_eq!(std::fs::read(kept).unwrap(), b"tile from the network");
    assert_eq!(reader.budget.counted(), b"tile from the network".len() as u64);
    assert!(!folders.seed().join(TERRARIUM_DIR).exists(), "nothing is written into the seed");
    assert!(!reader.seed().was_hit());
}

/// Gate 2(e): a damaged seed file is read past to the network, with one warning however often
/// it's read past.
#[test]
fn a_damaged_seed_tile_is_read_past_to_the_network_with_one_warning() {
    let folders = Folders::new("elevation-e");
    put(&folders.seed(), key(), b"damaged");
    let reader = Reader::new(&folders, true);
    let offline = Network::failing();
    for _ in 0..3 {
        assert!(reader.load(key(), &offline).is_err());
    }
    assert_eq!(offline.asked().len(), 3, "each try goes to the network");
    assert_eq!(reader.seed().warnings(), 1, "one warning");
    let online = Network::answering(b"tile from the network");
    assert_eq!(reader.load(key(), &online).unwrap(), b"tile from the network");
    assert_eq!(reader.seed().warnings(), 1);
    assert!(!reader.seed().was_hit());
    assert_eq!(std::fs::read(folders.seed().join(TERRARIUM_DIR).join(tile_path(key()))).unwrap(), b"damaged");
}

/// Gate 2(f), for the reader itself: with no seed root a seed folder's tiles are never read.
#[test]
fn with_no_seed_root_the_seed_folder_is_not_read() {
    let folders = Folders::new("elevation-f");
    put(&folders.seed(), key(), b"tile from the seed");
    let reader = Reader::new(&folders, false);
    assert!(reader.seed.is_none());
    assert!(reader.source.seed.is_none());
    let network = Network::answering(b"tile from the network");
    assert_eq!(reader.load(key(), &network).unwrap(), b"tile from the network");
    assert_eq!(network.asked().len(), 1);
}

/// The source the app builds: Terrarium's folder under each root.
#[test]
fn terrarium_keeps_its_folder_under_the_cache_and_the_seed() {
    let source = terrarium(Some(PathBuf::from("cache")), Some(PathBuf::from("seed")));
    assert_eq!(source.cache, Some(PathBuf::from("cache").join("terrarium")));
    assert_eq!(source.seed, Some(PathBuf::from("seed").join("terrarium")));
    assert_eq!(terrarium(None, None).seed, None);
}
