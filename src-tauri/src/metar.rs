//! Native METAR client: fixed AWC endpoint, five minute cache, persisted stale fallback.

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::Mutex;

const UPSTREAM: &str = "https://aviationweather.gov/api/data/metar";
const FRESH_MS: i64 = 5 * 60_000;
const STALE_MS: i64 = 6 * 3_600_000;
const FAILURE_BACKOFF_MS: i64 = 30_000;
const MAX_BODY_BYTES: usize = 64 * 1024;
const MAX_RAW_LENGTH: usize = 2048;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Metar {
    raw: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observed_at: Option<String>,
    fetched_at: String,
    stale: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    report: Metar,
    fetched_ms: i64,
}

#[derive(Default)]
struct Entry {
    stored: Option<Stored>,
    retry_at_ms: i64,
    last_error: Option<String>,
    loaded: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AwcRecord {
    icao_id: Option<String>,
    raw_ob: Option<String>,
    obs_time: Option<i64>,
    report_time: Option<String>,
}

pub struct MetarCache {
    client: reqwest::Client,
    directory: PathBuf,
    entries: Mutex<HashMap<String, Entry>>,
}

pub fn valid_station(station: &str) -> bool {
    let bytes = station.as_bytes();
    bytes.len() == 4
        && bytes[0].is_ascii_uppercase()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

fn parse_records(body: &[u8], station: &str, now_ms: i64) -> Result<Option<Metar>, String> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    let records: Vec<AwcRecord> = serde_json::from_slice(body)
        .map_err(|_| "Weather service returned malformed data".to_string())?;
    let Some(record) = records
        .into_iter()
        .find(|record| record.icao_id.as_deref() == Some(station))
    else {
        return Ok(None);
    };
    let raw = record.raw_ob.unwrap_or_default();
    let printable = raw.bytes().all(|byte| (0x20..=0x7e).contains(&byte));
    if raw.is_empty()
        || raw.len() > MAX_RAW_LENGTH
        || !printable
        || !raw.split(' ').any(|token| token == station)
    {
        return Err("Weather service returned malformed data".to_string());
    }
    let timestamp = |value: DateTime<Utc>| value.to_rfc3339_opts(SecondsFormat::Millis, true);
    let observed_at = record
        .obs_time
        .and_then(|seconds| DateTime::from_timestamp(seconds, 0))
        .or_else(|| {
            record
                .report_time
                .as_deref()
                .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
                .map(|parsed| parsed.with_timezone(&Utc))
        })
        .map(timestamp);
    Ok(Some(Metar {
        raw,
        observed_at,
        fetched_at: DateTime::from_timestamp_millis(now_ms)
            .map(timestamp)
            .unwrap_or_default(),
        stale: false,
    }))
}

impl MetarCache {
    pub fn new(directory: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(&directory)?;
        let client = reqwest::Client::builder()
            .user_agent("VectorFS/0.1 desktop")
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            client,
            directory,
            entries: Mutex::new(HashMap::new()),
        })
    }

    fn path(&self, station: &str) -> PathBuf {
        self.directory.join(format!("{station}.json"))
    }

    async fn download(&self, station: &str, now_ms: i64) -> Result<Option<Metar>, String> {
        let mut response = self
            .client
            .get(UPSTREAM)
            .query(&[("ids", station), ("format", "json")])
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| "Weather service unreachable".to_string())?;
        let status = response.status();
        if status == reqwest::StatusCode::NO_CONTENT {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(format!("Weather service responded {}", status.as_u16()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "Weather service unreachable".to_string())?
        {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_BODY_BYTES {
                return Err("Weather service response too large".to_string());
            }
        }
        parse_records(&body, station, now_ms)
    }

    async fn persist(&self, station: &str, stored: &Stored) {
        let Ok(text) = serde_json::to_vec(stored) else {
            return;
        };
        let path = self.path(station);
        let temporary = path.with_extension("tmp");
        if tokio::fs::write(&temporary, text).await.is_ok() {
            let _ = tokio::fs::rename(&temporary, &path).await;
        }
    }

    async fn lookup(&self, station: &str) -> Result<Metar, String> {
        let now_ms = Utc::now().timestamp_millis();
        let mut entries = self.entries.lock().await;
        let entry = entries.entry(station.to_string()).or_default();
        if !entry.loaded {
            entry.loaded = true;
            entry.stored = tokio::fs::read(self.path(station))
                .await
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        }
        let age = entry.stored.as_ref().map(|stored| now_ms - stored.fetched_ms);
        if let (Some(stored), Some(age)) = (&entry.stored, age) {
            if (0..FRESH_MS).contains(&age) {
                return Ok(stored.report.clone());
            }
        }
        let fallback = || {
            entry
                .stored
                .as_ref()
                .filter(|_| age.is_some_and(|age| age < STALE_MS))
                .map(|stored| Metar {
                    stale: true,
                    ..stored.report.clone()
                })
        };
        if now_ms < entry.retry_at_ms {
            if let Some(report) = fallback() {
                return Ok(report);
            }
            if let Some(error) = &entry.last_error {
                return Err(error.clone());
            }
        }
        let outcome = self.download(station, now_ms).await.and_then(|report| {
            report.ok_or_else(|| format!("No current METAR for {station}"))
        });
        match outcome {
            Ok(report) => {
                let stored = Stored {
                    report: report.clone(),
                    fetched_ms: now_ms,
                };
                self.persist(station, &stored).await;
                entry.stored = Some(stored);
                entry.retry_at_ms = 0;
                entry.last_error = None;
                Ok(report)
            }
            Err(message) => {
                let report = fallback();
                entry.retry_at_ms = now_ms + FAILURE_BACKOFF_MS;
                entry.last_error = Some(message.clone());
                report.ok_or(message)
            }
        }
    }

    pub async fn clear(&self) -> Result<(), String> {
        self.entries.lock().await.clear();
        match tokio::fs::remove_dir_all(&self.directory).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        tokio::fs::create_dir_all(&self.directory)
            .await
            .map_err(|error| error.to_string())
    }
}

