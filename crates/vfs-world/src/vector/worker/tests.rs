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
            shutdown: false,
            last_error: None,
            failed: HashSet::new(),
            refresh_source: false,
        }),
        ready: Condvar::new(),
    });
    let (send, results) = mpsc::sync_channel(2);
    (VectorStream { shared, results, thread: None, tiles: HashMap::new(), clock: 0 }, send)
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
    complete(&send, 0, keys[0], 100);
    s.poll();
    let pinned = s.tile(keys[0]).unwrap();
    for &k in &keys[1..] {
        complete(&send, 0, k, 100);
        s.poll();
    }
    assert_eq!(s.status().resident_tiles, 128);
    assert!(s.tile(keys[0]).is_none());
    assert_eq!(pinned.key, keys[0]);
    let large = MAX_RESIDENT_BYTES / 2 + 1;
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
