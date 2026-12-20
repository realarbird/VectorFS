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
    let now = 10 * HOUR_MS;
    let region = VectorRegion::around(key()).unwrap();
    for &k in &region.keys {
        let t = disk.reserve(Some(k), MAX_INPUT_BYTES, now).unwrap();
        disk.settle(t, FIXTURE.len() as u64, now).unwrap();
    }
    assert_eq!(disk.hour(now).unwrap().spent(now), (81, 81 * 41611));
    // Failed/unknown-length attempts are not settled; they keep their full reservation.
    let mut n = 81;
    while disk.reserve(Some(key()), MAX_INPUT_BYTES, now).is_ok() {
        n += 1;
    }
    assert_eq!(n, 81 + (HOURLY_BYTES - 81 * 41611) / MAX_INPUT_BYTES, "the bytes ran out first");
    let reopened = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    assert!(matches!(
        reopened.reserve(Some(key()), MAX_INPUT_BYTES, now),
        Err(VectorError::Deferred(until)) if until == now + HOUR_MS
    ));
    assert!(disk.settle(0, MAX_INPUT_BYTES + 1, now).is_err());
    assert!(disk.settle(0, 0, now).is_err(), "settled already");
    assert!(disk.settle(n + 7, 0, now).is_err(), "unknown");
    assert!(disk.reserve(None, MAX_INPUT_BYTES + 1, now).is_err());
}
/// Settled `n` requests of `bytes` each at `at`, `at + 1`, ...
fn answered(disk: &Disk, n: usize, bytes: u64, at: u64) {
    for i in 0..n as u64 {
        let id = disk.reserve(Some(key()), MAX_INPUT_BYTES, at + i).unwrap();
        disk.settle(id, bytes, at + i).unwrap();
    }
}
/// buildings-along-the-route.md, gate 1: (a) 1,000 answered requests in an hour go, and the
/// 1,001st waits until the first is an hour old; (b) so does a request that would take the hour
/// past 40,000,000 bytes.
#[test]
fn the_hour_holds_a_thousand_requests_and_forty_megabytes() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let t = 10 * HOUR_MS;
    answered(&disk, HOURLY_REQUESTS, 10, t);
    let late = t + 30 * 60_000;
    assert!(
        matches!(disk.reserve(None, MAX_METADATA_BYTES, late), Err(VectorError::Deferred(u)) if u == t + HOUR_MS)
    );
    assert!(
        matches!(disk.reserve(None, 1, t + HOUR_MS - 1), Err(VectorError::Deferred(u)) if u == t + HOUR_MS)
    );
    disk.reserve(None, MAX_METADATA_BYTES, t + HOUR_MS).unwrap();
    // The next waits for the second.
    assert!(
        matches!(disk.reserve(None, 1, t + HOUR_MS), Err(VectorError::Deferred(u)) if u == t + HOUR_MS + 1)
    );

    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    // 18 tiles of 2,000,000 bytes, then one of 1,000,000 and one of 1,500,000: 38,500,000 in all.
    // Each reserved its 2 MiB ceiling first.
    answered(&disk, 18, 2_000_000, t);
    answered(&disk, 1, 1_000_000, t + 100);
    answered(&disk, 1, 1_500_000, t + 101);
    assert_eq!(disk.hour(t + 200).unwrap().spent(t + 200), (20, 38_500_000));
    assert!(
        matches!(
            disk.reserve(Some(key()), MAX_INPUT_BYTES, t + 200),
            Err(VectorError::Deferred(u)) if u == t + HOUR_MS
        ),
        "2 MiB more would pass 40,000,000"
    );
    disk.reserve(None, MAX_METADATA_BYTES, t + 200).unwrap();
    disk.reserve(Some(key()), MAX_INPUT_BYTES, t + HOUR_MS).unwrap();
}
/// Gate 2: a new cache on the same root, in the same hour, defers as the old one would have.
#[test]
fn a_restart_keeps_the_hour() {
    let dir = Scratch::new();
    let t = 10 * HOUR_MS;
    answered(&Disk::new(dir.0.clone(), CacheLimits::default()).unwrap(), HOURLY_REQUESTS, 10, t);
    let reopened = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    assert!(
        matches!(reopened.reserve(None, 1, t + 1_000), Err(VectorError::Deferred(u)) if u == t + HOUR_MS)
    );
}
/// Gate 3: 2,000 requests that got no answer, then 1,000 answered, all go in one hour.
#[test]
fn a_request_with_no_answer_costs_the_hour_nothing() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let t = 10 * HOUR_MS;
    for i in 0..2_000 {
        let id = disk.reserve(None, MAX_METADATA_BYTES, t + i).unwrap();
        disk.unanswered(id, t + i).unwrap();
    }
    assert_eq!(disk.hour(t + 2_000).unwrap().spent(t + 2_000), (0, 0));
    // An answer with no body, a 304's, still counts as a request.
    let id = disk.reserve(Some(key()), MAX_INPUT_BYTES, t + 2_000).unwrap();
    disk.settle(id, 0, t + 2_000).unwrap();
    assert_eq!(disk.hour(t + 2_000).unwrap().spent(t + 2_000), (1, 0));
    answered(&disk, HOURLY_REQUESTS - 1, 10, t + 2_001);
    assert!(disk.reserve(None, 1, t + 4_000).is_err(), "and then the hour is spent");
}
/// Gate 4: a torn last line counts as one 2 MiB request at the file's modification time (here,
/// the fake clock's `now`, which is earlier), and the journal is written again whole.
#[test]
fn a_torn_line_costs_one_full_request_for_an_hour() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let t = 10 * HOUR_MS;
    answered(&disk, HOURLY_REQUESTS - 1, 10, t);
    let journal = dir.0.join(JOURNAL);
    let mut f = OpenOptions::new().append(true).open(&journal).unwrap();
    f.write_all(b"{\"Reserve\":{\"id\":5000,\"at\":").unwrap();
    drop(f);
    let now = t + 10 * 60_000;
    let hour = disk.hour(now).unwrap();
    assert!(hour.dirty);
    assert_eq!(hour.spent(now), (HOURLY_REQUESTS, (HOURLY_REQUESTS as u64 - 1) * 10 + MAX_INPUT_BYTES));
    assert!(matches!(disk.reserve(None, 1, now), Err(VectorError::Deferred(u)) if u == t + HOUR_MS));
    // Written again whole: every line reads, and the torn one is a reservation at `now`.
    let text = fs::read_to_string(&journal).unwrap();
    assert!(text.ends_with('\n'));
    let records: Vec<Journal> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert!(records.contains(&Journal::Reserve { id: 999, at: now, bytes: MAX_INPUT_BYTES, key: None }));
    // An hour on, the torn line no longer counts.
    disk.reserve(None, 1, now + HOUR_MS).unwrap();
    assert_eq!(disk.hour(now + HOUR_MS).unwrap().spent(now + HOUR_MS), (1, 1));
    // A line that doesn't read counts the same, and a journal past its bound counts as the hour.
    fs::write(&journal, b"not json\n").unwrap();
    assert_eq!(disk.hour(now).unwrap().spent(now), (1, MAX_INPUT_BYTES));
    fs::write(&journal, vec![b'\n'; MAX_JOURNAL + 1]).unwrap();
    assert!(matches!(disk.reserve(None, 1, now), Err(VectorError::Deferred(u)) if u == now + HOUR_MS));
    assert!(fs::metadata(&journal).unwrap().len() < MAX_JOURNAL as u64, "written again");
}
/// The damaged-journal follow-up, check 1: a journal at its bound that is all newlines, 1,048,576
/// lines that don't read, counts as an hour's requests at the file's modification time (here,
/// `now`), read at once, and is written again whole.
#[test]
fn a_journal_of_newlines_costs_the_hour_at_once() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let journal = dir.0.join(JOURNAL);
    fs::write(&journal, vec![b'\n'; MAX_JOURNAL]).unwrap();
    let now = 10 * HOUR_MS;
    let hour = disk.hour(now).unwrap();
    assert_eq!(hour.reservations.len(), HOURLY_REQUESTS);
    assert!(
        hour.reservations.iter().all(|r| r.at == now && r.bytes == MAX_INPUT_BYTES && r.settled.is_none())
    );
    assert!(matches!(disk.reserve(None, 1, now), Err(VectorError::Deferred(u)) if u == now + HOUR_MS));
    let text = fs::read_to_string(&journal).unwrap();
    let records: Vec<Journal> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(records.len(), HOURLY_REQUESTS);
}
/// The damaged-journal follow-up, check 2: past an hour's requests, more lines that don't read
/// change nothing. Each one taken has its own id, after the answered requests'.
#[test]
fn unreadable_lines_past_an_hours_requests_change_nothing() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let t = 10 * HOUR_MS;
    answered(&disk, HOURLY_REQUESTS - 1, 10, t);
    let journal = dir.0.join(JOURNAL);
    let mut f = OpenOptions::new().append(true).open(&journal).unwrap();
    f.write_all(&b"not json\n".repeat(5_000)).unwrap();
    drop(f);
    let now = t + 10 * 60_000;
    let hour = disk.hour(now).unwrap();
    assert_eq!(hour.reservations.len(), 2 * HOURLY_REQUESTS - 1);
    let unreadable = &hour.reservations[HOURLY_REQUESTS - 1..];
    assert!(unreadable.iter().all(|r| r.at == now && r.bytes == MAX_INPUT_BYTES && r.key.is_none()));
    let ids: Vec<u64> = unreadable.iter().map(|r| r.id).collect();
    assert_eq!(ids, (999..1_999).collect::<Vec<u64>>());
    // What 5,000 uncapped reservations at `now` would give: an hour on from `now`.
    assert!(matches!(disk.reserve(None, 1, now), Err(VectorError::Deferred(u)) if u == now + HOUR_MS));
}
/// Gate 5: a record dated after now (the clock went back) counts as now, and is written again
/// dated now, so it leaves the hour an hour on.
#[test]
fn a_record_from_the_future_counts_as_now() {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let t = 10 * HOUR_MS;
    answered(&disk, HOURLY_REQUESTS, 10, t + 24 * HOUR_MS);
    assert!(matches!(disk.reserve(None, 1, t), Err(VectorError::Deferred(u)) if u == t + HOUR_MS));
    assert!(matches!(disk.reserve(None, 1, t + HOUR_MS - 1), Err(VectorError::Deferred(_))));
    disk.reserve(None, 1, t + HOUR_MS).unwrap();
}
/// Gate 6: a spent region ledger, as m8-region-budget.md's fourth launch left one, is not read.
#[test]
fn a_spent_region_ledger_no_longer_counts() {
    let dir = Scratch::new();
    let region = VectorRegion::around(key()).unwrap();
    let mut ledger = Vec::new();
    for id in 0..30_u64 {
        ledger.extend(format!("{{\"Reserve\":{{\"id\":{id},\"bytes\":2097152,\"key\":null}}}}\n").bytes());
    }
    fs::write(dir.0.join(format!("region-{}.ledger", region.id)), ledger).unwrap();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let t = 10 * HOUR_MS;
    let id = disk.reserve(Some(key()), MAX_INPUT_BYTES, t).unwrap();
    disk.settle(id, 41_611, t).unwrap();
    assert_eq!(disk.hour(t).unwrap().spent(t), (1, 41_611));
}
/// Gate 7, the quick part: two simulated hours of requests at the rate gate's pace, half with no
/// answer, keep the journal under 1 MiB. The day is `a_day_keeps_the_journal_small`.
#[test]
fn hours_keep_the_journal_small() {
    assert!(simulate(2) < MAX_JOURNAL as u64);
}
/// Gate 7 as frozen: a simulated day. Slow in a debug build; run with `--release --ignored`.
#[test]
#[ignore]
fn a_day_keeps_the_journal_small() {
    assert!(simulate(24) < MAX_JOURNAL as u64);
}
/// Requests every 500 ms for `hours`, alternately with no answer and answered, the answered ones
/// waiting when the hour defers them, as the worker does. The journal's largest size.
fn simulate(hours: u64) -> u64 {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let journal = dir.0.join(JOURNAL);
    let (start, mut now, mut largest, mut answer) = (10 * HOUR_MS, 10 * HOUR_MS, 0, false);
    while now < start + hours * HOUR_MS {
        match disk.reserve(Some(key()), MAX_INPUT_BYTES, now) {
            Ok(id) if answer => disk.settle(id, 41_611, now).unwrap(),
            Ok(id) => disk.unanswered(id, now).unwrap(),
            Err(VectorError::Deferred(until)) => {
                now = until;
                continue;
            }
            Err(e) => panic!("{e}"),
        }
        answer = !answer;
        largest = largest.max(fs::metadata(&journal).unwrap().len());
        now += 500;
    }
    println!("{hours} h: the journal's largest, {largest} bytes");
    largest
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
