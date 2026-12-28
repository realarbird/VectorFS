use super::*;
use crate::vector::testing::*;
fn stream(region: VectorRegion) -> (VectorStream, SyncSender<Completed>) {
    let shared = Arc::new(Shared {
        queue: Mutex::new(Queue {
            region,
            epoch: 0,
            wanted: Vec::new(),
            resident: HashSet::new(),
            inflight: None,
            delivered: HashSet::new(),
            shutdown: false,
            last_error: None,
            stopped: None,
            failed: HashMap::new(),
            refresh_source: false,
        }),
        ready: Condvar::new(),
    });
    let (send, results) = mpsc::sync_channel(RESULTS);
    let (tiles, ranks, sizes) = (HashMap::new(), HashMap::new(), HashMap::new());
    (VectorStream { shared, results, thread: None, tiles, ranks, sizes, failing: 0, no_room: 0 }, send)
}
fn complete(send: &SyncSender<Completed>, epoch: u64, k: TileKey, bytes: usize) {
    let mut t = decode_tile(k, "test", &[]).unwrap();
    t.decoded_bytes = bytes;
    send.send(Completed {
        epoch,
        arrival: VectorArrival { key: k, result: Ok(Arc::new(t)), origin: Some(TileOrigin::LocalPack) },
    })
    .unwrap();
}
#[test]
fn replacement_demand_coalesces_and_old_region_results_cannot_publish() {
    let (mut s, send) = stream(VectorRegion::around(key()).unwrap());
    let other = TileKey { x: 100, y: 100, ..key() };
    assert_eq!(s.want([(key(), 1.0), (key(), 3.0), (other, 10.0), (key(), f32::NAN)]), 1);
    assert_eq!(s.shared.queue.lock().unwrap().wanted, vec![(key(), 3.0)]);
    complete(&send, 0, key(), 100);
    s.set_region(VectorRegion::around(other).unwrap());
    assert!(s.poll().is_empty());
    assert_eq!(s.status().resident_tiles, 0);
    assert!(s.tile(key()).is_none());
    assert_eq!(s.want([(other, 2.0)]), 1);
    complete(&send, 1, other, 100);
    assert_eq!(s.poll().len(), 1);
    assert!(s.tile(other).is_some());
    assert_eq!(s.want([(other, 10.0)]), 0);
}
#[test]
fn resident_tile_and_byte_budgets_do_not_count_consumer_pins_as_freed() {
    let keys: Vec<_> = (0..130).map(|i| TileKey { x: 100 + i, y: 100, z: 14 }).collect();
    let (mut s, send) = stream(VectorRegion::new(keys.clone()).unwrap());
    // The later in the row the more wanted.
    s.want(keys.iter().zip(0_u8..).map(|(&k, i)| (k, f32::from(i))));
    complete(&send, 0, keys[0], 100);
    s.poll();
    let pinned = s.tile(keys[0]).unwrap();
    for &k in &keys[1..] {
        complete(&send, 0, k, 100);
        s.poll();
    }
    assert_eq!(s.status().resident_tiles, 128);
    assert!(s.tile(keys[0]).is_none());
    // The two left out, by number and not by size, aren't asked for again.
    assert_eq!(s.want(keys.iter().zip(0_u8..).map(|(&k, i)| (k, f32::from(i)))), 0);
    assert_eq!(s.status().no_room, 2);
    assert_eq!(pinned.key, keys[0]);
    let large = MAX_RESIDENT_BYTES / 2 + 1;
    s.want(keys.iter().zip(0_u8..).map(|(&k, i)| (k, if i < 2 { 1000.0 } else { 0.0 } + f32::from(i))));
    complete(&send, 0, keys[0], large);
    s.poll();
    complete(&send, 0, keys[1], large);
    s.poll();
    assert_eq!(s.status().resident_tiles, 1);
    assert_eq!(s.status().resident_bytes, large);
    assert!(s.tile(keys[1]).is_some());
}
#[test]
fn local_worker_decodes_without_network_and_shutdown_handles_unpolled_results() {
    let dir = Scratch::new();
    std::fs::create_dir_all(dir.0.join("14/4960")).unwrap();
    std::fs::write(dir.0.join("14/4960/6059.pbf"), FIXTURE).unwrap();
    std::fs::write(dir.0.join("manifest.json"),serde_json::to_vec(&serde_json::json!({"generation":"fixture","attribution":ATTRIBUTION,"tiles":[{"key":key(),"sha256":hash(FIXTURE)}]})).unwrap()).unwrap();
    let mut s = VectorStream::new(VectorConfig::Local {
        directory: dir.0.clone(),
        region: VectorRegion::around(key()).unwrap(),
    })
    .unwrap();
    assert_eq!(s.want([(key(), 1.0), (key(), 2.0)]), 1);
    let start = std::time::Instant::now();
    loop {
        let arrived = s.poll();
        if !arrived.is_empty() {
            assert_eq!(arrived[0].origin, Some(TileOrigin::LocalPack));
            assert_eq!(arrived[0].result.as_ref().unwrap().buildings.len(), 2);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::yield_now();
    }
    s.shutdown();
}
/// The worker loads the next tile as soon as it has handed one over, not once a poll takes it, so
/// a slow frame does not hold scenery to one tile a frame; nor does it load a waiting one again.
#[test]
fn the_worker_loads_on_while_results_wait_to_be_polled() {
    let dir = Scratch::new();
    let keys = [key(), TileKey { x: key().x + 1, ..key() }, TileKey { y: key().y + 1, ..key() }];
    let mut listed = Vec::new();
    for k in keys {
        std::fs::create_dir_all(dir.0.join(format!("14/{}", k.x))).unwrap();
        std::fs::write(dir.0.join(format!("14/{}/{}.pbf", k.x, k.y)), FIXTURE).unwrap();
        listed.push(serde_json::json!({"key": k, "sha256": hash(FIXTURE)}));
    }
    std::fs::write(
        dir.0.join("manifest.json"),
        serde_json::to_vec(
            &serde_json::json!({"generation":"fixture","attribution":ATTRIBUTION,"tiles":listed}),
        )
        .unwrap(),
    )
    .unwrap();
    let mut s = VectorStream::new(VectorConfig::Local {
        directory: dir.0.clone(),
        region: VectorRegion::around(key()).unwrap(),
    })
    .unwrap();
    assert_eq!(s.want(keys.map(|k| (k, 1.0))), 3);
    let start = std::time::Instant::now();
    while s.shared.queue.lock().unwrap().delivered.len() < 3 {
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", s.status());
        // Demand goes on each frame meanwhile, as the app's does.
        s.want(keys.map(|k| (k, 1.0)));
        thread::sleep(Duration::from_millis(1));
    }
    assert!(!s.status().in_flight);
    assert_eq!(s.status().queued, 3, "still wanted until polled");
    let arrived = s.poll();
    assert_eq!(arrived.len(), 3);
    assert!(arrived.iter().all(|a| a.result.is_ok()));
    assert!(s.shared.queue.lock().unwrap().delivered.is_empty());
    assert_eq!((s.status().resident_tiles, s.status().queued), (3, 0));
    assert_eq!(s.want(keys.map(|k| (k, 1.0))), 0);
    s.shutdown();
}
#[test]
fn region_fingerprint_wrap_poles_invalid_keys_and_zoom_ancestors() {
    let r = VectorRegion::around(TileKey { x: 0, y: 0, z: 14 }).unwrap();
    assert_eq!(r.keys.len(), 45);
    assert!(r.keys.contains(&TileKey { x: 16383, y: 0, z: 14 }));
    assert_eq!(VectorRegion::new(r.keys.iter().copied().rev()).unwrap().id, r.id);
    assert!(VectorRegion::new([TileKey { x: 16384, y: 0, z: 14 }]).is_err());
    assert!(VectorRegion::new([TileKey { x: 0, y: 0, z: 13 }]).is_err());
    assert_eq!(key14(TileKey { x: key().x * 2, y: key().y * 2, z: 15 }).unwrap(), key());
    assert!(VectorRegion::new((0..3001).map(|x| TileKey { x, y: 0, z: 14 })).is_err());
}
#[test]
fn the_far_sea_rings_the_region_in_one_download() {
    let r = VectorRegion::around_with_far_sea(key()).unwrap();
    let near = VectorRegion::around(key()).unwrap();
    let far: Vec<_> = r.keys.iter().filter(|k| k.z == FAR_SEA_ZOOM).copied().collect();
    assert_eq!((r.keys.len(), far.len()), (90, 9));
    assert!(near.keys.is_subset(&r.keys));
    assert_ne!(r.id, near.id, "its own ledger");
    // The ring holds every near tile: the 9 by 9 reaches 4.5 z14 tiles from its middle, under a
    // third of a far tile.
    assert!(near.keys.iter().all(|k| far.contains(&crate::stream::ancestor(*k, FAR_SEA_ZOOM))));
    // Across the dateline and at the pole the ring wraps and stops as the near tiles do.
    let pole = VectorRegion::around_with_far_sea(TileKey { x: 0, y: 0, z: 14 }).unwrap();
    assert_eq!(pole.keys.iter().filter(|k| k.z == FAR_SEA_ZOOM).count(), 6);
    assert!(pole.keys.contains(&TileKey { x: 1023, y: 0, z: FAR_SEA_ZOOM }));
    // The far sea's zoom is the one other zoom a region holds; the zooms between are refused.
    for z in [9, 11, 12, 13] {
        assert!(VectorRegion::new([TileKey { x: 0, y: 0, z }]).is_err(), "z{z}");
    }
    assert!(VectorRegion::around(TileKey { x: 0, y: 0, z: FAR_SEA_ZOOM }).is_err());
    // A far tile is wanted as itself, not as a z14 ancestor.
    let (mut s, _send) = stream(r);
    assert_eq!(s.want(far.iter().map(|&k| (k, 1.0))), 9);
    s.shutdown();
}

#[test]
fn terminal_errors_are_not_requeued_by_per_frame_demand() {
    let (mut s, send) = stream(VectorRegion::around(key()).unwrap());
    s.want([(key(), 1.0)]);
    send.send(Completed {
        epoch: 0,
        arrival: VectorArrival { key: key(), result: Err(VectorError::RegionBudgetExceeded), origin: None },
    })
    .unwrap();
    assert_eq!(s.poll().len(), 1);
    assert_eq!(s.want([(key(), 1.0)]), 0);
    s.refresh_source();
    assert_eq!(s.want([(key(), 1.0)]), 1);
    assert!(s.shared.queue.lock().unwrap().refresh_source);
}

/// docs/design/m8-data-status-2.md, gate 1: the wanted tiles that failed, each counted once.
#[test]
fn the_stream_counts_wanted_tiles_that_failed() {
    let (mut s, send) = stream(VectorRegion::around(key()).unwrap());
    let (a, b, c) = (key(), TileKey { x: key().x + 1, ..key() }, TileKey { x: key().x + 2, ..key() });
    let all = [(a, 1.0), (b, 1.0), (c, 1.0)];
    assert_eq!(s.want(all), 3);
    assert_eq!(s.status().failing, 0);
    let fail = |key, error| {
        send.send(Completed { epoch: 0, arrival: VectorArrival { key, result: Err(error), origin: None } })
            .unwrap()
    };
    fail(a, VectorError::Http("offline".into()));
    fail(b, VectorError::RegionBudgetExceeded);
    complete(&send, 0, c, 100);
    assert_eq!(s.poll().len(), 3);
    assert_eq!(s.want(all), 0);
    let status = s.status();
    assert_eq!(status.failing, 2);
    assert_eq!(status.last_error, Some(VectorError::RegionBudgetExceeded.to_string()));
    assert_eq!(s.want([(a, 1.0), (a, 2.0), (c, 1.0)]), 0);
    assert_eq!(s.status().failing, 1, "a counted once, and b is no longer wanted");
    let outside = TileKey { x: key().x + 100, ..key() };
    s.shared.queue.lock().unwrap().failed.insert(outside, Again::Never);
    assert_eq!(s.want([(a, 1.0), (outside, 1.0)]), 0);
    assert_eq!(s.status().failing, 1, "a failed key outside the region isn't counted");
    s.refresh_source();
    assert_eq!(s.want(all), 3);
    assert_eq!(s.status().failing, 0);
}

#[test]
fn expired_memory_tiles_reenter_worker_validation_instead_of_bypassing_http_policy() {
    let (mut s, send) = stream(VectorRegion::around(key()).unwrap());
    let mut tile = decode_tile(key(), "test", &[]).unwrap();
    tile.reusable_until = Some(0);
    send.send(Completed {
        epoch: 0,
        arrival: VectorArrival { key: key(), result: Ok(Arc::new(tile)), origin: Some(TileOrigin::Network) },
    })
    .unwrap();
    s.poll();
    assert!(s.tile(key()).is_none());
    assert_eq!(s.want([(key(), 1.0)]), 1);
    assert!(!s.shared.queue.lock().unwrap().resident.contains(&key()));
}

/// docs/design/m8-vector-retry.md, gate 1: a tile whose failure got no answer is asked for again
/// on the terrain streams' schedule, and counted failing until it arrives. Any other failure is
/// final until the region or the source changes.
#[test]
fn a_tile_that_got_no_answer_is_asked_for_again_later() {
    let a = key();
    let region = || VectorRegion::around(a).unwrap();
    let fail = |send: &SyncSender<Completed>, error: VectorError| {
        send.send(Completed { epoch: 0, arrival: VectorArrival { key: a, result: Err(error), origin: None } })
            .unwrap()
    };
    let unreached = || VectorError::Unreached("offline".into());
    let t = 1_000_000;

    // (a) Asked for again once due, counted failing throughout, and done when it arrives.
    let (mut s, send) = stream(region());
    assert_eq!(s.want_at([(a, 1.0)], t), 1);
    fail(&send, unreached());
    assert_eq!(s.poll_at(t).len(), 1);
    assert_eq!(s.want_at([(a, 1.0)], t), 0);
    assert_eq!(s.status().failing, 1);
    assert_eq!(s.want_at([(a, 1.0)], t + 3_999), 0);
    assert_eq!(s.want_at([(a, 1.0)], t + 4_000), 1);
    assert_eq!(s.status().failing, 1, "still failing while it's asked for again");
    let t2 = t + 5_000;
    fail(&send, unreached());
    s.poll_at(t2);
    assert_eq!(s.want_at([(a, 1.0)], t2 + 7_999), 0);
    assert_eq!(s.want_at([(a, 1.0)], t2 + 8_000), 1);
    complete(&send, 0, a, 100);
    s.poll_at(t2 + 9_000);
    assert!(s.tile(a).is_some());
    assert_eq!(s.want_at([(a, 1.0)], t2 + 9_000), 0);
    assert_eq!(s.status().failing, 0);
    assert!(s.shared.queue.lock().unwrap().failed.is_empty());

    // (b) The schedule: stream::Backoff's.
    let (mut s, send) = stream(region());
    let mut now = t;
    for wait in [4_000, 8_000, 16_000, 32_000, 64_000, 120_000, 120_000] {
        assert_eq!(s.want_at([(a, 1.0)], now), 1);
        fail(&send, unreached());
        s.poll_at(now);
        assert_eq!(s.want_at([(a, 1.0)], now + wait - 1), 0, "waits {wait} ms");
        now += wait;
    }
    assert_eq!(s.want_at([(a, 1.0)], now), 1);

    // (c) Every other failure is final.
    for error in [
        VectorError::Http("connection reset".into()),
        VectorError::Io(std::io::Error::other("reset")),
        VectorError::RetryAfter(t + 1_000),
        VectorError::RegionBudgetExceeded,
        VectorError::Invalid("offline cache miss"),
    ] {
        let (mut s, send) = stream(region());
        let text = error.to_string();
        assert_eq!(s.want_at([(a, 1.0)], t), 1);
        fail(&send, error);
        s.poll_at(t);
        assert_eq!(s.want_at([(a, 1.0)], t + 3_600_000), 0, "{text}: not asked for again");
        assert_eq!(s.status().failing, 1, "{text}: counted failing");
    }

    // (d) A new region or source clears every failure, due or not.
    for change in 0..2 {
        let (mut s, send) = stream(region());
        let b = TileKey { x: a.x + 1, ..a };
        assert_eq!(s.want_at([(a, 1.0), (b, 1.0)], t), 2);
        fail(&send, unreached());
        send.send(Completed {
            epoch: 0,
            arrival: VectorArrival { key: b, result: Err(VectorError::RegionBudgetExceeded), origin: None },
        })
        .unwrap();
        s.poll_at(t);
        assert_eq!(s.want_at([(a, 1.0), (b, 1.0)], t), 0);
        assert_eq!(s.status().failing, 2);
        if change == 0 {
            s.set_region(region());
        } else {
            s.refresh_source();
        }
        assert_eq!(s.want_at([(a, 1.0), (b, 1.0)], t), 2);
        assert_eq!(s.status().failing, 0);
    }
}

// m8-vector-retry.md, "Follow-up: the stale last error", gate 1.
#[test]
fn the_last_error_clears_when_no_tile_is_left_failed() {
    let a = key();
    let b = TileKey { x: a.x + 1, ..a };
    let region = || VectorRegion::around(a).unwrap();
    let fail = |send: &SyncSender<Completed>, k: TileKey, error: VectorError| {
        send.send(Completed { epoch: 0, arrival: VectorArrival { key: k, result: Err(error), origin: None } })
            .unwrap()
    };
    let t = 1_000_000;

    // (a) Set by an Unreached failure, cleared when that tile arrives and nothing else is failed.
    let (mut s, send) = stream(region());
    assert_eq!(s.want_at([(a, 1.0)], t), 1);
    fail(&send, a, VectorError::Unreached("offline".into()));
    s.poll_at(t);
    assert_eq!(s.status().last_error.as_deref(), Some("vector HTTP: offline"));
    assert_eq!(s.want_at([(a, 1.0)], t + 4_000), 1);
    complete(&send, 0, a, 100);
    s.poll_at(t + 5_000);
    assert!(s.tile(a).is_some());
    assert_eq!(s.status().last_error, None, "cleared once no tile is failed");

    // (b) Kept while another tile is failed for good.
    let (mut s, send) = stream(region());
    assert_eq!(s.want_at([(a, 1.0), (b, 1.0)], t), 2);
    fail(&send, a, VectorError::Unreached("offline".into()));
    fail(&send, b, VectorError::Http("connection reset".into()));
    s.poll_at(t);
    let kept = s.status().last_error;
    assert!(kept.is_some());
    assert_eq!(s.want_at([(a, 1.0), (b, 1.0)], t + 4_000), 1);
    complete(&send, 0, a, 100);
    s.poll_at(t + 5_000);
    assert!(s.tile(a).is_some());
    assert_eq!(s.status().last_error, kept, "kept while b is failed");
    // `failing` is counted by `want`: a is resident, b still failed.
    assert_eq!(s.want_at([(a, 1.0), (b, 1.0)], t + 5_000), 0);
    assert_eq!(s.status().failing, 1);
}
/// m8-vector-retry.md, "Review polish", gate 1: the worker's decision after a load.
#[test]
fn the_inner_tries_end_when_the_result_goes_out() {
    let unreached = VectorError::Unreached("offline".into());
    let t = 1_000_000;
    let mut retries = Retries::new();
    let after = |retries: &mut Retries, error: Option<&VectorError>, now: u64| {
        after_load(retries, 0, key(), error, now)
    };
    // (a) Held 2, 4 and 8 s from each failure, then it goes out.
    assert_eq!(after(&mut retries, Some(&unreached), t), Some(t + 2_000));
    assert_eq!(after(&mut retries, Some(&unreached), t + 2_000), Some(t + 6_000));
    assert_eq!(after(&mut retries, Some(&unreached), t + 6_000), Some(t + 14_000));
    assert_eq!(after(&mut retries, Some(&unreached), t + 14_000), None, "the fourth goes out");
    // (b) Its next failure starts from the first, with no `retain` between.
    assert_eq!(after(&mut retries, Some(&unreached), t + 20_000), Some(t + 22_000), "held 2 s again");
    // (c) `Deferred` holds until its time and keeps the count; `RetryAfter` holds until the later
    // of the backoff and its time.
    assert_eq!(after(&mut retries, Some(&VectorError::Deferred(t + 21_000)), t + 20_500), Some(t + 21_000));
    assert_eq!(retries.get(&(0, key())).map(|r| r.0), Some(1), "the count is kept");
    assert_eq!(after(&mut retries, Some(&VectorError::RetryAfter(t + 90_000)), t + 22_000), Some(t + 90_000));
    assert_eq!(after(&mut retries, Some(&VectorError::RetryAfter(t + 90_001)), t + 90_000), Some(t + 98_000));
    // (d) 300 failures in a row don't panic, and every fourth goes out.
    let mut retries = Retries::new();
    let out: Vec<usize> =
        (0..300).filter(|i| after(&mut retries, Some(&unreached), t + *i as u64).is_none()).collect();
    assert_eq!(out, (0..300).filter(|i| i % 4 == 3).collect::<Vec<_>>());
    // (e) A success after two failures goes out and removes the entry.
    let mut retries = Retries::new();
    after(&mut retries, Some(&unreached), t);
    after(&mut retries, Some(&unreached), t + 2_000);
    assert_eq!(after(&mut retries, None, t + 6_000), None);
    assert!(retries.is_empty());
}
/// A transport that answers with `replies` in turn.
struct Replies(std::collections::VecDeque<super::client::Response>);
impl super::client::Transport for Replies {
    fn get(&mut self, _: &super::client::Request) -> Result<super::client::Response> {
        self.0.pop_front().ok_or_else(|| VectorError::Http("unexpected request".into()))
    }
}
fn reply(body: Vec<u8>) -> super::client::Response {
    super::client::Response {
        status: 200,
        wire_bytes: Some(body.len() as u64),
        body,
        etag: None,
        modified: None,
        control: Some("public, max-age=3600".into()),
        retry_after: None,
        age: 0,
    }
}
/// buildings-along-the-route.md, gate 8: past the hour's budget a tile is held, not failed, and
/// arrives once the hour has room. Real time: the hour's 1,000 requests are dated so that the
/// oldest leave it 1.5 s from now, one a millisecond.
#[test]
fn past_the_hours_budget_a_tile_waits_without_failing() {
    use super::cache::{HOUR_MS, HOURLY_REQUESTS, JOURNAL, Journal};
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let now = WallClock.now();
    let mut journal = Vec::new();
    for id in 0..HOURLY_REQUESTS as u64 {
        let at = now - HOUR_MS + 1_500 + id;
        for record in
            [Journal::Reserve { id, at, bytes: 1_000, key: None }, Journal::Settle { id, bytes: 10 }]
        {
            journal.extend(serde_json::to_vec(&record).unwrap());
            journal.push(b'\n');
        }
    }
    std::fs::write(dir.0.join(JOURNAL), journal).unwrap();
    let metadata =
        serde_json::to_vec(&serde_json::json!({"tiles":[generation().template],"maxzoom":14})).unwrap();
    let replies = [reply(metadata.clone()), reply(metadata), reply(FIXTURE.to_vec())];
    let client =
        super::client::Client::with_transport(disk, Box::new(Replies(replies.into())), Box::new(WallClock));
    let mut s = VectorStream::with_client(VectorRegion::around(key()).unwrap(), client).unwrap();
    s.want([(key(), 1.0)]);
    std::thread::sleep(Duration::from_millis(500));
    assert!(s.poll().is_empty(), "held");
    let status = s.status();
    assert_eq!((status.failing, status.queued, status.last_error), (0, 1, None), "held, not failed");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let arrival = loop {
        assert!(std::time::Instant::now() < deadline, "never arrived");
        s.want([(key(), 1.0)]);
        if let Some(a) = s.poll().pop() {
            break a;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(WallClock.now() >= now + 1_500, "not before the hour had room");
    assert_eq!(arrival.origin, Some(TileOrigin::Network));
    assert_eq!(arrival.result.unwrap().aeroways.len(), 117);
    assert_eq!(s.status().failing, 0);
}

/// buildings-along-the-route.md, gate 14: `move_region` keeps the tiles resident in both regions
/// without a new load, and a failed tile still in the region isn't asked for again; one that left
/// and came back is. A result waiting for `poll` is delivered for a tile still in the region and
/// not for one that left. `set_region`, by contrast, starts again.
#[test]
fn moving_the_region_keeps_what_both_regions_share() {
    let at = |dx: u32, dy: u32| TileKey { x: key().x + dx, y: key().y + dy, ..key() };
    // Each region en route is 7 by 7: `route(at(3, 0))` spans x + 0 to x + 6.
    let region = |dx: u32| VectorRegion::route(at(dx, 0)).unwrap();
    let (a, b, c, e, h) = (at(0, 0), at(1, 0), at(2, 0), at(7, 0), at(1, 1));
    let fail = |send: &SyncSender<Completed>, key| {
        send.send(Completed {
            epoch: 0,
            arrival: VectorArrival { key, result: Err(VectorError::Http("refused".into())), origin: None },
        })
        .unwrap()
    };
    let (mut s, send) = stream(region(3));
    assert_eq!(s.want([(a, 1.0), (b, 1.0), (c, 1.0)]), 3);
    complete(&send, 0, a, 100);
    complete(&send, 0, b, 100);
    fail(&send, c);
    assert_eq!(s.poll().len(), 3);

    // To x + 1 to x + 7: a leaves, b stays resident, c's failure stays.
    s.move_region(region(4));
    assert!(s.tile(a).is_none());
    assert!(s.tile(b).is_some());
    assert_eq!(s.want([(a, 1.0), (b, 1.0), (c, 1.0)]), 0, "nothing to load");
    let status = s.status();
    assert_eq!((status.resident_tiles, status.failing), (1, 1));
    assert_eq!(status.last_error, Some(VectorError::Http("refused".into()).to_string()));

    // Results waiting for `poll`: e's region keeps it, h's (x + 1) leaves it.
    assert_eq!(s.want([(e, 1.0), (h, 1.0)]), 2);
    complete(&send, 0, e, 100);
    complete(&send, 0, h, 100);
    s.move_region(region(5));
    let arrived: Vec<_> = s.poll().into_iter().map(|r| r.key).collect();
    assert_eq!(arrived, vec![e]);
    assert!(s.tile(e).is_some() && s.tile(h).is_none() && s.tile(b).is_none());

    // c leaves, taking its failure with it, and comes back: it's asked for again.
    s.move_region(region(9));
    assert_eq!(s.status().last_error, None, "no failed tile left in the region");
    s.move_region(region(3));
    assert_eq!(s.want([(c, 1.0)]), 1);
    assert_eq!(s.status().failing, 0);

    // set_region drops what's resident and every failure record.
    complete(&send, 0, a, 100);
    fail(&send, c);
    assert_eq!(s.poll().len(), 2);
    s.set_region(region(3));
    assert!(s.tile(a).is_none());
    assert_eq!(s.want([(a, 1.0), (c, 1.0)]), 2);
}

/// A transport whose tile requests wait to be let go, saying when each begins.
struct Held {
    metadata: Vec<u8>,
    started: SyncSender<()>,
    go: Receiver<()>,
}
impl super::client::Transport for Held {
    fn get(&mut self, request: &super::client::Request) -> Result<super::client::Response> {
        if request.metadata {
            return Ok(reply(self.metadata.clone()));
        }
        self.started.send(()).unwrap();
        self.go.recv().map_err(|_| VectorError::Http("stopped".into()))?;
        Ok(reply(FIXTURE.to_vec()))
    }
}

/// Gate 14 through the worker: a tile on its way when the region moves is delivered if the new
/// region holds it and wanted, and dropped if not.
#[test]
fn a_tile_on_its_way_when_the_region_moves_arrives_only_if_still_wanted() {
    let east = |dx: u32| TileKey { x: key().x + dx, ..key() };
    // In both regions en route below, and in the first two only.
    let (kept, left) = (east(2), east(1));
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let metadata =
        serde_json::to_vec(&serde_json::json!({"tiles":[generation().template],"maxzoom":14})).unwrap();
    let (started, began) = mpsc::sync_channel(4);
    let (release, go) = mpsc::sync_channel(4);
    let client = super::client::Client::with_transport(
        disk,
        Box::new(Held { metadata, started, go }),
        Box::new(WallClock),
    );
    let mut s = VectorStream::with_client(VectorRegion::route(east(3)).unwrap(), client).unwrap();
    let wait = |s: &mut VectorStream, done: &dyn Fn(&mut VectorStream) -> bool| {
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        while !done(s) {
            assert!(std::time::Instant::now() < deadline, "{:?}", s.status());
            thread::sleep(Duration::from_millis(10));
        }
    };

    s.want([(kept, 1.0)]);
    began.recv_timeout(Duration::from_secs(15)).unwrap();
    s.move_region(VectorRegion::route(east(4)).unwrap());
    s.want([(kept, 1.0)]);
    release.send(()).unwrap();
    wait(&mut s, &|s| {
        s.want([(kept, 1.0)]);
        s.poll();
        s.tile(kept).is_some()
    });

    s.want([(left, 1.0)]);
    began.recv_timeout(Duration::from_secs(15)).unwrap();
    assert!(s.status().in_flight);
    s.move_region(VectorRegion::route(east(5)).unwrap());
    s.want([(kept, 1.0), (left, 1.0)]);
    release.send(()).unwrap();
    wait(&mut s, &|s| !s.status().in_flight);
    assert!(s.poll().is_empty(), "left isn't delivered");
    assert!(s.tile(left).is_none());
    assert_eq!(s.status().queued, 0);
    s.shutdown();
}

/// Gate 16: an offline stream that moves makes no request and writes no journal record. The tile
/// it has comes from the cache; those it lacks count as failing.
#[test]
fn an_offline_stream_that_moves_asks_nothing_of_the_network() {
    let east = |dx: u32| TileKey { x: key().x + dx, ..key() };
    let (a, b, d) = (east(0), east(1), east(6));
    let dir = Scratch::new();
    let root = dir.0.join(super::cache::CACHE_DIR);
    // A cache holding tile a, as an earlier flight online left it.
    let metadata =
        serde_json::to_vec(&serde_json::json!({"tiles":[generation().template],"maxzoom":14})).unwrap();
    let replies = [reply(metadata.clone()), reply(metadata), reply(FIXTURE.to_vec())];
    let mut online = super::client::Client::with_transport(
        Disk::new(root.clone(), CacheLimits::default()).unwrap(),
        Box::new(Replies(replies.into())),
        Box::new(WallClock),
    );
    let first = VectorRegion::route(east(2)).unwrap();
    // The rate gate defers a request that comes too soon after the last; the worker would wait.
    loop {
        match online.load(&first, a) {
            Err(VectorError::Deferred(until)) => {
                thread::sleep(Duration::from_millis(until.saturating_sub(WallClock.now()).max(1)))
            }
            loaded => {
                loaded.unwrap();
                break;
            }
        }
    }
    drop(online);
    let journal = root.join(super::cache::JOURNAL);
    let before = std::fs::read(&journal).unwrap();

    let config = VectorConfig::Public {
        cache_directory: dir.0.clone(),
        region: first,
        offline: true,
        limits: CacheLimits::default(),
    };
    let mut s = VectorStream::new(config).unwrap();
    let settle = |s: &mut VectorStream, keys: &[TileKey]| {
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        loop {
            // `failing` is counted by `want`, so after `poll`.
            s.poll();
            s.want(keys.iter().map(|&k| (k, 1.0)));
            let status = s.status();
            if status.queued == 0 && !status.in_flight {
                return status;
            }
            assert!(std::time::Instant::now() < deadline, "{status:?}");
            thread::sleep(Duration::from_millis(10));
        }
    };
    let status = settle(&mut s, &[a, b]);
    assert_eq!((status.resident_tiles, status.failing), (1, 1));
    // From x - 1 to x + 5 to x + 0 to x + 6: a and b stay, d comes in.
    s.move_region(VectorRegion::route(east(3)).unwrap());
    let status = settle(&mut s, &[a, b, d]);
    assert_eq!((status.resident_tiles, status.failing), (1, 2), "a from the cache, b and d missing");
    assert!(s.tile(a).is_some());
    s.shutdown();
    assert_eq!(std::fs::read(&journal).unwrap(), before, "no request, no record");
}

/// How many tile widths `k` lies from `from`, both z14.
fn apart(k: TileKey, from: (f32, f32)) -> f32 {
    (k.x as f32 - from.0).hypot(k.y as f32 - from.1)
}
/// The demand of an airplane over the tile at `from`: nearest first, the far sea by its own far middle.
fn demand(region: &VectorRegion, from: (f32, f32)) -> Vec<(TileKey, f32)> {
    let far = |k: TileKey| if k.z == FAR_SEA_ZOOM { 16.0 } else { apart(k, from) };
    region.keys.iter().map(|&k| (k, -far(k))).collect()
}
/// Drives `s` as the app and its worker do, until nothing is left to load: `pick` says which of the
/// tiles queued the worker brings next, and `size` how big each is. The tiles loaded, in turn.
fn load(
    s: &mut VectorStream,
    send: &SyncSender<Completed>,
    demand: &[(TileKey, f32)],
    size: impl Fn(TileKey) -> usize,
    pick: impl Fn(usize) -> usize,
    mut each: impl FnMut(&VectorStream),
) -> Vec<TileKey> {
    let mut loaded = Vec::new();
    loop {
        let queued = s.want(demand.iter().copied());
        if queued == 0 {
            return loaded;
        }
        let key = s.shared.queue.lock().unwrap().wanted[pick(queued)].0;
        complete(send, 0, key, size(key));
        assert_eq!(s.poll().len(), 1);
        assert!(s.status().resident_bytes <= MAX_RESIDENT_BYTES);
        each(s);
        loaded.push(key);
        assert!(loaded.len() < 2000, "still loading: {:?}", s.status());
    }
}
/// Sizes unlike one another whose z14 tiles come to twice the room; the far sea's are small.
fn crowded(k: TileKey) -> usize {
    if k.z == FAR_SEA_ZOOM {
        return 50_000;
    }
    let share = [3, 9, 1, 6, 4, 8, 2, 7, 5][(k.x * 5 + k.y * 7) as usize % 9];
    2 * MAX_RESIDENT_BYTES / 81 * share / 5
}
/// Where a region's tiles don't all fit, the nearest stay and the rest aren't asked for again
/// (docs/design/m8-map-tiles-memory.md): the store used to drop whichever came first in the region's
/// list, ask for it at once, and so go round for good, in Sao Paulo and Osaka.
#[test]
fn a_region_too_big_for_the_store_keeps_its_nearest_tiles_and_settles() {
    let region = VectorRegion::around_with_far_sea(key()).unwrap();
    let here = (key().x as f32, key().y as f32);
    let demand = demand(&region, here);
    let all: usize = region.keys.iter().map(|&k| crowded(k)).sum();
    assert!(all > 19 * MAX_RESIDENT_BYTES / 10, "{all}");
    // What should stay, worked out by itself: the far sea, then nearest first whatever still fits.
    let mut by_distance: Vec<_> = region.keys.iter().copied().collect();
    by_distance.sort_by(|a, b| {
        let d = |k: TileKey| if k.z == FAR_SEA_ZOOM { -1.0 } else { apart(k, here) };
        d(*a).total_cmp(&d(*b)).then(a.cmp(b))
    });
    let mut used = 0;
    by_distance.retain(|&k| {
        let fits = used + crowded(k) <= MAX_RESIDENT_BYTES;
        used += if fits { crowded(k) } else { 0 };
        fits
    });
    let nearest: std::collections::BTreeSet<_> = by_distance.into_iter().collect();
    // Whichever tile comes next: the most wanted, as the worker has it, the least, and one from the
    // middle.
    let picks: [fn(usize) -> usize; 3] = [|_| 0, |n| n - 1, |n| n / 2];
    for (i, pick) in picks.into_iter().enumerate() {
        let (mut s, send) = stream(region.clone());
        let loaded = load(&mut s, &send, &demand, crowded, pick, |_| ());
        assert_eq!(s.tiles.keys().copied().collect::<std::collections::BTreeSet<_>>(), nearest);
        assert_eq!(nearest.iter().filter(|k| k.z == FAR_SEA_ZOOM).count(), 9);
        // In the worker's order each tile is loaded once, to learn its size, and a few again.
        assert!(i > 0 || loaded.len() <= region.keys.len() + 10, "{} loads", loaded.len());
        for _ in 0..1000 {
            assert_eq!(s.want(demand.iter().copied()), 0);
            assert!(s.poll().is_empty());
        }
        let status = s.status();
        assert_eq!((status.queued, status.no_room), (0, region.keys.len() - nearest.len()));
    }
}
/// Flying over such a region and back, the tiles about the airplane never go once they are in.
#[test]
fn flying_over_a_region_too_big_for_the_store_keeps_the_tiles_about_the_airplane() {
    let region = VectorRegion::around_with_far_sea(key()).unwrap();
    let (mut s, send) = stream(region.clone());
    let across = (0..=32).chain((0..32).rev()).map(|i| key().x as f32 - 4.0 + i as f32 / 4.0);
    let mut loads = Vec::new();
    for x in across {
        let here = (x.round(), key().y as f32);
        let near: Vec<_> =
            region.keys.iter().copied().filter(|k| k.z == 14 && apart(*k, here) <= 2.0).collect();
        let mut kept: HashSet<_> = near.iter().copied().filter(|k| s.tiles.contains_key(k)).collect();
        let loaded = load(
            &mut s,
            &send,
            &demand(&region, here),
            crowded,
            |_| 0,
            |s| {
                assert!(kept.iter().all(|k| s.tiles.contains_key(k)), "one near {here:?} went");
                kept.extend(near.iter().filter(|k| s.tiles.contains_key(k)));
            },
        );
        assert_eq!(kept.len(), near.len(), "at {here:?}");
        loads.push(loaded.len());
    }
    // The first look loads the region; each new tile flown over, a part of it.
    assert!(loads[0] >= 45 && loads[1..].iter().all(|&n| n < 40), "{loads:?}");
}
/// A region that fits is asked for as ever: every tile once, the most wanted first.
#[test]
fn a_region_that_fits_is_loaded_once_the_most_wanted_first() {
    let region = VectorRegion::around_with_far_sea(key()).unwrap();
    let demand = demand(&region, (key().x as f32, key().y as f32));
    let (mut s, send) = stream(region.clone());
    let loaded = load(&mut s, &send, &demand, |_| MAX_RESIDENT_BYTES / 90, |_| 0, |_| ());
    let mut want = demand.clone();
    want.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    assert_eq!(loaded, want.iter().map(|w| w.0).collect::<Vec<_>>());
    assert_eq!((s.status().resident_tiles, s.status().no_room), (90, 0));
}
/// A tile too big for the store is loaded once, and again only from a new source or region.
#[test]
fn a_tile_there_is_no_room_for_is_not_asked_for_again() {
    let region = VectorRegion::around(key()).unwrap();
    let (mut s, send) = stream(region.clone());
    let queued = |s: &mut VectorStream| (s.want([(key(), 1.0)]), s.status().no_room);
    let mut epoch = 0;
    let mut refuse = |s: &mut VectorStream| {
        assert_eq!(queued(s), (1, 0));
        complete(&send, epoch, key(), MAX_RESIDENT_BYTES + 1);
        assert_eq!(s.poll().len(), 1, "whoever waits for it still gets it");
        assert!(s.tile(key()).is_none());
        assert_eq!(queued(s), (0, 1));
        epoch += 1;
    };
    refuse(&mut s);
    s.move_region(region.clone());
    assert_eq!(queued(&mut s), (0, 1));
    s.refresh_source();
    refuse(&mut s);
    s.set_region(region);
    refuse(&mut s);
}
/// Of two tiles as far as one another that don't both fit, the first by key stays, whichever came
/// first, so a place always ends with the same tiles.
#[test]
fn of_two_tiles_equally_far_the_first_by_key_stays() {
    let (a, b) = (key(), TileKey { x: key().x + 1, ..key() });
    for (first, asks) in [(b, 1), (a, 0)] {
        let other = if first == a { b } else { a };
        let (mut s, send) = stream(VectorRegion::around(key()).unwrap());
        s.want([(first, 2.0), (other, 1.0)]);
        for k in [first, other] {
            complete(&send, 0, k, MAX_RESIDENT_BYTES * 3 / 5);
            s.poll();
        }
        assert!(s.tile(first).is_some() && s.tile(other).is_none());
        assert_eq!(s.want([(a, 1.0), (b, 1.0)]), asks, "with {first:?} in");
        if asks > 0 {
            complete(&send, 0, a, MAX_RESIDENT_BYTES * 3 / 5);
            s.poll();
        }
        assert!(s.tile(a).is_some() && s.tile(b).is_none());
        assert_eq!(s.want([(a, 1.0), (b, 1.0)]), 0);
    }
}
/// A tile that failed when the airplane was near, and that there's no room for since it turned back,
/// isn't failing: it isn't asked for, so it would count for as long as it stayed in the region
/// (docs/design/m8-map-tiles-memory.md, "The review"). Its turn comes again with its room.
#[test]
fn a_failed_tile_there_is_no_room_for_is_not_failing() {
    let (a, b) = (key(), TileKey { x: key().x + 1, ..key() });
    let (at_a, at_b) = ([(a, 2.0), (b, 1.0)], [(a, 1.0), (b, 2.0)]);
    let (mut s, send) = stream(VectorRegion::around(key()).unwrap());
    let seen = |s: &VectorStream| {
        let status = s.status();
        (status.failing, status.no_room, status.last_error.is_some())
    };
    let t = 1_000_000;
    s.want_at(at_a, t);
    for k in [a, b] {
        complete(&send, 0, k, MAX_RESIDENT_BYTES * 3 / 5);
        s.poll_at(t);
    }
    assert!(s.tile(a).is_some() && s.tile(b).is_none());
    assert_eq!((s.want_at(at_a, t), seen(&s)), (0, (0, 1, false)));

    // Over b it has room, and fails.
    assert_eq!(s.want_at(at_b, t), 1);
    let error = Err(VectorError::Unreached("offline".into()));
    send.send(Completed { epoch: 0, arrival: VectorArrival { key: b, result: error, origin: None } })
        .unwrap();
    s.poll_at(t);
    assert!(s.status().last_error.is_some());
    assert_eq!((s.want_at(at_b, t), seen(&s)), (0, (1, 0, true)));

    // Back over a, at once and five days on.
    for later in [0, 5 * 86_400_000] {
        assert_eq!((s.want_at(at_a, t + later), seen(&s)), (0, (0, 1, false)));
    }
    // Over b again it's failing until it's due, and then asked for.
    assert_eq!((s.want_at(at_b, t), seen(&s)), (0, (1, 0, true)));
    assert_eq!((s.want_at(at_b, t + 4_000), seen(&s)), (1, (1, 0, true)));
    complete(&send, 0, b, MAX_RESIDENT_BYTES * 3 / 5);
    s.poll_at(t + 5_000);
    assert!(s.tile(b).is_some() && s.tile(a).is_none());
    assert_eq!((s.want_at(at_b, t + 5_000), seen(&s)), (0, (0, 1, false)));
}

/// m8-linked-cache.md, LC4: with a file where the cache's folder should be, no tile will come.
#[test]
fn a_worker_that_can_t_start_says_so_for_good() {
    let dir = Scratch::new();
    std::fs::write(dir.0.join(super::super::cache::CACHE_DIR.split('/').next().unwrap()), b"a file").unwrap();
    let region = VectorRegion::around(key()).unwrap();
    let mut s = VectorStream::new(VectorConfig::public(dir.0.clone(), region.clone()).unwrap()).unwrap();
    let wanted = || region.keys().iter().map(|&k| (k, 1.0));
    let all = s.want(wanted());
    assert!(all > 1);
    s.thread.take().unwrap().join().unwrap();
    let said = |s: &VectorStream| {
        let status = s.status();
        (status.failing, status.last_error.is_some_and(|e| e.starts_with("vector IO: ")))
    };
    assert_eq!(said(&s), (all, true), "asked before the worker ended");
    s.want(wanted());
    assert_eq!(said(&s), (all, true));
    s.move_region(VectorRegion::new([key()]).unwrap());
    assert_eq!(said(&s), (1, true));
    s.refresh_source();
    assert_eq!(said(&s), (0, true), "nothing asked for yet");
    s.want([(key(), 1.0)]);
    assert_eq!(said(&s), (1, true));
    s.set_region(region.clone());
    s.want(wanted());
    assert_eq!(said(&s), (all, true));
    assert!(s.poll().is_empty());
}
