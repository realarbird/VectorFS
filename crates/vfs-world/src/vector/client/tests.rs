use super::*;
use crate::vector::testing::*;
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicU64, Ordering},
};
struct FakeClock(Arc<AtomicU64>);
impl Clock for FakeClock {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}
struct FakeTransport {
    replies: VecDeque<Response>,
    seen: Arc<Mutex<Vec<Request>>>,
}
impl Transport for FakeTransport {
    fn get(&mut self, r: &Request) -> Result<Response> {
        assert!(approved_url(&r.url));
        self.seen.lock().unwrap().push(Request {
            url: r.url.clone(),
            metadata: r.metadata,
            etag: r.etag.clone(),
            modified: r.modified.clone(),
        });
        self.replies.pop_front().ok_or_else(|| VectorError::Http("unexpected request".into()))
    }
}
fn response(body: Vec<u8>) -> Response {
    Response {
        status: 200,
        wire_bytes: Some(body.len() as u64),
        body,
        etag: Some("\"fixture\"".into()),
        modified: None,
        control: Some("public, max-age=3600".into()),
        retry_after: None,
        age: 0,
    }
}
fn metadata() -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"tiles":[generation().template],"maxzoom":14})).unwrap()
}
struct Harness {
    client: Client,
    time: Arc<AtomicU64>,
    seen: Arc<Mutex<Vec<Request>>>,
    _dir: Scratch,
}
fn harness(replies: Vec<Response>) -> Harness {
    let dir = Scratch::new();
    let disk = Disk::new(dir.0.clone(), CacheLimits::default()).unwrap();
    let time = Arc::new(AtomicU64::new(100_000));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let client = Client {
        disk,
        transport: Box::new(FakeTransport { replies: replies.into(), seen: seen.clone() }),
        clock: Box::new(FakeClock(time.clone())),
        generation: None,
        gate: Arc::new(Mutex::new(Gate::default())),
        generation_check: MetadataCheck::default(),
        latest_check: MetadataCheck::default(),
        offline: false,
        rediscover: false,
        unanswered: None,
    };
    Harness { client, time, seen, _dir: dir }
}
impl Harness {
    /// The requests and bytes the hour to now has counted.
    fn spent(&self) -> (usize, u64) {
        let now = self.time.load(Ordering::SeqCst);
        self.client.disk.hour(now).unwrap().spent(now)
    }
    /// The journal's records, line by line.
    fn records(&self) -> Vec<crate::vector::cache::Journal> {
        let path = self.client.disk.root.join(crate::vector::cache::JOURNAL);
        let text = std::fs::read_to_string(path).unwrap_or_default();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn load(&mut self) -> Result<(VectorTile, crate::vector::TileOrigin)> {
        self.load_at(key())
    }
    fn load_at(&mut self, tile_key: TileKey) -> Result<(VectorTile, crate::vector::TileOrigin)> {
        let region = VectorRegion::around(key()).unwrap();
        for _ in 0..20 {
            match self.client.load(&region, tile_key) {
                Err(VectorError::Deferred(t) | VectorError::RetryAfter(t)) => {
                    self.time.store(t, Ordering::SeqCst)
                }
                r => return r,
            }
        }
        panic!("defer loop")
    }
}
#[test]
fn cold_warm_etag_304_and_offline_cache_have_no_live_http() {
    let mut not_modified = response(Vec::new());
    not_modified.status = 304;
    let mut h = harness(vec![
        response(metadata()),
        response(metadata()),
        response(FIXTURE.to_vec()),
        response(metadata()),
        response(metadata()),
        not_modified,
    ]);
    let (t, o) = h.load().unwrap();
    assert_eq!(t.aeroways.len(), 117);
    assert_eq!(o, crate::vector::TileOrigin::Network);
    assert_eq!(h.seen.lock().unwrap().len(), 3);
    assert!(matches!(h.load().unwrap().1, crate::vector::TileOrigin::Cache { .. }));
    assert_eq!(h.seen.lock().unwrap().len(), 3);
    h.time.fetch_add(3_600_001, Ordering::SeqCst);
    h.load().unwrap();
    let seen = h.seen.lock().unwrap();
    assert_eq!(seen.len(), 6);
    assert_eq!(seen[0].url, LATEST);
    assert_eq!(seen[1].url, generation().metadata_url());
    assert_eq!(seen.last().unwrap().etag.as_deref(), Some("\"fixture\""));
    drop(seen);
    h.client.offline = true;
    h.time.fetch_add(86_400_000, Ordering::SeqCst);
    assert!(matches!(h.load().unwrap().1, crate::vector::TileOrigin::Cache { .. }));
    assert_eq!(h.seen.lock().unwrap().len(), 6);
}
#[test]
fn no_store_and_validation_policy_do_not_become_fresh_disk_data() {
    let mut no_store = response(FIXTURE.to_vec());
    no_store.control = Some("no-store".into());
    let mut h = harness(vec![response(metadata()), response(metadata()), no_store]);
    assert_eq!(h.load().unwrap().1, crate::vector::TileOrigin::NetworkNoStore);
    assert!(h.client.disk.read(&generation(), key()).unwrap().is_none());
    let r = Response {
        control: Some("public, max-age=30, no-cache, must-revalidate".into()),
        age: 5,
        ..response(Vec::new())
    };
    let p = policy(&r, 1000);
    assert!(p.must_validate);
    assert_eq!(p.fresh_until, 26_000);
}
#[test]
fn source_rollover_does_not_cache_latest_under_old_generation() {
    let mut changed: serde_json::Value = serde_json::from_slice(&metadata()).unwrap();
    changed["tiles"][0] = "https://tiles.openfreemap.org/planet/20261108_080000_pt/{z}/{x}/{y}.pbf".into();
    let mut h = harness(vec![response(metadata()), response(serde_json::to_vec(&changed).unwrap())]);
    assert!(matches!(h.load(), Err(VectorError::SourceGenerationChanged)));
    assert!(h.client.disk.read(&generation(), key()).unwrap().is_none());
    assert_eq!(h.seen.lock().unwrap().len(), 2);
}
#[test]
fn host_gate_concurrency_cooldown_backoff_and_retry_after_are_clock_driven() {
    let mut g = Gate::default();
    assert!(g.start(1000).is_ok());
    assert!(matches!(g.start(1499), Err(VectorError::Deferred(1500))));
    assert!(g.start(1500).is_ok());
    assert!(g.start(2000).is_err());
    g.active -= 1;
    assert!(g.start(2000).is_ok());
    g.active = 0;
    g.cooldown = 9000;
    assert!(matches!(g.start(3000), Err(VectorError::Deferred(9000))));
    assert!(g.start(9000).is_ok());
    assert_eq!(retry_time("12", 1000), Some(13000));
    assert_eq!(retry_time("Wed, 04 Nov 2026 00:00:00 GMT", 0), Some(1793750400000));
    assert!(retry_time("bad", 0).is_none());
    let mut busy = response(Vec::new());
    busy.status = 429;
    busy.retry_after = Some("20".into());
    let mut h = harness(vec![busy, response(metadata()), response(metadata()), response(FIXTURE.to_vec())]);
    h.load().unwrap();
    assert!(h.time.load(Ordering::SeqCst) >= 120000);
    assert_eq!(h.seen.lock().unwrap().len(), 4);
}
#[test]
fn redirects_failed_attempts_unknown_lengths_and_expansion_are_bounded() {
    let mut r = response(Vec::new());
    r.status = 302;
    let mut h = harness(vec![r]);
    assert!(matches!(h.load(), Err(VectorError::Http(_))));
    let (requests, charged) = h.spent();
    assert!(requests == 1 && charged <= MAX_METADATA_BYTES);
    let mut m = response(metadata());
    m.wire_bytes = None;
    let mut h = harness(vec![m, response(metadata()), response(FIXTURE.to_vec())]);
    h.load().unwrap();
    assert_eq!(h.spent(), (3, MAX_METADATA_BYTES + metadata().len() as u64 + FIXTURE.len() as u64));
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    let mut gzip = GzEncoder::new(Vec::new(), Compression::best());
    gzip.write_all(&vec![0; MAX_PBF_BYTES + 1]).unwrap();
    let b = gzip.finish().unwrap();
    assert!(b.len() < MAX_INPUT_BYTES as usize);
    assert!(matches!(
        expanded_read(flate2::read::GzDecoder::new(b.as_slice()), MAX_PBF_BYTES),
        Err(VectorError::Limit("expanded HTTP body"))
    ));
}
#[test]
fn fixed_host_and_headers_exclude_unapproved_endpoints() {
    for u in [
        "http://tiles.openfreemap.org/planet/latest",
        "https://evil.example/planet/latest",
        "https://tiles.openfreemap.org.evil/planet/latest",
        "https://tiles.openfreemap.org/planet/x/../../x",
        "https://tiles.openfreemap.org/planet/x/14/0/16384.pbf",
        "https://tiles.openfreemap.org/planet/x/14/0/0.pbf?token=x",
        "https://tiles.openfreemap.org/planet/x/10/1024/0.pbf",
        "https://tiles.openfreemap.org/planet/x/12/0/0.pbf",
    ] {
        assert!(!approved_url(u));
    }
    assert!(approved_url(&generation().tile_url(key())));
    // The far sea's zoom, and only inside its world.
    assert!(approved_url(&generation().tile_url(TileKey { z: FAR_SEA_ZOOM, x: 1023, y: 0 })));
    assert_eq!(UA, "VectorFS/0.2.0");
    // The real agent has redirects disabled, a global 15s timeout and only app-version UA.
    let http = Http::new();
    assert_eq!(http.agent.config().max_redirects(), 0);
    assert!(
        matches!(http.agent.config().user_agent(), ureq::config::AutoHeaderValue::Provided(v) if v.as_str()==UA)
    );
}

#[test]
fn explicit_rediscovery_uses_new_generation_and_keeps_counting_the_same_hour() {
    let mut changed: serde_json::Value = serde_json::from_slice(&metadata()).unwrap();
    changed["tiles"][0] = "https://tiles.openfreemap.org/planet/20261108_080000_pt/{z}/{x}/{y}.pbf".into();
    let changed = serde_json::to_vec(&changed).unwrap();
    let mut h = harness(vec![
        response(metadata()),
        response(metadata()),
        response(FIXTURE.to_vec()),
        response(changed.clone()),
        response(changed),
        response(FIXTURE.to_vec()),
    ]);
    let old = h.load().unwrap().0.generation;
    let before = h.spent();
    h.client.refresh_source();
    let new = h.load().unwrap().0.generation;
    assert_ne!(old, new);
    let after = h.spent();
    assert!(after.0 == before.0 + 3 && after.1 > before.1);
    assert!(h.client.disk.read(&generation(), key()).unwrap().is_some());
}

#[test]
fn explicit_offline_mode_still_honors_required_http_validation() {
    let mut r = response(FIXTURE.to_vec());
    r.control = Some("no-cache, max-age=3600".into());
    let mut h = harness(vec![response(metadata()), response(metadata()), r]);
    h.load().unwrap();
    h.client.offline = true;
    assert!(matches!(h.load(), Err(VectorError::Invalid("cached tile requires online validation"))));
    assert_eq!(h.seen.lock().unwrap().len(), 3);
}

#[test]
fn ten_tile_misses_share_one_generation_check_until_metadata_expires() {
    let mut generation_reply = response(metadata());
    generation_reply.control = Some("max-age=60, public".into());
    let mut replies = vec![response(metadata()), generation_reply];
    replies.extend((0..10).map(|_| response(FIXTURE.to_vec())));
    replies.extend([response(metadata()), response(FIXTURE.to_vec())]);
    let mut h = harness(replies);
    let keys: Vec<_> = VectorRegion::around(key()).unwrap().keys().iter().copied().take(11).collect();
    for &k in &keys[..10] {
        assert_eq!(h.load_at(k).unwrap().1, TileOrigin::Network);
    }
    let seen = h.seen.lock().unwrap();
    assert_eq!(seen.iter().filter(|r| r.url == generation().metadata_url()).count(), 1);
    assert_eq!(seen.iter().filter(|r| r.url == LATEST).count(), 1);
    assert_eq!(seen.iter().filter(|r| !r.metadata).count(), 10);
    assert_eq!(seen.len(), 12);
    drop(seen);
    let due = h.client.generation_check.fresh_until.unwrap();
    h.time.store(due, Ordering::SeqCst);
    h.load_at(keys[10]).unwrap();
    assert_eq!(h.seen.lock().unwrap().iter().filter(|r| r.url == generation().metadata_url()).count(), 2);
}
#[test]
fn metadata_freshness_is_capped_at_an_hour_and_rediscovery_resets_it() {
    let mut check = MetadataCheck::default();
    let now = 10_000;
    let r = Response { control: Some("max-age=315360000, public".into()), ..response(metadata()) };
    check.record(key(), &r, now);
    check.request_key = None;
    assert_eq!(check.fresh_until, Some(now + 3_600_000));
    let other = TileKey { x: key().x + 1, ..key() };
    assert!(!check.due(other, now + 3_599_999));
    assert!(check.due(other, now + 3_600_000));
    let zero = Response { control: Some("max-age=0".into()), ..response(metadata()) };
    let mut continuation = MetadataCheck::default();
    continuation.record(key(), &zero, now);
    assert!(!continuation.due(key(), now + 500));
    assert!(continuation.due(other, now + 500));
    assert!(continuation.due(key(), now + 15_000));
    for (control, until) in [
        ("max-age=60, must-revalidate", now + 60_000),
        ("max-age=60, no-cache", now),
        ("max-age=60, no-store", now),
    ] {
        let r = Response { control: Some(control.into()), ..response(metadata()) };
        let mut check = MetadataCheck::default();
        check.record(key(), &r, now);
        assert_eq!(check.fresh_until, Some(until));
    }
    let mut h = harness(Vec::new());
    h.client.generation_check = check;
    h.client.latest_check.record(key(), &r, now);
    h.client.refresh_source();
    assert!(h.client.generation_check.due(key(), now));
    assert!(h.client.latest_check.due(key(), now));
}
#[test]
fn zero_age_metadata_resumes_after_rate_deferral_without_refetching_forever() {
    let zero = || Response { control: Some("max-age=0, public".into()), ..response(metadata()) };
    let mut h = harness(vec![zero(), zero(), response(FIXTURE.to_vec())]);
    h.load().unwrap();
    assert_eq!(h.seen.lock().unwrap().len(), 3);
}
#[test]
fn split_cache_control_field_orders_keep_freshness_and_restrictions() {
    use ureq::http::{HeaderMap, HeaderValue};
    for lines in [
        ["public", "max-age=315360000"],
        ["max-age=315360000", "public"],
        ["no-store", "max-age=315360000"],
        ["max-age=315360000", "no-store"],
        ["no-cache", "max-age=60"],
        ["max-age=60", "no-cache"],
    ] {
        let mut headers = HeaderMap::new();
        for line in lines {
            headers.append("cache-control", HeaderValue::from_static(line));
        }
        let r = Response { control: cache_control(&headers).unwrap(), ..response(Vec::new()) };
        let p = policy(&r, 1000);
        assert_eq!(p.no_store, lines.contains(&"no-store"));
        assert_eq!(p.must_validate, lines.contains(&"no-cache"));
        assert_eq!(
            p.fresh_until,
            1000 + if lines.contains(&"max-age=60") { 60_000 } else { 315_360_000_000 }
        );
    }
    let mut headers = HeaderMap::new();
    headers.append("cache-control", HeaderValue::from_str(&"a".repeat(4097)).unwrap());
    assert!(matches!(cache_control(&headers), Err(VectorError::Limit("Cache-Control header"))));
    assert!(cache_control(&HeaderMap::new()).unwrap().is_none());
}
#[test]
fn a_gzip_body_is_charged_its_compressed_size_and_decoded() {
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    let mut gzip = GzEncoder::new(Vec::new(), Compression::best());
    gzip.write_all(FIXTURE).unwrap();
    let wire = gzip.finish().unwrap();
    assert!(wire.len() < FIXTURE.len());
    let (body, received) = read_body(wire.as_slice(), Some("gzip"), MAX_PBF_BYTES).unwrap();
    assert_eq!(body, FIXTURE);
    assert_eq!(received, wire.len() as u64);

    let (body, received) = read_body(FIXTURE, None, MAX_PBF_BYTES).unwrap();
    assert_eq!((body.as_slice(), received), (FIXTURE, FIXTURE.len() as u64));
    let (_, received) = read_body(FIXTURE, Some(" Identity "), MAX_PBF_BYTES).unwrap();
    assert_eq!(received, FIXTURE.len() as u64);

    assert!(matches!(read_body(FIXTURE, Some("br"), MAX_PBF_BYTES), Err(VectorError::Http(_))));
    let mut bomb = GzEncoder::new(Vec::new(), Compression::best());
    bomb.write_all(&vec![0; MAX_PBF_BYTES + 1]).unwrap();
    let bomb = bomb.finish().unwrap();
    assert!(matches!(
        read_body(bomb.as_slice(), Some("gzip"), MAX_PBF_BYTES),
        Err(VectorError::Limit("expanded HTTP body"))
    ));
}

/// Fails its first requests with `errors`, then hands the rest to `inner`. Counts every request
/// that reaches it.
struct FailFirst {
    errors: VecDeque<VectorError>,
    inner: Box<dyn Transport>,
    calls: Arc<AtomicU64>,
}
impl Transport for FailFirst {
    fn get(&mut self, r: &Request) -> Result<Response> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match self.errors.pop_front() {
            Some(error) => Err(error),
            None => self.inner.get(r),
        }
    }
}
/// Puts a `FailFirst` in front of the harness's transport, and returns its count of requests.
fn failing_first(h: &mut Harness, errors: Vec<VectorError>) -> Arc<AtomicU64> {
    let placeholder = FakeTransport { replies: VecDeque::new(), seen: h.seen.clone() };
    let inner = std::mem::replace(&mut h.client.transport, Box::new(placeholder));
    let calls = Arc::new(AtomicU64::new(0));
    h.client.transport = Box::new(FailFirst { errors: errors.into(), inner, calls: calls.clone() });
    calls
}

