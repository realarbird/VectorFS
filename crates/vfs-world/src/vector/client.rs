use super::{
    cache::{Disk, Header, Policy, Stored, valid_validator},
    *,
};
use std::{
    io::Read,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use ureq::unversioned::{
    resolver::DefaultResolver,
    transport::{Buffers, ConnectionDetails, Connector, DefaultConnector, NextTimeout, Transport as Link},
};
pub(super) const LATEST: &str = "https://tiles.openfreemap.org/planet/latest";
const UA: &str = concat!("VectorFS/", env!("CARGO_PKG_VERSION"));
pub(super) trait Clock: Send {
    fn now(&self) -> u64;
}
pub(super) struct WallClock;
impl Clock for WallClock {
    fn now(&self) -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis().min(u128::from(u64::MAX))
            as u64
    }
}
pub(super) struct Request {
    pub url: String,
    pub metadata: bool,
    pub etag: Option<String>,
    pub modified: Option<String>,
}
pub(super) struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    pub wire_bytes: Option<u64>,
    pub etag: Option<String>,
    pub modified: Option<String>,
    pub control: Option<String>,
    pub retry_after: Option<String>,
    pub age: u64,
}
pub(super) trait Transport: Send {
    fn get(&mut self, request: &Request) -> Result<Response>;
}
pub(super) struct Http {
    agent: ureq::Agent,
    /// Whether any byte of a response has arrived since the request began.
    heard: Arc<AtomicBool>,
}
impl Http {
    pub fn new() -> Self {
        Self::with_proxy(ureq::Proxy::try_from_env())
    }
    fn with_proxy(proxy: Option<ureq::Proxy>) -> Self {
        let config = ureq::Agent::config_builder()
            .tls_config(crate::tls_config())
            .timeout_global(Some(Duration::from_secs(15)))
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(UA)
            .proxy(proxy)
            .build();
        let heard = Arc::new(AtomicBool::new(false));
        let connector = DefaultConnector::new().chain(Heard(Arc::clone(&heard)));
        Self { agent: ureq::Agent::with_parts(config, connector, DefaultResolver::default()), heard }
    }
    /// Sends `request`. A failure before any byte of a response arrived is `Unreached`: nothing
    /// was downloaded, so the hour's budget charges it nothing (m8-region-budget.md).
    fn call(
        &self,
        request: ureq::RequestBuilder<ureq::typestate::WithoutBody>,
    ) -> Result<ureq::http::Response<ureq::Body>> {
        self.heard.store(false, Ordering::SeqCst);
        request.call().map_err(|e| {
            if self.heard.load(Ordering::SeqCst) {
                VectorError::Http(e.to_string())
            } else {
                VectorError::Unreached(e.to_string())
            }
        })
    }
}
/// The last link of the agent's connector chain, after TCP, a proxy's CONNECT and TLS: it wraps
/// each connection so the agent can tell whether any byte of a response arrived.
#[derive(Debug)]
struct Heard(Arc<AtomicBool>);
impl Connector<Box<dyn Link>> for Heard {
    type Out = Listening;
    fn connect(
        &self,
        _: &ConnectionDetails,
        chained: Option<Box<dyn Link>>,
    ) -> std::result::Result<Option<Listening>, ureq::Error> {
        Ok(chained.map(|inner| Listening { inner, heard: Arc::clone(&self.0) }))
    }
}
/// A connection that notes when input arrives. Pooled connections keep it.
#[derive(Debug)]
struct Listening {
    inner: Box<dyn Link>,
    heard: Arc<AtomicBool>,
}
impl Link for Listening {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.inner.buffers()
    }
    fn transmit_output(
        &mut self,
        amount: usize,
        timeout: NextTimeout,
    ) -> std::result::Result<(), ureq::Error> {
        self.inner.transmit_output(amount, timeout)
    }
    fn await_input(&mut self, timeout: NextTimeout) -> std::result::Result<bool, ureq::Error> {
        let progress = self.inner.await_input(timeout)?;
        if progress {
            self.heard.store(true, Ordering::SeqCst);
        }
        Ok(progress)
    }
    fn is_open(&mut self) -> bool {
        self.inner.is_open()
    }
    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}
