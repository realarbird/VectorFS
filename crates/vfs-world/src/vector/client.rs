use super::{
    cache::{Disk, Header, Policy, Stored, valid_validator},
    *,
};
use std::{
    io::Read,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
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
pub(super) struct Http(ureq::Agent);
impl Http {
    pub fn new() -> Self {
        Self(
            ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(15)))
                .max_redirects(0)
                .http_status_as_error(false)
                .user_agent(UA)
                .build()
                .into(),
        )
    }
}
impl Transport for Http {
    fn get(&mut self, r: &Request) -> Result<Response> {
        if !approved_url(&r.url) {
            return Err(VectorError::Invalid("unapproved request URL"));
        }
        let mut req = self.0.get(&r.url).header(
            "accept",
            if r.metadata { "application/json" } else { "application/vnd.mapbox-vector-tile" },
        );
        if let Some(v) = r.etag.as_deref().filter(|v| valid_validator(v)) {
            req = req.header("if-none-match", v);
        }
        if let Some(v) = r.modified.as_deref().filter(|v| valid_validator(v)) {
            req = req.header("if-modified-since", v);
        }
        let mut response = req.call().map_err(|e| VectorError::Http(e.to_string()))?;
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .filter(|v| valid_validator(v))
                .map(str::to_owned)
        };
        let status = response.status().as_u16();
        let wire_bytes = if response.headers().contains_key("transfer-encoding") {
            None
        } else {
            header("content-length").and_then(|v| v.parse().ok())
        };
        let etag = header("etag");
        let modified = header("last-modified");
        let control = header("cache-control");
        let retry_after = header("retry-after");
        let age = header("age").and_then(|v| v.parse().ok()).unwrap_or(0);
        let input = if r.metadata { MAX_METADATA_BYTES } else { MAX_INPUT_BYTES };
        let output = if r.metadata { MAX_METADATA_BYTES as usize } else { MAX_PBF_BYTES };
        if wire_bytes.is_some_and(|n| n > input) {
            return Err(VectorError::Limit("HTTP input"));
        }
        let reader = response.body_mut().with_config().limit(input).reader();
        let body = expanded_read(reader, output)?;
        Ok(Response { status, body, wire_bytes, etag, modified, control, retry_after, age })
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
    if parts.len() != 4 || parts[1] != "14" {
        return false;
    }
    let x = parts[2].parse::<u32>();
    let y = parts[3].strip_suffix(".pbf").and_then(|s| s.parse::<u32>().ok());
    matches!((x,y),(Ok(x),Some(y)) if x<(1<<14) && y<(1<<14))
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
pub(super) struct Client {
    pub disk: Disk,
    transport: Box<dyn Transport>,
    clock: Box<dyn Clock>,
    pub generation: Option<Generation>,
    gate: Arc<Mutex<Gate>>,
    checked: u64,
    checked_key: Option<TileKey>,
    latest_checked: u64,
    offline: bool,
    rediscover: bool,
}
impl Client {
    pub fn new(disk: Disk, offline: bool) -> Self {
        Self {
            disk,
            transport: Box::new(Http::new()),
            clock: Box::new(WallClock),
            generation: None,
            gate: gate(),
            checked: 0,
            checked_key: None,
            latest_checked: 0,
            offline,
            rediscover: false,
        }
    }
    pub fn refresh_source(&mut self) {
        self.generation = None;
        self.rediscover = true;
        self.checked = 0;
        self.checked_key = None;
        self.latest_checked = 0;
    }
    fn request(&mut self, region: &VectorRegion, key: Option<TileKey>, r: Request) -> Result<Response> {
        let now = self.clock.now();
        self.gate.lock().unwrap().start(now)?;
        let _permit = Permit(Arc::clone(&self.gate));
        let input = if r.metadata { MAX_METADATA_BYTES } else { MAX_INPUT_BYTES };
        let ticket = self.disk.reserve(region, key, input)?;
        let response = self.transport.get(&r)?;
        // Only a successfully framed body with verified Content-Length earns a smaller charge;
        // unknown/chunked framing and failed attempts retain the full reserved ceiling.
        if let Some(n) = response.wire_bytes.filter(|n| *n <= input) {
            self.disk.settle(region, ticket, n)?;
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
        if self.generation.is_none() && !self.rediscover {
            self.generation = self.disk.metadata()?;
        }
        if self.generation.is_none() {
            if self.offline {
                return Err(VectorError::Invalid("no cached generation"));
            }
            let r = self.request(
                region,
                None,
                Request { url: LATEST.into(), metadata: true, etag: None, modified: None },
            )?;
            if r.status != 200 {
                return Err(VectorError::Http(format!("metadata HTTP {}", r.status)));
            }
            let g = Generation::parse(&r.body)?;
            if !policy(&r, self.clock.now()).no_store {
                self.disk.save_metadata(&g)?;
            }
            self.generation = Some(g);
            self.rediscover = false;
            self.latest_checked = self.clock.now();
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
        // Old version URLs may silently fall back to latest. Revalidate the generation's own
        // TileJSON before every miss/validation batch, at most hourly; cached old tiles remain usable.
        if self.checked_key != Some(key) || self.checked == 0 || now.saturating_sub(self.checked) >= 3_600_000
        {
            let r = self.request(
                region,
                None,
                Request { url: g.metadata_url().into(), metadata: true, etag: None, modified: None },
            )?;
            if r.status != 200 || Generation::parse(&r.body)? != g {
                return Err(VectorError::SourceGenerationChanged);
            }
            self.checked = now;
            self.checked_key = Some(key);
        }
        if now.saturating_sub(self.latest_checked) >= 3_600_000 {
            let r = self.request(
                region,
                None,
                Request { url: LATEST.into(), metadata: true, etag: None, modified: None },
            )?;
            if r.status != 200 || Generation::parse(&r.body)? != g {
                return Err(VectorError::SourceGenerationChanged);
            }
            self.latest_checked = now;
        }
        let r = self.request(
            region,
            Some(key),
            Request {
                url: g.tile_url(key),
                metadata: false,
                etag: cached.as_ref().and_then(|s| s.header.etag.clone()),
                modified: cached.as_ref().and_then(|s| s.header.modified.clone()),
            },
        )?;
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
