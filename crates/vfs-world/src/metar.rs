//! Source-compatible METAR decoding and a keyless AWC client.
//!
//! `MetarObservation::weather` is the existing simulation input. Dewpoint (degrees C, as in the
//! source decoder) and individual AGL cloud layers remain observation metadata; no sim contract
//! or atmospheric model is changed. The client is blocking and belongs on an IO worker.

mod client;
pub use client::{MetarCache, MetarReport, valid_station};
/// The METAR reports' folder under the cache root.
pub const CACHE_DIR: &str = "metar";

use chrono::{DateTime, Datelike, SecondsFormat, TimeDelta, TimeZone, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use thiserror::Error;
use vfs_core::{
    math::{clamp, max, min},
    types::Weather,
};

#[derive(Debug, Error)]
pub enum MetarError {
    #[error("station must be a four-character uppercase ICAO identifier")]
    InvalidStation,
    #[error("invalid METAR observation: {0}")]
    Observation(&'static str),
    #[error("METAR service unavailable: {0}")]
    Unavailable(String),
    /// The service answered, and has no report for this station.
    #[error("no current METAR for {0}")]
    NoReport(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudLayer {
    /// METAR amount code: FEW, SCT, BKN, OVC or VV.
    pub amount: String,
    pub coverage: f64,
    /// Metres above the reporting station, matching the source's cloud-base conversion.
    pub base_agl: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetarObservation {
    pub station: String,
    pub raw: String,
    pub observed_at: String,
    pub fetched_at: String,
    pub stale: bool,
    pub weather: Weather,
    /// Degrees Celsius; retained verbatim for parity with the web build's `metar.ts` (tag `web-final`).
    pub dewpoint: Option<f64>,
    pub cloud_layers: Vec<CloudLayer>,
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("constant METAR pattern")
}
static STATION: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|\s)([A-Z][A-Z0-9]{3})\s+[0-9]{6}Z"));
static STAMP: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b([0-9]{2})([0-9]{2})([0-9]{2})Z\b"));
static WIND: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\b([0-9]{3}|VRB)([0-9]{2,3})(?:G([0-9]{2,3}))?(KT|MPS)\b"));
static QNH: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bQ([0-9]{4})\b"));
static ALTIMETER: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bA([0-9]{4})\b"));
// The trailing word boundary deliberately retains the source's treatment of a missing dewpoint.
static TEMPERATURE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(M?[0-9]{2})/(M?[0-9]{2}|//)\b"));
static MILES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(?:([0-9]+)\s+)?(P?[0-9]+(?:/[0-9]+)?)SM\b"));
static METRES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s([0-9]{4})\s"));
static CLOUDS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(FEW|SCT|BKN|OVC|VV)([0-9]{3})\b"));

/// The same with a kind of cloud after them.
static CLOUDS_AND_KINDS: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\b(FEW|SCT|BKN|OVC|VV)([0-9]{3})(?:CB|TCU)?\b"));

/// What a report's forecast or its remarks start with.
static AFTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(TEMPO|BECMG|INTER|NOSIG|RMK)\b"));

fn number(text: &str) -> f64 {
    text.parse().expect("numeric METAR capture")
}
fn celsius(text: &str) -> f64 {
    number(&text.replace('M', "-"))
}
pub(super) fn iso(timestamp_ms: i64) -> Result<String, MetarError> {
    let date = DateTime::<Utc>::from_timestamp_millis(timestamp_ms)
        .ok_or(MetarError::Observation("timestamp outside the supported range"))?;
    Ok(date.to_rfc3339_opts(SecondsFormat::Millis, true))
}

fn observation_in_month(
    year: i32,
    month: u32,
    day: i64,
    hour: i64,
    minute: i64,
) -> Result<DateTime<Utc>, MetarError> {
    // Date.UTC normalizes day/hour/minute overflow; keep that source behavior for the pure parser.
    Utc.with_ymd_and_hms(year, month, 1, 0, 0, 0)
        .single()
        .and_then(|start| start.checked_add_signed(TimeDelta::days(day - 1)))
        .and_then(|date| date.checked_add_signed(TimeDelta::hours(hour)))
        .and_then(|date| date.checked_add_signed(TimeDelta::minutes(minute)))
        .ok_or(MetarError::Observation("observation time outside the supported range"))
}

/// Temperature-only form of the existing ISA layer calculation. Keeping IO crates independent of
/// `vfs-sim` avoids introducing a world-to-sim dependency. Source fixtures check every layer.
fn isa_temperature(altitude_msl: f64) -> f64 {
    const RE: f64 = 6_356_766.0;
    const BASES: [f64; 8] = [0.0, 11000.0, 20000.0, 32000.0, 47000.0, 51000.0, 71000.0, 84852.0];
    const LAPSES: [f64; 7] = [-0.0065, 0.0, 0.001, 0.0028, 0.0, -0.0028, -0.002];
    let geometric = clamp(altitude_msl, -1000.0, 86000.0);
    let h = (RE * geometric) / (RE + geometric);
    let mut t = 288.15;
    for i in 0..LAPSES.len() {
        t += LAPSES[i] * (min(h, BASES[i + 1]) - BASES[i]);
        if h <= BASES[i + 1] {
            break;
        }
    }
    t
}

/// The cloud groups `groups` finds in a report's text, in capitals, as they come.
fn clouds_in(groups: &Regex, text: &str) -> Vec<CloudLayer> {
    let read = groups.captures_iter(text).map(|cloud| {
        let coverage = match &cloud[1] {
            "FEW" => 0.2,
            "SCT" => 0.45,
            "BKN" => 0.75,
            _ => 1.0,
        };
        CloudLayer { amount: cloud[1].to_owned(), coverage, base_agl: number(&cloud[2]) * 100.0 * 0.3048 }
    });
    read.collect()
}

/// The part of a report that says what's there now, without the forecast and remarks after it.
pub(crate) fn observed(text: &str) -> &str {
    AFTER.find(text).map_or(text, |after| &text[..after.start()])
}

/// The clouds a report says are there now. `cloud_layers` is as the web build's was: it has those
/// of the forecast after it too, and leaves out a thunderstorm's or a towering cumulus's.
pub(crate) fn clouds_now(text: &str) -> Vec<CloudLayer> {
    clouds_in(&CLOUDS_AND_KINDS, observed(text))
}

/// Decodes the same raw tokens, unit conversions and month-rollover rule as the TypeScript source.
/// `now_ms` is an explicit UTC Unix timestamp in milliseconds, so fixtures never read the clock.
pub fn parse_metar(
    raw: &str,
    base: Weather,
    now_ms: i64,
    station_elevation_msl: f64,
) -> Result<MetarObservation, MetarError> {
    if !station_elevation_msl.is_finite() {
        return Err(MetarError::Observation("non-finite station elevation"));
    }
    let text = raw.trim().to_uppercase();
    let station =
        STATION.captures(&text).ok_or(MetarError::Observation("requires station and DDHHMMZ time"))?[1]
            .to_owned();
    let stamp = STAMP.captures(&text).ok_or(MetarError::Observation("requires DDHHMMZ time"))?;
    let now = DateTime::<Utc>::from_timestamp_millis(now_ms)
        .ok_or(MetarError::Observation("invalid current time"))?;
    let (day, hour, minute) =
        (stamp[1].parse().unwrap(), stamp[2].parse().unwrap(), stamp[3].parse().unwrap());
    let mut observation = observation_in_month(now.year(), now.month(), day, hour, minute)?;
    if observation.timestamp_millis() > now_ms.saturating_add(24 * 3_600_000) {
        let (year, month) =
            if now.month() == 1 { (now.year() - 1, 12) } else { (now.year(), now.month() - 1) };
        observation = observation_in_month(year, month, day, hour, minute)?;
    }
    let mut weather = base;
    if let Some(wind) = WIND.captures(&text) {
        let factor = if &wind[4] == "KT" { 0.514444 } else { 1.0 };
        weather.wind_direction = if &wind[1] == "VRB" { base.wind_direction } else { number(&wind[1]) };
        weather.wind_speed = number(&wind[2]) * factor;
        weather.gust = number(wind.get(3).map_or(&wind[2], |m| m.as_str())) * factor;
        weather.turbulence = min(1.0, max(0.0, weather.gust - weather.wind_speed) / 12.0);
    }
    if let Some(qnh) = QNH.captures(&text) {
        weather.qnh = number(&qnh[1]);
    } else if let Some(altimeter) = ALTIMETER.captures(&text) {
        weather.qnh = (number(&altimeter[1]) / 100.0) * 33.8638867;
    }
    let temperature = TEMPERATURE.captures(&text);
    if let Some(temperature) = &temperature {
        weather.temperature_delta =
            celsius(&temperature[1]) + 273.15 - isa_temperature(station_elevation_msl);
    }
    if let Some(sm) = MILES.captures(&text) {
        let value = sm[2].replace('P', "");
        let fraction = value.split_once('/').map_or_else(|| number(&value), |(n, d)| number(n) / number(d));
        weather.visibility = (sm.get(1).map_or(0.0, |m| number(m.as_str())) + fraction) * 1609.344;
    } else if let Some(metres) = METRES.captures(&text) {
        let value = number(&metres[1]);
        weather.visibility = if value == 9999.0 { 50000.0 } else { value };
    }
    weather.cloud_coverage = 0.0;
    weather.cloud_base = 3000.0;
    let cloud_layers = clouds_in(&CLOUDS, &text);
    for layer in &cloud_layers {
        weather.cloud_coverage = max(weather.cloud_coverage, layer.coverage);
        weather.cloud_base = min(weather.cloud_base, layer.base_agl);
    }
    if text.contains("CAVOK") {
        weather.visibility = 50000.0;
        weather.cloud_coverage = 0.0;
    }
    let dewpoint = temperature.as_ref().filter(|t| &t[2] != "//").map(|t| celsius(&t[2]));
    Ok(MetarObservation {
        station,
        raw: text,
        observed_at: observation.to_rfc3339_opts(SecondsFormat::Millis, true),
        fetched_at: iso(now_ms)?,
        stale: now_ms.saturating_sub(observation.timestamp_millis()) > 90 * 60_000,
        weather,
        dewpoint,
        cloud_layers,
    })
}