/// docs/design/m8-region-budget.md, gate 1, on the hour's journal (buildings-along-the-route.md,
/// gate 10): a request that got no response costs nothing, and one that got some of one still
/// charges its whole reservation.
#[test]
fn a_request_that_got_no_response_charges_the_hour_nothing() {
    use crate::vector::cache::Journal;
    // A cold load asks for the metadata twice (the generation, then the latest planet's), then
    // for the tile.
    let replies = || vec![response(metadata()), response(metadata()), response(FIXTURE.to_vec())];
    let mut clean = harness(replies());
    clean.load().unwrap();
    let clean_spent = clean.spent();
    let mut h = harness(replies());
    failing_first(&mut h, vec![VectorError::Unreached("offline".into())]);
    let t = h.time.load(Ordering::SeqCst);
    assert!(matches!(h.load(), Err(VectorError::Unreached(_))));
    assert_eq!(h.spent(), (0, 0));
    assert_eq!(
        h.records(),
        [
            Journal::Reserve { id: 0, at: t, bytes: MAX_METADATA_BYTES, key: None },
            Journal::Unanswered { id: 0 }
        ],
        "one reservation, with no answer"
    );
    // Past the wait that follows a request that got no answer (m8-vector-retry.md).
    h.time.fetch_add(2_000, Ordering::SeqCst);
    h.load().unwrap();
    assert_eq!(h.spent(), clean_spent, "as if the failure never happened");
    assert_eq!(clean_spent, (3, 2 * metadata().len() as u64 + FIXTURE.len() as u64));

    let mut h = harness(Vec::new());
    failing_first(&mut h, vec![VectorError::Http("connection reset".into())]);
    assert!(matches!(h.load(), Err(VectorError::Http(_))));
    assert_eq!(h.spent(), (1, MAX_METADATA_BYTES), "something arrived, so the whole reservation stays");
}

