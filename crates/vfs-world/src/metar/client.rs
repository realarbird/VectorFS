//! Blocking, bounded AWC requests with a five-minute cache and six-hour stale fallback.
use super::{MetarError, MetarObservation, iso, parse_metar};
use crate::stream::Backoff;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use vfs_core::types::Weather;

const UPSTREAM: &str = "https://aviationweather.gov/api/data/metar";
const FRESH_MS: i64 = 5 * 60_000;
const STALE_MS: i64 = 6 * 3_600_000;
const MAX_BODY_BYTES: u64 = 64 * 1024;
const MAX_RAW_LENGTH: usize = 2048;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const USER_AGENT: &str = concat!("VectorFS/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetarReport {
    pub raw: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<String>,
    pub fetched_at: String,
    pub stale: bool,
}
impl MetarReport {
    /// Derives current simulation input from this raw report. A cache hit retains the original
    /// fetch timestamp; it never disguises an old observation as a fresh download.
    pub fn observation(
        &self,
        base: Weather,
        now_ms: i64,
        station_elevation_msl: f64,
    ) -> Result<MetarObservation, MetarError> {
        let mut result = parse_metar(&self.raw, base, now_ms, station_elevation_msl)?;
        if let Some(stamp) = &self.observed_at {
            let observed = DateTime::parse_from_rfc3339(stamp)
                .map_err(|_| MetarError::Observation("invalid upstream observation timestamp"))?;
            result.observed_at = observed.to_utc().to_rfc3339_opts(SecondsFormat::Millis, true);
            result.stale = now_ms.saturating_sub(observed.timestamp_millis()) > 90 * 60_000;
        }
        result.fetched_at.clone_from(&self.fetched_at);
        result.stale |= self.stale;
        Ok(result)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AwcRecord {
    icao_id: Option<String>,
    raw_ob: Option<String>,
    obs_time: Option<i64>,
    report_time: Option<String>,
}

pub fn valid_station(station: &str) -> bool {
    let bytes = station.as_bytes();
    bytes.len() == 4
        && bytes[0].is_ascii_uppercase()
        && bytes.iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}
fn valid_raw(raw: &str, station: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= MAX_RAW_LENGTH
        && raw.bytes().all(|b| (0x20..=0x7e).contains(&b))
        && raw.split(' ').any(|token| token == station)
}

fn parse_records(body: &[u8], station: &str, now_ms: i64) -> Result<Option<MetarReport>, MetarError> {
    if body.len() as u64 > MAX_BODY_BYTES {
        return Err(MetarError::Unavailable("response exceeds 64 KiB".into()));
    }
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    let records: Vec<AwcRecord> = serde_json::from_slice(body)?;
    let Some(record) = records.into_iter().find(|record| record.icao_id.as_deref() == Some(station)) else {
        return Ok(None);
    };
    let raw = record.raw_ob.unwrap_or_default();
    if !valid_raw(&raw, station) {
        return Err(MetarError::Unavailable("malformed or mismatched station report".into()));
    }
    let observed_at = record
        .obs_time
        .and_then(|seconds| DateTime::<Utc>::from_timestamp(seconds, 0))
        .or_else(|| {
            record
                .report_time
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.to_utc())
        })
        .map(|date| date.to_rfc3339_opts(SecondsFormat::Millis, true));
    Ok(Some(MetarReport { raw, observed_at, fetched_at: iso(now_ms)?, stale: false }))
}

fn download(agent: &ureq::Agent, station: &str, now_ms: i64) -> Result<Option<MetarReport>, MetarError> {
    // Only a validated station and the fixed format leave the process. No location, user identity,
    // paths, simulator state or credentials are included; redirects are disabled on the agent.
    let mut response = agent
        .get(UPSTREAM)
        .query("ids", station)
        .query("format", "json")
        .header("accept", "application/json")
        .call()
        .map_err(|error| MetarError::Unavailable(error.to_string()))?;
    if response.status().as_u16() == 204 {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(MetarError::Unavailable(format!("HTTP {}", response.status().as_u16())));
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_BODY_BYTES)
        .read_to_vec()
        .map_err(|error| MetarError::Unavailable(error.to_string()))?;
    parse_records(&body, station, now_ms)
}

#[derive(Serialize, Deserialize)]
struct Stored {
    report: MetarReport,
    fetched_ms: i64,
}
#[derive(Default)]
struct Entry {
    stored: Option<Stored>,
    last_error: Option<String>,
    loaded: bool,
}

/// Make calls from an IO worker, never from the fixed-step simulation thread. Requests are
/// serialized through `&mut self`, so concurrent callers cannot issue duplicate station requests.
pub struct MetarCache {
    agent: ureq::Agent,
    directory: PathBuf,
    entries: HashMap<String, Entry>,
    backoff: Backoff<String>,
}
impl MetarCache {
    pub fn new(directory: impl Into<PathBuf>) -> Result<Self, MetarError> {
        let directory = directory.into();
        std::fs::create_dir_all(&directory)?;
        let agent = ureq::Agent::config_builder()
            .tls_config(crate::tls_config())
            .timeout_global(Some(REQUEST_TIMEOUT))
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build()
            .into();
        Ok(Self { agent, directory, entries: HashMap::new(), backoff: Backoff::default() })
    }
    /// Fetches the current raw report or returns a bounded, explicitly marked stale fallback.
    /// The caller supplies its UTC clock, matching simulation and deterministic replay UI clocks.
    pub fn lookup(&mut self, station: &str, now_ms: i64) -> Result<MetarReport, MetarError> {
        self.lookup_with(station, now_ms, Instant::now(), download)
    }
    fn lookup_with(
        &mut self,
        station: &str,
        now_ms: i64,
        now: Instant,
        get: impl FnOnce(&ureq::Agent, &str, i64) -> Result<Option<MetarReport>, MetarError>,
    ) -> Result<MetarReport, MetarError> {
        if !valid_station(station) {
            return Err(MetarError::InvalidStation);
        }
        let path = self.directory.join(format!("{station}.json"));
        let entry = self.entries.entry(station.to_owned()).or_default();
        if !entry.loaded {
            entry.loaded = true;
            // Treat corrupt/unrelated cache entries as absent, retaining strict station matching.
            entry.stored = std::fs::read(&path)
                .ok()
                .filter(|b| b.len() as u64 <= MAX_BODY_BYTES)
                .and_then(|bytes| serde_json::from_slice::<Stored>(&bytes).ok())
                .filter(|stored| {
                    valid_raw(&stored.report.raw, station)
                        && iso(stored.fetched_ms).is_ok_and(|s| s == stored.report.fetched_at)
                        && stored
                            .report
                            .observed_at
                            .as_ref()
                            .is_none_or(|s| DateTime::parse_from_rfc3339(s).is_ok())
                });
        }
        let age = entry.stored.as_ref().map(|stored| now_ms.saturating_sub(stored.fetched_ms));
        if let Some(stored) = &entry.stored
            && age.is_some_and(|age| (0..FRESH_MS).contains(&age))
        {
            return Ok(stored.report.clone());
        }
        let fallback = entry
            .stored
            .as_ref()
            .filter(|_| age.is_some_and(|age| (0..STALE_MS).contains(&age)))
            .map(|stored| MetarReport { stale: true, ..stored.report.clone() });
        if !self.backoff.may_ask_at(station.to_owned(), now) {
            return fallback.ok_or_else(|| {
                MetarError::Unavailable(entry.last_error.clone().unwrap_or_else(|| "retry backed off".into()))
            });
        }
        let request_started = Instant::now();
        match get(&self.agent, station, now_ms)
            .and_then(|r| r.ok_or_else(|| MetarError::Unavailable(format!("no current METAR for {station}"))))
        {
            Ok(report) => {
                let stored = Stored { report: report.clone(), fetched_ms: now_ms };
                if let Err(error) = persist(&path, &stored) {
                    log::warn!("METAR cache write failed: {error}");
                }
                entry.stored = Some(stored);
                entry.last_error = None;
                self.backoff.succeeded(station.to_owned());
                Ok(report)
            }
            Err(error) => {
                entry.last_error = Some(error.to_string());
                self.backoff.failed_at(station.to_owned(), now + request_started.elapsed());
                fallback.ok_or(error)
            }
        }
    }
    pub fn clear(&mut self) -> Result<(), MetarError> {
        self.entries.clear();
        self.backoff = Backoff::default();
        // Remove only this client's station cache files, leaving unrelated files untouched.
        for file in std::fs::read_dir(&self.directory)? {
            let file = file?;
            let path = file.path();
            if file.file_type()?.is_file()
                && path.extension().is_some_and(|e| e == "json" || e == "partial")
                && path.file_stem().and_then(|s| s.to_str()).is_some_and(valid_station)
            {
                std::fs::remove_file(path)?;
            }
        }
        Ok(())
    }
}
fn persist(path: &Path, stored: &Stored) -> Result<(), MetarError> {
    let partial = path.with_extension("partial");
    std::fs::write(&partial, serde_json::to_vec(stored)?)?;
    std::fs::rename(partial, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    const BODY: &[u8] = br#"[{"icaoId":"KBOS","rawOb":"METAR KBOS 011654Z 27012KT 10SM FEW040 14/04 A3002","obsTime":1793552040}]"#;
    const NOW: i64 = 1_793_552_100_000;

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let nanos =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!(
                "vectorfs-metar-{}-{nanos}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn original_native_station_and_upstream_cases() {
        for good in ["KBOS", "EGLL", "K1V4"] {
            assert!(valid_station(good));
        }
        for bad in ["", "kbos", "1BOS", "KBO", "KBOS&x", "../x", "KBOSX", "KB-S"] {
            assert!(!valid_station(bad));
        }
        let report = parse_records(BODY, "KBOS", NOW).unwrap().unwrap();
        assert_eq!(report.raw, "METAR KBOS 011654Z 27012KT 10SM FEW040 14/04 A3002");
        assert_eq!(report.observed_at.as_deref(), Some("2026-11-01T16:54:00.000Z"));
        assert!(!report.stale);
        assert_eq!(report.fetched_at, iso(NOW).unwrap());
        assert!(parse_records(b"", "KBOS", 0).unwrap().is_none());
        assert!(parse_records(b"   ", "KBOS", 0).unwrap().is_none());
        assert!(
            parse_records(br#"[{"icaoId":"KJFK","rawOb":"KJFK 011654Z"}]"#, "KBOS", 0).unwrap().is_none()
        );
        assert!(parse_records(b"{}", "KBOS", 0).is_err());
        assert!(parse_records(br#"[{"icaoId":"KBOS","rawOb":"other"}]"#, "KBOS", 0).is_err());
        let body = br#"[{"icaoId":"KJAC","rawOb":"KJAC 011653Z 21008KT 10SM CLR","reportTime":"2026-11-01T16:53:00Z"}]"#;
        let report = parse_records(body, "KJAC", NOW).unwrap().unwrap();
        assert_eq!(report.observed_at.as_deref(), Some("2026-11-01T16:53:00.000Z"));
    }

    #[test]
    fn upstream_rejects_controls_oversized_and_mismatched_reports() {
        for raw in [
            "METAR KJFK 011654Z 27012KT".into(),
            "KBOS 011654Z \u{7}".into(),
            format!("KBOS {}", "A".repeat(2050)),
        ] {
            let body = serde_json::to_vec(&serde_json::json!([{"icaoId":"KBOS", "rawOb":raw}])).unwrap();
            assert!(parse_records(&body, "KBOS", 0).is_err());
        }
        assert!(parse_records(&vec![b' '; MAX_BODY_BYTES as usize + 1], "KBOS", 0).is_err());
        let dir = Scratch::new();
        let mut cache = MetarCache::new(&dir.0).unwrap();
        assert!(matches!(
            cache.lookup_with("KBOS&x=1", NOW, Instant::now(), |_, _, _| panic!(
                "invalid station reached transport"
            )),
            Err(MetarError::InvalidStation)
        ));
    }

    #[test]
    fn fresh_cache_stale_fallback_backoff_and_success_reset_are_offline() {
        let dir = Scratch::new();
        let mut cache = MetarCache::new(&dir.0).unwrap();
        let start = Instant::now();
        let first = cache
            .lookup_with("KBOS", NOW, start, |_, station, now| parse_records(BODY, station, now))
            .unwrap();
        let fresh = cache
            .lookup_with("KBOS", NOW + 30_000, start + Duration::from_secs(30), |_, _, _| {
                panic!("fresh cache fetched again")
            })
            .unwrap();
        assert_eq!(fresh, first);
        let expired_ms = NOW + FRESH_MS + 1;
        let expired = start + Duration::from_millis((FRESH_MS + 1) as u64);
        let stale = cache
            .lookup_with("KBOS", expired_ms, expired, |_, _, _| {
                Err(MetarError::Unavailable("offline fixture failure".into()))
            })
            .unwrap();
        assert!(stale.stale);
        assert_eq!(stale.fetched_at, first.fetched_at);
        let backed_off = cache
            .lookup_with("KBOS", expired_ms + 1000, expired + Duration::from_secs(1), |_, _, _| {
                panic!("backoff reached transport")
            })
            .unwrap();
        assert_eq!(backed_off, stale);
        // Existing stream::Backoff schedules its first retry after four seconds.
        let refreshed = cache
            .lookup_with("KBOS", expired_ms + 5000, expired + Duration::from_secs(5), |_, station, now| {
                parse_records(BODY, station, now)
            })
            .unwrap();
        assert!(!refreshed.stale);
        assert_ne!(refreshed.fetched_at, first.fetched_at);
        assert!(cache.backoff.may_ask_at("KBOS".into(), expired + Duration::from_secs(5)));
        assert!(!cache.backoff.gave_up("KBOS".into()));
        let too_old = cache.lookup_with(
            "KBOS",
            expired_ms + 5000 + STALE_MS,
            expired + Duration::from_secs(6 * 3600 + 5),
            |_, _, _| Ok(None),
        );
        assert!(too_old.is_err(), "six-hour-old fallback must not be used");
    }

    #[test]
    fn persisted_cache_survives_restart_and_clear_preserves_unrelated_files() {
        let dir = Scratch::new();
        let start = Instant::now();
        let mut cache = MetarCache::new(&dir.0).unwrap();
        let first = cache
            .lookup_with("KBOS", NOW, start, |_, station, now| parse_records(BODY, station, now))
            .unwrap();
        let mut restarted = MetarCache::new(&dir.0).unwrap();
        let second = restarted
            .lookup_with("KBOS", NOW + 1000, start + Duration::from_secs(1), |_, _, _| {
                panic!("persisted fresh cache fetched again")
            })
            .unwrap();
        assert_eq!(first, second);
        std::fs::write(dir.0.join("keep.txt"), "unrelated").unwrap();
        restarted.clear().unwrap();
        assert!(!dir.0.join("KBOS.json").exists());
        assert!(dir.0.join("keep.txt").exists());
        assert!(
            restarted
                .lookup_with("KBOS", NOW + 2000, start + Duration::from_secs(2), |_, _, _| Ok(None))
                .is_err()
        );
    }

    #[test]
    fn corrupt_disk_cache_is_ignored_and_old_observation_keeps_its_age() {
        let dir = Scratch::new();
        std::fs::write(dir.0.join("KBOS.json"), "not JSON").unwrap();
        let mut cache = MetarCache::new(&dir.0).unwrap();
        let report = cache
            .lookup_with("KBOS", NOW, Instant::now(), |_, station, now| parse_records(BODY, station, now))
            .unwrap();
        let current = report.observation(Weather::default(), NOW, 0.0).unwrap();
        assert!(!current.stale);
        let old = report.observation(Weather::default(), NOW + 2 * 3_600_000, 0.0).unwrap();
        assert!(old.stale);
        assert_eq!(old.fetched_at, report.fetched_at);
        assert_eq!(old.observed_at, report.observed_at.unwrap());
    }
}