#[tauri::command]
pub async fn fetch_metar(
    station: String,
    cache: tauri::State<'_, MetarCache>,
) -> Result<Metar, String> {
    if !valid_station(&station) {
        return Err("Station must be a four character ICAO identifier".to_string());
    }
    cache.lookup(&station).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_stations() {
        assert!(valid_station("KBOS"));
        assert!(valid_station("K1V4"));
        assert!(!valid_station("kbos"));
        assert!(!valid_station("1BOS"));
        assert!(!valid_station("KBO"));
        assert!(!valid_station("KBOS&x"));
        assert!(!valid_station("../x"));
    }

    #[test]
    fn parses_matching_record() {
        let body = br#"[{"icaoId":"KBOS","rawOb":"METAR KBOS 011654Z 27010KT","obsTime":1793552040}]"#;
        let report = parse_records(body, "KBOS", 1_793_552_100_000).unwrap().unwrap();
        assert_eq!(report.raw, "METAR KBOS 011654Z 27010KT");
        assert!(report.observed_at.is_some());
        assert!(!report.stale);
    }

    #[test]
    fn rejects_mismatch_and_malformed() {
        assert!(parse_records(b"", "KBOS", 0).unwrap().is_none());
        assert!(parse_records(br#"[{"icaoId":"KJFK","rawOb":"KJFK 011654Z"}]"#, "KBOS", 0)
            .unwrap()
            .is_none());
        assert!(parse_records(b"{}", "KBOS", 0).is_err());
        assert!(parse_records(br#"[{"icaoId":"KBOS","rawOb":"other"}]"#, "KBOS", 0).is_err());
    }

    #[test]
    fn falls_back_to_rfc3339_report_time() {
        let body = br#"[{"icaoId":"KJAC","rawOb":"KJAC 011653Z 21008KT 10SM CLR","reportTime":"2026-11-01T16:53:00Z"}]"#;
        let report = parse_records(body, "KJAC", 1_793_552_100_000).unwrap().unwrap();
        assert_eq!(report.observed_at.as_deref(), Some("2026-11-01T16:53:00.000Z"));
    }
}