/// buildings-along-the-route.md, gate 1, through the client: once the hour is spent, a load is
/// `Deferred` until it has room, and nothing reaches the transport.
#[test]
fn past_the_hours_budget_a_load_waits_without_a_request() {
    let mut h = harness(vec![response(metadata()), response(metadata()), response(FIXTURE.to_vec())]);
    let t = h.time.load(Ordering::SeqCst);
    for i in 0..crate::vector::cache::HOURLY_REQUESTS as u64 {
        let id = h.client.disk.reserve(None, MAX_METADATA_BYTES, t - 1_000 + i).unwrap();
        h.client.disk.settle(id, 10, t - 1_000 + i).unwrap();
    }
    let region = VectorRegion::around(key()).unwrap();
    let hour = crate::vector::cache::HOUR_MS;
    assert!(matches!(h.client.load(&region, key()), Err(VectorError::Deferred(u)) if u == t - 1_000 + hour));
    assert!(h.seen.lock().unwrap().is_empty());
    h.time.store(t - 1_000 + hour + 2, Ordering::SeqCst);
    h.load().unwrap();
    assert_eq!(h.seen.lock().unwrap().len(), 3);
}

/// docs/design/m8-region-budget.md, gate 2: the real agent, against a local plain-HTTP listener,
/// tells a request that got no response from one that got part of one.
#[test]
fn the_agent_tells_a_request_that_got_no_response() {
    use std::{io::Write, net::TcpListener, thread};
    let http = Http::with_proxy(None);
    let get = |port: u16| http.call(http.agent.get(format!("http://127.0.0.1:{port}/14/1/1.pbf")));
    // A listener that reads the request, sends `reply` and closes.
    let serve = |reply: &'static [u8]| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            stream.write_all(reply).unwrap();
        });
        port
    };
    let refused = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    assert!(matches!(get(refused), Err(VectorError::Unreached(_))), "connection refused");
    assert!(matches!(get(serve(b"")), Err(VectorError::Unreached(_))), "closed without a byte");
    assert!(matches!(get(serve(b"HTTP/1.1 2")), Err(VectorError::Http(_))), "part of a status line");
    let mut response =
        get(serve(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello")).unwrap();
    let reader = response.body_mut().with_config().limit(MAX_INPUT_BYTES).reader();
    assert_eq!(read_body(reader, None, MAX_PBF_BYTES).unwrap(), (b"hello".to_vec(), 5));
}

/// docs/design/m8-vector-retry.md, gate 2: after a request that got no answer, the client sends
/// nothing for a while, doubling to 30 s. Anything else that comes back ends the wait.
#[test]
fn after_a_request_that_got_no_answer_the_client_waits() {
    let records = |h: &Harness| h.records().len();
    let now = |h: &Harness| h.time.load(Ordering::SeqCst);
    let unreached = |text: &str| VectorError::Unreached(text.into());
    let replies = || vec![response(metadata()), response(metadata()), response(FIXTURE.to_vec())];

    // (a) and (b): nothing reaches the transport in the wait, and the load fails as the last did.
    let mut h = harness(replies());
    let calls = failing_first(&mut h, vec![unreached("offline")]);
    let t = now(&h);
    assert!(matches!(h.load(), Err(VectorError::Unreached(e)) if e == "offline"));
    assert_eq!((calls.load(Ordering::SeqCst), records(&h)), (1, 2));
    h.time.store(t + 1_999, Ordering::SeqCst);
    assert!(matches!(h.load(), Err(VectorError::Unreached(e)) if e == "offline"));
    assert_eq!((calls.load(Ordering::SeqCst), records(&h)), (1, 2), "no request, no record");
    h.time.store(t + 2_000, Ordering::SeqCst);
    h.load().unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 4, "the two metadata requests and the tile");

    // (c) Consecutive failures wait 2, 4, 8, 16, 30 and 30 s.
    let waits = [2_000, 4_000, 8_000, 16_000, 30_000, 30_000];
    let mut h = harness(Vec::new());
    let calls = failing_first(&mut h, (0..waits.len()).map(|i| unreached(&format!("failure {i}"))).collect());
    for (i, wait) in waits.into_iter().enumerate() {
        let t = now(&h);
        assert!(h.load().is_err());
        assert_eq!(calls.load(Ordering::SeqCst), i as u64 + 1);
        h.time.store(t + wait - 1, Ordering::SeqCst);
        assert!(matches!(h.load(), Err(VectorError::Unreached(e)) if e == format!("failure {i}")));
        assert_eq!(calls.load(Ordering::SeqCst), i as u64 + 1, "failure {i}: held for {wait} ms");
        h.time.store(t + wait, Ordering::SeqCst);
    }

    // (d) A response ends it: the next failure waits 2 s again, not 8. A failure after a byte
    // arrived ends it too: the next request goes as soon as the rate gate lets it.
    let mut h = harness(replies());
    failing_first(&mut h, vec![unreached("first"), unreached("second")]);
    assert!(h.load().is_err());
    h.time.fetch_add(2_000, Ordering::SeqCst);
    assert!(h.load().is_err());
    h.time.fetch_add(4_000, Ordering::SeqCst);
    h.load().unwrap();
    // The harness's own transport has no replies left, so past "third" it fails as `Http`.
    let calls = failing_first(&mut h, vec![unreached("third")]);
    let other = TileKey { x: key().x + 1, ..key() };
    assert!(matches!(h.load_at(other), Err(VectorError::Unreached(e)) if e == "third"));
    let failed_at = now(&h);
    h.time.store(failed_at + 1_999, Ordering::SeqCst);
    assert!(matches!(h.load_at(other), Err(VectorError::Unreached(e)) if e == "third"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    h.time.store(failed_at + 2_000, Ordering::SeqCst);
    assert!(matches!(h.load_at(other), Err(VectorError::Http(_))));
    assert_eq!(calls.load(Ordering::SeqCst), 2, "the wait was 2 s");
    assert!(matches!(h.load_at(other), Err(VectorError::Http(_))));
    assert_eq!(calls.load(Ordering::SeqCst), 3, "an Http failure holds nothing back");

    // (e) In the wait, a fresh tile in the cache still loads.
    let mut h = harness(replies());
    h.load().unwrap();
    let calls = failing_first(&mut h, vec![unreached("offline")]);
    assert!(matches!(h.load_at(other), Err(VectorError::Unreached(_))));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let (_, origin) = h.load().unwrap();
    assert!(matches!(origin, crate::vector::TileOrigin::Cache { .. }));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

/// m8-vector-retry.md, "Review polish", gate 2: an explicit refresh's requests go out at once,
/// in the wait that follows a request that got no answer.
#[test]
fn a_refresh_ends_the_wait() {
    let replies = vec![response(metadata()), response(metadata()), response(FIXTURE.to_vec())];
    let mut h = harness(replies);
    let calls = failing_first(&mut h, vec![VectorError::Unreached("offline".into())]);
    assert!(matches!(h.load(), Err(VectorError::Unreached(e)) if e == "offline"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    h.client.refresh_source();
    h.load().unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 4, "the two metadata requests and the tile, at once");
}