impl Transport for Http {
    fn get(&mut self, r: &Request) -> Result<Response> {
        if !approved_url(&r.url) {
            return Err(VectorError::Invalid("unapproved request URL"));
        }
        // ureq's transparent gzip strips Content-Length and hides the compressed size, so the
        // workspace builds it without gzip. This client asks for gzip and decodes it in read_body.
        let mut req = self
            .agent
            .get(&r.url)
            .header(
                "accept",
                if r.metadata { "application/json" } else { "application/vnd.mapbox-vector-tile" },
            )
            .header("accept-encoding", "gzip");
        if let Some(v) = r.etag.as_deref().filter(|v| valid_validator(v)) {
            req = req.header("if-none-match", v);
        }
        if let Some(v) = r.modified.as_deref().filter(|v| valid_validator(v)) {
            req = req.header("if-modified-since", v);
        }
        let mut response = self.call(req)?;
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .filter(|v| valid_validator(v))
                .map(str::to_owned)
        };
        let status = response.status().as_u16();
        let declared: Option<u64> = if response.headers().contains_key("transfer-encoding") {
            None
        } else {
            header("content-length").and_then(|v| v.parse().ok())
        };
        let encoding = header("content-encoding");
        let etag = header("etag");
        let modified = header("last-modified");
        let control = cache_control(response.headers())?;
        let retry_after = header("retry-after");
        let age = header("age").and_then(|v| v.parse().ok()).unwrap_or(0);
        let input = if r.metadata { MAX_METADATA_BYTES } else { MAX_INPUT_BYTES };
        let output = if r.metadata { MAX_METADATA_BYTES as usize } else { MAX_PBF_BYTES };
        if declared.is_some_and(|n| n > input) {
            return Err(VectorError::Limit("HTTP input"));
        }
        let reader = response.body_mut().with_config().limit(input).reader();
        let (body, received) = read_body(reader, encoding.as_deref(), output)?;
        Ok(Response { status, body, wire_bytes: Some(received), etag, modified, control, retry_after, age })
    }
}
// Cache-Control is a list-valued field and may arrive as several field lines.
fn cache_control(headers: &ureq::http::HeaderMap) -> Result<Option<String>> {
    let mut combined = String::new();
    let mut present = false;
    for value in headers.get_all("cache-control") {
        let value = value.to_str().map_err(|_| VectorError::Invalid("Cache-Control header"))?;
        let separator = if present { 2 } else { 0 };
        if combined.len() + separator + value.len() > 4096 {
            return Err(VectorError::Limit("Cache-Control header"));
        }
        if present {
            combined.push_str(", ");
        }
        combined.push_str(value);
        present = true;
    }
    Ok(present.then_some(combined))
}
/// Reads a whole response body that decodes to at most `max` bytes, returning it with the number
/// of bytes that arrived. Only identity and gzip are accepted, since only gzip is asked for.
pub(super) fn read_body(raw: impl Read, encoding: Option<&str>, max: usize) -> Result<(Vec<u8>, u64)> {
    let mut counted = Counted { inner: raw, bytes: 0 };
    let body = match encoding.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        None | Some("identity") => expanded_read(&mut counted, max)?,
        Some("gzip" | "x-gzip") => {
            let body = expanded_read(flate2::read::MultiGzDecoder::new(&mut counted), max)?;
            // The decoder can stop at the end of the last member; the charge covers every byte.
            std::io::copy(&mut counted, &mut std::io::sink())?;
            body
        }
        Some(_) => return Err(VectorError::Http("unsupported content encoding".into())),
    };
    Ok((body, counted.bytes))
}
struct Counted<R> {
    inner: R,
    bytes: u64,
}
impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buffer)?;
        self.bytes += n as u64;
        Ok(n)
    }
}
pub(super) fn expanded_read(reader: impl Read, max: usize) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    reader.take(max as u64 + 1).read_to_end(&mut b)?;
    if b.len() > max {
        return Err(VectorError::Limit("expanded HTTP body"));
    }
    Ok(b)
}
fn approved_url(url: &str) -> bool {
    if url == LATEST {
        return true;
    }
    let Some(rest) = url.strip_prefix("https://tiles.openfreemap.org/planet/") else {
        return false;
    };
    let parts: Vec<_> = rest.split('/').collect();
    if parts.is_empty()
        || parts[0].is_empty()
        || parts[0].len() > 64
        || parts[0] == "latest"
        || !parts[0].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return false;
    }
    if parts.len() == 1 {
        return true;
    }
    if parts.len() != 4 {
        return false;
    }
    let x = parts[2].parse::<u32>();
    let y = parts[3].strip_suffix(".pbf").and_then(|s| s.parse::<u32>().ok());
    matches!((x, y), (Ok(x), Some(y)) if path_zoom(parts[1], x, y))
}
#[derive(Default)]
pub(super) struct Gate {
    next: u64,
    cooldown: u64,
    active: usize,
}
impl Gate {
    fn start(&mut self, now: u64) -> Result<()> {
        let until = self.next.max(self.cooldown);
        if now < until || self.active >= 2 {
            return Err(VectorError::Deferred(until.max(now.saturating_add(1))));
        }
        self.next = now.saturating_add(500);
        self.active += 1;
        Ok(())
    }
}
fn gate() -> Arc<Mutex<Gate>> {
    static G: OnceLock<Arc<Mutex<Gate>>> = OnceLock::new();
    Arc::clone(G.get_or_init(|| Arc::new(Mutex::default())))
}
struct Permit(Arc<Mutex<Gate>>);
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.lock().unwrap().active -= 1;
    }
}
fn retry_time(s: &str, now: u64) -> Option<u64> {
    if let Ok(n) = s.parse::<u64>() {
        return Some(now.saturating_add(n.saturating_mul(1000)));
    }
    chrono::DateTime::parse_from_rfc2822(s)
        .ok()
        .and_then(|d| u64::try_from(d.timestamp_millis()).ok())
        .map(|t| t.max(now))
}
fn policy(r: &Response, now: u64) -> Policy {
    let mut p = Policy { no_store: false, must_validate: false, fresh_until: now };
    let mut seconds = 0;
    for directive in r.control.as_deref().unwrap_or("").split(',').map(str::trim) {
        let d = directive.to_ascii_lowercase();
        if d == "no-store" {
            p.no_store = true;
        }
        if d == "no-cache" || d == "must-revalidate" {
            p.must_validate = true;
        }
        if let Some(s) = d.strip_prefix("max-age=") {
            seconds = s.trim_matches('"').parse::<u64>().unwrap_or(0);
        }
    }
    p.fresh_until = now.saturating_add(seconds.saturating_sub(r.age).saturating_mul(1000));
    p
}
/// Share validation across tile misses. The request key only resumes a validation already
/// performed before a rate-gate deferral, including max-age=0; a new key never forces a fetch.
#[derive(Default)]
struct MetadataCheck {
    fresh_until: Option<u64>,
    request_key: Option<TileKey>,
    request_until: u64,
}
impl MetadataCheck {
    fn due(&self, key: TileKey, now: u64) -> bool {
        (self.request_key != Some(key) || now >= self.request_until)
            && self.fresh_until.is_none_or(|until| now >= until)
    }
    fn record(&mut self, key: TileKey, response: &Response, now: u64) {
        let p = policy(response, now);
        // must-revalidate applies after freshness expires; no-cache requires a new check.
        let no_cache = response
            .control
            .as_deref()
            .unwrap_or("")
            .split(',')
            .any(|d| d.trim().eq_ignore_ascii_case("no-cache"));
        self.fresh_until =
            Some(if p.no_store || no_cache { now } else { p.fresh_until.min(now.saturating_add(3_600_000)) });
        self.request_key = Some(key);
        self.request_until = now.saturating_add(15_000);
    }
}
pub(super) struct Client {
    pub disk: Disk,
    transport: Box<dyn Transport>,
    clock: Box<dyn Clock>,
    pub generation: Option<Generation>,
    gate: Arc<Mutex<Gate>>,
    generation_check: MetadataCheck,
    latest_check: MetadataCheck,
    offline: bool,
    rediscover: bool,
    /// After requests that got no answer, when the next may be sent (m8-vector-retry.md).
    unanswered: Option<Unanswered>,
}
/// Requests that got no response in a row, the time the next may be sent, and the last one's
/// error, which a load in the wait fails with.
struct Unanswered {
    streak: u32,
    until: u64,
    error: String,
}
/// The wait after the first request in a row that got no answer, doubling to the last.
const UNANSWERED_FIRST: u64 = 2_000;
const UNANSWERED_LAST: u64 = 30_000;
fn unanswered_wait(streak: u32) -> u64 {
    UNANSWERED_FIRST.saturating_mul(1 << streak.saturating_sub(1).min(8)).min(UNANSWERED_LAST)
}
impl Client {
    pub fn new(disk: Disk, offline: bool) -> Self {
        Self {
            disk,
            transport: Box::new(Http::new()),
            clock: Box::new(WallClock),
            generation: None,
            gate: gate(),
            generation_check: MetadataCheck::default(),
            latest_check: MetadataCheck::default(),
            offline,
            rediscover: false,
            unanswered: None,
        }
    }
    /// A client on `transport` and `clock`, with a gate of its own, for tests.
    #[cfg(test)]
    pub fn with_transport(disk: Disk, transport: Box<dyn Transport>, clock: Box<dyn Clock>) -> Self {
        Self { transport, clock, gate: Arc::new(Mutex::new(Gate::default())), ..Self::new(disk, false) }
    }
    pub fn refresh_source(&mut self) {
        self.generation = None;
        self.rediscover = true;
        self.generation_check = MetadataCheck::default();
        self.latest_check = MetadataCheck::default();
        // A refresh's requests go out at once (m8-vector-retry.md, "Review polish").
        self.unanswered = None;
    }
    /// Sends `r`, for `key`'s tile or the metadata, within the hour's budget
    /// (buildings-along-the-route.md, step 1): past it, `Deferred` until it has room.
    fn request(&mut self, key: Option<TileKey>, r: Request) -> Result<Response> {
        let now = self.clock.now();
        // Requests that got no answer are followed by a wait, in which a load fails as the last
        // one did, with no request and no journal record (m8-vector-retry.md).
        if let Some(u) = &self.unanswered
            && now < u.until
        {
            return Err(VectorError::Unreached(u.error.clone()));
        }
        self.gate.lock().unwrap().start(now)?;
        let _permit = Permit(Arc::clone(&self.gate));
        let input = if r.metadata { MAX_METADATA_BYTES } else { MAX_INPUT_BYTES };
        let ticket = self.disk.reserve(key, input, now)?;
        let response = match self.transport.get(&r) {
            Ok(response) => response,
            // Nothing arrived, so nothing was downloaded: the reservation no longer counts
            // (m8-region-budget.md). Any other failure keeps its whole reservation.
            Err(VectorError::Unreached(error)) => {
                self.disk.unanswered(ticket, self.clock.now())?;
                let streak = self.unanswered.as_ref().map_or(0, |u| u.streak).saturating_add(1);
                let until = self.clock.now().saturating_add(unanswered_wait(streak));
                self.unanswered = Some(Unanswered { streak, until, error: error.clone() });
                return Err(VectorError::Unreached(error));
            }
            Err(error) => {
                self.unanswered = None;
                return Err(error);
            }
        };
        self.unanswered = None;
        // A body received in full is charged the bytes counted on the wire. A transport without
        // a count, and any failed attempt, keeps the full reserved ceiling.
        if let Some(n) = response.wire_bytes.filter(|n| *n <= input) {
            self.disk.settle(ticket, n, self.clock.now())?;
        }
        if response.body.len() > if r.metadata { MAX_METADATA_BYTES as usize } else { MAX_PBF_BYTES } {
            return Err(VectorError::Limit("response"));
        }
        if [429, 503].contains(&response.status) {
            let until = response
                .retry_after
                .as_deref()
                .and_then(|s| retry_time(s, now))
                .unwrap_or(now.saturating_add(4000));
            {
                let mut g = self.gate.lock().unwrap();
                g.cooldown = g.cooldown.max(until);
            };
            return Err(VectorError::RetryAfter(until));
        }
        if (300..400).contains(&response.status) && response.status != 304 {
            return Err(VectorError::Http("redirect rejected".into()));
        }
        Ok(response)
    }
    pub fn load(
        &mut self,
        region: &VectorRegion,
        key: TileKey,
    ) -> Result<(VectorTile, super::worker::TileOrigin)> {
        use super::worker::TileOrigin;
        if !region.keys.contains(&key) {
            return Err(VectorError::Invalid("outside region"));
        }
        // Changing demand cancels the prior request's rate-gate continuation.
        if self.generation_check.request_key != Some(key) {
            self.generation_check.request_key = None;
        }
        if self.latest_check.request_key != Some(key) {
            self.latest_check.request_key = None;
        }
        if self.generation.is_none() && !self.rediscover {
            self.generation = self.disk.metadata()?;
        }
        if self.generation.is_none() {
            if self.offline {
                return Err(VectorError::Invalid("no cached generation"));
            }
            let r = self
                .request(None, Request { url: LATEST.into(), metadata: true, etag: None, modified: None })?;
            if r.status != 200 {
                return Err(VectorError::Http(format!("metadata HTTP {}", r.status)));
            }
            let g = Generation::parse(&r.body)?;
            if !policy(&r, self.clock.now()).no_store {
                self.disk.save_metadata(&g)?;
            }
            self.generation = Some(g);
            self.rediscover = false;
            self.latest_check.record(key, &r, self.clock.now());
        }
        let g = self.generation.clone().unwrap();
        let cached = self.disk.read(&g, key)?;
        let now = self.clock.now();
        if self.offline && cached.as_ref().is_some_and(|s| s.header.policy.must_validate) {
            return Err(VectorError::Invalid("cached tile requires online validation"));
        }
        if let Some(s) = &cached
            && (self.offline
                || (!s.header.policy.must_validate
                    && now < s.header.policy.fresh_until
                    && now >= s.header.validated))
        {
            let mut tile = decode_tile(key, &g.fingerprint, &s.body)?;
            if !self.offline {
                tile.reusable_until = Some(s.header.policy.fresh_until);
            }
            return Ok((tile, TileOrigin::Cache { validated: s.header.validated }));
        }
        if self.offline {
            return Err(VectorError::Invalid("offline cache miss"));
        }
        // Old version URLs may silently fall back to latest. Share metadata validation across
        // misses until its HTTP freshness expires, capped at one hour. Cache hits remain usable.
        if self.generation_check.due(key, now) {
            let r = self.request(
                None,
                Request { url: g.metadata_url().into(), metadata: true, etag: None, modified: None },
            )?;
            if r.status != 200 || Generation::parse(&r.body)? != g {
                return Err(VectorError::SourceGenerationChanged);
            }
            self.generation_check.record(key, &r, self.clock.now());
        }
        if self.latest_check.due(key, now) {
            let r = self
                .request(None, Request { url: LATEST.into(), metadata: true, etag: None, modified: None })?;
            if r.status != 200 || Generation::parse(&r.body)? != g {
                return Err(VectorError::SourceGenerationChanged);
            }
            self.latest_check.record(key, &r, self.clock.now());
        }
        let response = self.request(
            Some(key),
            Request {
                url: g.tile_url(key),
                metadata: false,
                etag: cached.as_ref().and_then(|s| s.header.etag.clone()),
                modified: cached.as_ref().and_then(|s| s.header.modified.clone()),
            },
        );
        if !matches!(response, Err(VectorError::Deferred(_))) {
            self.generation_check.request_key = None;
            self.latest_check.request_key = None;
        }
        let r = response?;
        let now = self.clock.now();
        let p = policy(&r, now);
        let stored = if r.status == 304 {
            let mut s = cached.ok_or(VectorError::Invalid("304 without cache"))?;
            s.header.validated = now;
            if r.control.is_some() {
                s.header.policy = p;
            } else {
                s.header.policy.fresh_until = now;
            }
            if r.etag.is_some() {
                s.header.etag = r.etag;
            }
            if r.modified.is_some() {
                s.header.modified = r.modified;
            }
            s
        } else if r.status == 200 {
            Stored {
                header: Header {
                    schema: 1,
                    key,
                    generation: g.clone(),
                    hash: hash(&r.body),
                    received: now,
                    validated: now,
                    etag: r.etag,
                    modified: r.modified,
                    policy: p,
                },
                body: r.body,
            }
        } else {
            return Err(VectorError::Http(format!("tile HTTP {}", r.status)));
        };
        let mut tile = decode_tile(key, &g.fingerprint, &stored.body)?;
        tile.reusable_until =
            Some(if stored.header.policy.must_validate { now } else { stored.header.policy.fresh_until });
        self.disk.write(&stored)?;
        Ok((
            tile,
            if stored.header.policy.no_store { TileOrigin::NetworkNoStore } else { TileOrigin::Network },
        ))
    }
}
#[cfg(test)]
mod tests;
