use super::*;
use crate::vector::testing::*;
fn stored(key: TileKey, body: Vec<u8>) -> Stored {
    Stored {
        header: Header {
            schema: 1,
            key,
            generation: generation(),
            hash: hash(&body),
            received: 1,
            validated: 1,
            etag: Some("\"fixture\"".into()),
            modified: None,
            policy: Policy { no_store: false, must_validate: false, fresh_until: 1000 },
        },
        body,
    }
}

/// Scratch canonicalizes its root, so this also covers verbatim drive roots on Windows.
#[test]
fn native_cache_startup_primitives() {
    let dir = Scratch::new();
    let root = dir.0.canonicalize().unwrap();
    reject_components(&root).unwrap();
    let nested = root.join("nested/child");
    ensure_dir(&nested).unwrap();
    reject_components(&nested).unwrap();
    fs::remove_dir_all(&nested).unwrap();
    fs::remove_dir(root.join("nested")).unwrap();

    let disk = Disk::new(root.clone(), CacheLimits::default()).unwrap();
    let held = disk.lock().unwrap();
    let next = OpenOptions::new().write(true).open(root.join(".lock")).unwrap();
    assert!(matches!(next.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
    drop(held);
    next.try_lock().unwrap();
}

#[test]
fn parent_paths_and_non_file_locks_fail_closed() {
    let dir = Scratch::new();
    // Append raw text: PathBuf::join normalizes '..' away for Windows verbatim paths.
    let mut raw = dir.0.as_os_str().to_os_string();
    let sep = std::path::MAIN_SEPARATOR;
    raw.push(format!("{sep}uncreated{sep}..{sep}escaped"));
    assert!(matches!(ensure_dir(Path::new(&raw)), Err(VectorError::Invalid("parent path"))));
    assert!(!dir.0.join("uncreated").exists());
    assert!(!dir.0.join("escaped").exists());

    fs::create_dir(dir.0.join(".lock")).unwrap();
    assert!(matches!(
        Disk::new(dir.0.clone(), CacheLimits::default()),
        Err(VectorError::Invalid("cache lock is not a file"))
    ));
}

#[test]
fn full_airport_region_stays_on_disk_and_survives_restart() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let region = VectorRegion::around(key()).unwrap();
    assert_eq!(region.keys.len(), 81);
    for &k in &region.keys {
        disk.write(&stored(k, FIXTURE.to_vec())).unwrap();
    }
    let reopened = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    for &k in &region.keys {
        let s = reopened.read(&generation(), k).unwrap().unwrap();
        assert_eq!(s.body, FIXTURE);
    }
    let entries = reopened.entries().unwrap();
    assert_eq!(entries.iter().filter(|e| e.tile).count(), 81);
    assert!(entries.iter().map(|e| e.bytes).sum::<u64>() < 4_000_000);
}
#[test]
fn strict_byte_count_replacement_partials_and_corrupt_envelopes() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits { bytes: 3000, entries: 2 }).unwrap();
    let a = key();
    let b = TileKey { x: a.x + 1, ..a };
    let c = TileKey { x: a.x + 2, ..a };
    disk.write(&stored(a, vec![1; 200])).unwrap();
    disk.write(&stored(b, vec![2; 200])).unwrap();
    assert!(disk.read(&generation(), a).unwrap().is_some());
    disk.write(&stored(c, vec![3; 200])).unwrap();
    assert!(disk.read(&generation(), a).unwrap().is_some());
    assert!(disk.read(&generation(), b).unwrap().is_none());
    // Replacement's temporary entry counts too. Evict another eligible entry, retain a until rename.
    disk.write(&stored(a, vec![4; 200])).unwrap();
    assert_eq!(disk.read(&generation(), a).unwrap().unwrap().body, vec![4; 200]);
    let path = disk.path(&generation(), a).unwrap();
    fs::write(path.with_extension("999999-1.partial"), b"torn").unwrap();
    disk.write(&stored(c, vec![3; 200])).unwrap();
    assert!(!path.with_extension("999999-1.partial").exists());
    let mut bytes = fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&path, bytes).unwrap();
    assert!(disk.read(&generation(), a).unwrap().is_none());
    assert!(disk.write(&stored(a, vec![0; 3001])).is_err());
    assert!(disk.entries().unwrap().iter().map(|e| e.bytes).sum::<u64>() <= 3000);
}
#[test]
fn no_store_removes_previous_entry_and_parallel_writers_share_accounting() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits { bytes: 6000, entries: 4 }).unwrap();
    disk.write(&stored(key(), vec![1; 100])).unwrap();
    let mut s = stored(key(), vec![2; 100]);
    s.header.policy.no_store = true;
    disk.write(&s).unwrap();
    assert!(disk.read(&generation(), key()).unwrap().is_none());
    std::thread::scope(|scope| {
        for i in 0..8 {
            let root = dir.0.clone();
            scope.spawn(move || {
                let disk = Disk::new(root, CacheLimits { bytes: 6000, entries: 4 }).unwrap();
                disk.write(&stored(TileKey { x: key().x + i, ..key() }, vec![i as u8; 100])).unwrap();
            });
        }
    });
    let entries = disk.entries().unwrap();
    assert!(entries.len() <= 4);
    assert!(entries.iter().map(|e| e.bytes).sum::<u64>() <= 6000);
}
#[test]
fn quota_reservations_settlements_failures_and_restart_never_reset_allowance() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let region = VectorRegion::around(key()).unwrap();
    for &k in &region.keys {
        let t = disk.reserve(&region, Some(k), MAX_INPUT_BYTES).unwrap();
        disk.settle(&region, t, FIXTURE.len() as u64).unwrap();
    }
    let (_, _, charged, keys) = disk.ledger(&region).unwrap();
    assert_eq!(charged, 81 * 41611);
    assert_eq!(keys.len(), 81);
    // Failed/unknown-length attempts are not settled; they retain their full reservation.
    while disk.reserve(&region, Some(key()), MAX_INPUT_BYTES).is_ok() {}
    let reopened = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    assert!(matches!(
        reopened.reserve(&region, Some(key()), MAX_INPUT_BYTES),
        Err(VectorError::RegionBudgetExceeded)
    ));
    assert!(disk.settle(&region, 0, MAX_INPUT_BYTES + 1).is_err());
    assert!(disk.settle(&region, 0, 0).is_err());
    let ledger = dir.0.join(format!("region-{}.ledger", region.id));
    let mut f = OpenOptions::new().append(true).open(ledger).unwrap();
    f.write_all(b"torn").unwrap();
    drop(f);
    assert!(disk.reserve(&region, None, 1).is_err());
}
#[test]
fn local_pack_is_hash_pinned_read_only_and_cannot_escape_root() {
    let dir = Scratch::new();
    assert!(read_bounded(&dir.0, MAX_PBF_BYTES).is_err());
    let p = dir.0.join("14/4960");
    fs::create_dir_all(&p).unwrap();
    fs::write(p.join("6059.pbf"), FIXTURE).unwrap();
    let manifest = serde_json::json!({"generation":"fixture","attribution":ATTRIBUTION,"tiles":[{"key":key(),"sha256":hash(FIXTURE)}]});
    fs::write(dir.0.join("manifest.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
    let pack = LocalPack::open(&dir.0).unwrap();
    assert_eq!(pack.read(key()).unwrap(), FIXTURE);
    fs::write(p.join("6059.pbf"), b"changed").unwrap();
    assert!(pack.read(key()).is_err());
    assert!(pack.read(TileKey { x: 0, ..key() }).is_err());
}
#[cfg(unix)]
#[test]
fn symlinks_in_cache_and_pack_are_rejected() {
    use std::os::unix::fs::symlink;
    let dir = Scratch::new();
    let outside = Scratch::new();
    symlink(&outside.0, dir.0.join("linked")).unwrap();
    assert!(Disk::new(dir.0.join("linked/cache"), CacheLimits::default()).is_err());
    assert!(Disk::new(dir.0.clone(), CacheLimits::default()).is_err());
    // lstat("link/") and lstat("link/.") follow the link. Validation must still inspect
    // the link itself before canonicalization or creating a cache lock outside the root.
    for suffix in ["/", "/."] {
        let mut raw = dir.0.join("linked").into_os_string();
        raw.push(suffix);
        assert!(Disk::new(PathBuf::from(raw), CacheLimits::default()).is_err());
    }
    assert!(outside.0.read_dir().unwrap().next().is_none());
}

#[test]
fn startup_trims_old_tiles_and_only_removes_owned_abandoned_partials() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    for i in 0..4 {
        disk.write(&stored(TileKey { x: key().x + i, ..key() }, vec![1; 100])).unwrap();
    }
    let path = disk.path(&generation(), key()).unwrap();
    fs::write(path.with_extension("12345-1.partial"), b"torn").unwrap();
    fs::write(dir.0.join("unrelated.partial"), b"keep").unwrap();
    fs::write(dir.0.join("generation.12345-2.partial"), b"torn").unwrap();
    let d = Disk::new(dir.0.clone(), CacheLimits { bytes: 3000, entries: 2 }).unwrap();
    assert_eq!(d.entries().unwrap().iter().filter(|e| e.tile).count(), 2);
    assert!(!path.with_extension("12345-1.partial").exists());
    assert!(!dir.0.join("generation.12345-2.partial").exists());
    assert_eq!(fs::read(dir.0.join("unrelated.partial")).unwrap(), b"keep");
}

#[test]
#[ignore = "manual external-drive 8192-entry inventory measurement"]
fn measure_full_cache_inventory_walk() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let generation = generation();
    for x in 100..164 {
        let path = dir.0.join(&generation.fingerprint).join("14").join(x.to_string());
        fs::create_dir_all(&path).unwrap();
        for y in 100..228 {
            fs::write(path.join(format!("{y}.vft")), [0_u8; 32]).unwrap();
        }
    }
    let mut millis = Vec::new();
    for _ in 0..5 {
        let start = std::time::Instant::now();
        let entries = disk.entries().unwrap();
        let elapsed = start.elapsed();
        assert_eq!(entries.len(), 8192);
        std::hint::black_box(entries);
        millis.push(elapsed.as_secs_f64() * 1000.0);
    }
    eprintln!(
        "8192-entry cache inventory at {}: {millis:?} ms (freshly created/warm metadata; no cold-cache claim)",
        dir.0.display()
    );
}
