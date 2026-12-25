//! Which stations are kept and what's kept of them, as docs/design/m8-radio-navigation.md gives
//! the rules. Every one left out is counted under its reason.

use std::collections::HashMap;

use vfs_world::catalogue::table::{AirportRow, Table as Airports};
use vfs_world::magnetic::MagneticModel;
use vfs_world::stations::table::{
    DmeRow, Kind, LandingRow, LocalizerKind, Marker, Spot, StationRow, Table, Volume,
};
use vfs_world::vfs_core::fdlibm::oracle as math;
use vfs_world::vfs_core::geodesy::{Geodetic, distance_bearing, ned_basis, to_ecef};
use vfs_world::vfs_core::math::{DEG, FOOT};

use crate::airports::rules::{Counts, count, nearest, plain, title, turn};
use crate::airports::sources::{Csv, Row};

/// The pinned files' date, for a variation nobody states.
const YEAR: f64 = 2026.98;
/// Rows this close, of one ident, are one station; and so are an airport's in two lists.
const SAME_M: f64 = 10_000.0;
/// An antenna this close to the runway's line is on it.
const CENTERED_M: f64 = 10.0;
/// What a civil VOR receiver tunes, kHz.
const VHF: std::ops::RangeInclusive<u32> = 108_000..=117_950;
const SLOPES: std::ops::RangeInclusive<f64> = 2.0..=7.0;

pub struct Sources {
    /// OurAirports' stations, and the FAA's.
    pub navaids: Csv,
    pub faa: Csv,
    pub localizers: Csv,
    pub slopes: Csv,
    pub dmes: Csv,
    pub markers: Csv,
    /// The FAA's airports, and its surveys of their runways' ends.
    pub sites: Csv,
    pub ends: Csv,
}

/// Latitude and longitude, degrees.
type Point = [f64; 2];

pub fn table(sources: &Sources, airports: &Airports) -> Result<(Table, Counts), String> {
    let mut counts = Counts::new();
    let mut stations = faa(sources, &mut counts)?;
    stations.extend(ours(sources, &mut counts)?);
    stations.sort_by(|a, b| (&a.ident, a.kind, a.at, &a.name).cmp(&(&b.ident, b.kind, b.at, &b.name)));
    let mut landing = landing(sources, airports, &mut counts)?;
    landing.sort_by(|a, b| (&a.airport, &a.end, &a.call).cmp(&(&b.airport, &b.end, &b.call)));
    Ok((Table { stations, landing }, counts))
}

fn point(row: Row, lat: &str, lon: &str) -> Option<Point> {
    Some([row.number(lat)?, row.number(lon)?])
}

fn place(row: Row) -> Option<Point> {
    point(row, "LAT_DECIMAL", "LONG_DECIMAL")
}

fn e7(p: Point) -> [i32; 2] {
    p.map(|v| nearest(v * 1e7) as i32)
}

fn decimetres(feet: f64) -> i32 {
    nearest(feet * FOOT * 10.0) as i32
}

fn geodetic(p: Point) -> Geodetic {
    Geodetic { lat: p[0] * DEG, lon: p[1] * DEG, altitude: 0.0 }
}

fn apart(p: Point, q: Point) -> f64 {
    distance_bearing(geodetic(p), geodetic(q))[0]
}

/// East is positive.
fn signed(value: f64, hemisphere: &str) -> f64 {
    if hemisphere == "W" { -value } else { value }
}

/// The VHF frequency, kHz, that a DME's channel is tuned by. Channels 1 to 16 and 60 to 69 have
/// none a civil radio tunes.
fn paired(channel: &str) -> Option<u32> {
    let channel = channel.trim();
    let half = match channel.chars().last()? {
        'X' => 0,
        'Y' => 50,
        _ => return None,
    };
    match channel[..channel.len() - 1].parse().ok()? {
        n @ 17..=59 => Some(108_000 + (n - 17) * 100 + half),
        n @ 70..=126 => Some(112_300 + (n - 70) * 100 + half),
        _ => None,
    }
}

fn volume(code: &str) -> Result<Volume, String> {
    // The FAA gives some none: the smallest, then.
    let code = if code.is_empty() { "T" } else { code };
    Volume::ALL.into_iter().find(|v| v.code() == code).ok_or_else(|| format!("no volume {code}"))
}

fn kind(name: &str) -> Result<Kind, String> {
    let name = name.replace('/', "-");
    Kind::ALL.into_iter().find(|k| k.name() == name).ok_or_else(|| format!("no kind of station {name}"))
}

/// A station as its list states it.
struct Stated<'a> {
    faa: bool,
    ident: &'a str,
    name: String,
    country: &'a str,
    kind: Kind,
    at: Point,
    elevation: Option<f64>,
    khz: Option<f64>,
    volumes: [Volume; 2],
    dme_khz: Option<u32>,
    dme_at: Option<Point>,
    variation: Option<f64>,
}

/// The station, or none if a civil radio has nothing to tune.
fn station(s: Stated, counts: &mut Counts) -> Option<StationRow> {
    let vor = s.kind.is_vor();
    let measures = !matches!(s.kind, Kind::Vor | Kind::Ndb);
    let dme_khz = s.dme_khz.filter(|khz| measures && VHF.contains(khz));
    let khz = if matches!(s.kind, Kind::Dme | Kind::Tacan) {
        let Some(khz) = dme_khz else {
            count(counts, "station: a channel with no civil frequency");
            return None;
        };
        khz
    } else {
        let khz = s.khz.map_or(0, |khz| nearest(khz) as u32);
        if vor && !VHF.contains(&khz) {
            count(counts, "station: a VOR with no VOR frequency");
            return None;
        }
        khz
    };
    if measures && dme_khz.is_none() {
        count(counts, "(noted) station: its DME has no frequency");
    }
    let estimated = vor && s.variation.is_none();
    if estimated {
        count(counts, "(noted) station: variation from the model");
    }
    if s.elevation.is_none() && !matches!(s.kind, Kind::Ndb | Kind::NdbDme) {
        count(counts, "(noted) station: no elevation");
    }
    let variation = vor.then(|| {
        let model = || MagneticModel::bundled().variation_degrees(s.at[0] * DEG, s.at[1] * DEG, 0.0, YEAR);
        nearest(s.variation.unwrap_or_else(model) * 100.0) as i16
    });
    let list = if s.faa { "the FAA" } else { "OurAirports" };
    count(counts, &format!("stations: {}, {list}", s.kind.name()));
    let at = e7(s.at);
    Some(StationRow {
        ident: s.ident.to_owned(),
        name: s.name,
        country: s.country.to_owned(),
        kind: s.kind,
        at,
        elevation: s.elevation.map(decimetres),
        khz,
        vor: vor.then_some(s.volumes[0]),
        dme: dme_khz.map(|khz| DmeRow { khz, volume: s.volumes[1], at: s.dme_at.map_or(at, e7) }),
        variation,
        estimated,
        faa: s.faa,
    })
}

fn faa(sources: &Sources, counts: &mut Counts) -> Result<Vec<StationRow>, String> {
    let mut kept = Vec::new();
    for r in sources.faa.rows() {
        let named = r.text("NAV_TYPE");
        if ["VOT", "FAN MARKER", "MARINE NDB"].contains(&named) {
            count(counts, &format!("station: a {named}"));
            continue;
        }
        if r.text("NAV_STATUS") == "SHUTDOWN" {
            count(counts, "station: shut down");
            continue;
        }
        let kind = kind(named)?;
        // A DME whose class the FAA leaves blank has its VOR's.
        let ranges = ["ALT_CODE", "DME_SSV"].map(|column| r.text(column));
        let dme_range = if ranges[1].is_empty() { ranges[0] } else { ranges[1] };
        // Beacons are listed in kHz, the rest in MHz.
        let scale = if matches!(kind, Kind::Ndb | Kind::NdbDme) { 1.0 } else { 1000.0 };
        let stated = Stated {
            faa: true,
            ident: r.text("NAV_ID"),
            name: title(r.text("NAME")),
            country: r.text("COUNTRY_CODE"),
            kind,
            at: place(r).ok_or_else(|| format!("{named} {} has no place", r.text("NAV_ID")))?,
            elevation: r.number("ELEV"),
            khz: r.number("FREQ").map(|f| f * scale),
            volumes: [volume(ranges[0])?, volume(dme_range)?],
            dme_khz: paired(r.text("CHAN")),
            dme_at: point(r, "TACAN_DME_LAT_DECIMAL", "TACAN_DME_LONG_DECIMAL"),
            variation: r.number("MAG_VARN").map(|v| signed(v, r.text("MAG_VARN_HEMIS"))),
        };
        kept.extend(station(stated, counts));
    }
    Ok(kept)
}

/// OurAirports' stations outside the US.
fn ours(sources: &Sources, counts: &mut Counts) -> Result<Vec<StationRow>, String> {
    let mut listed: HashMap<&str, Vec<Point>> = HashMap::new();
    for r in sources.faa.rows() {
        listed.entry(r.text("NAV_ID")).or_default().extend(place(r));
    }
    let mut kept = Vec::new();
    for r in sources.navaids.rows() {
        let ident = r.text("ident");
        if r.text("iso_country") == "US" {
            count(counts, "station: OurAirports' in the US");
            continue;
        }
        let name = r.text("name").to_lowercase();
        if ["(closed", "(decom"].iter().any(|word| name.contains(word)) {
            count(counts, "station: its name says it's closed");
            continue;
        }
        let at = point(r, "latitude_deg", "longitude_deg").ok_or_else(|| format!("{ident} has no place"))?;
        if listed.get(ident).is_some_and(|all| all.iter().any(|q| apart(at, *q) < SAME_M)) {
            count(counts, "station: OurAirports' of one the FAA lists");
            continue;
        }
        let volume = match r.text("usageType") {
            "TERMINAL" => Volume::Terminal,
            "LO" | "RNAV" | "" => Volume::Low,
            "HI" | "BOTH" => Volume::High,
            other => return Err(format!("{ident} is used {other}")),
        };
        let channel = r.text("dme_channel");
        let stated = Stated {
            faa: false,
            ident,
            name: r.text("name").to_owned(),
            country: r.text("iso_country"),
            kind: kind(r.text("type"))?,
            at,
            elevation: r.number("elevation_ft"),
            khz: r.number("frequency_khz"),
            volumes: [volume; 2],
            dme_khz: if channel.is_empty() {
                r.number("dme_frequency_khz").map(|f| f as u32)
            } else {
                paired(channel)
            },
            dme_at: point(r, "dme_latitude_deg", "dme_longitude_deg"),
            variation: r.number("slaved_variation_deg"),
        };
        kept.extend(station(stated, counts));
    }
    Ok(kept)
}

/// A runway as the FAA surveyed it, seen from the end an approach is to.
struct Survey {
    airport: String,
    end: String,
    near: Point,
    /// Its direction, east and north.
    along: [f64; 2],
}

/// `q` in metres east and north of `p`, on the plane that's level there.
fn level(p: Point, q: Point) -> [f64; 2] {
    let (p, q) = (geodetic(p), geodetic(q));
    let (a, b) = (to_ecef(p.lat, p.lon, 0.0), to_ecef(q.lat, q.lon, 0.0));
    let [north, east, _] = ned_basis(p.lat, p.lon);
    let on = |axis: [f64; 3]| (0..3).map(|i| (b[i] - a[i]) * axis[i]).sum();
    [on(east), on(north)]
}

impl Survey {
    fn lay(&self, p: Point) -> [f64; 2] {
        let [e, n] = level(self.near, p);
        let [along_e, along_n] = self.along;
        [e * along_e + n * along_n, e * along_n - n * along_e]
    }

    fn spot(&self, p: Point, elevation: f64) -> Spot {
        let [along, across] = self.lay(p).map(|v| nearest(v * 10.0) as i32);
        Spot { along, across, elevation: decimetres(elevation) }
    }

    /// Its true course, degrees.
    fn course(&self) -> f64 {
        math::atan2(self.along[0], self.along[1]) / DEG
    }
}

/// The FAA's airports and runway ends, and the database's airports by code.
struct Surveys<'a> {
    sites: HashMap<&'a str, Row<'a>>,
    ends: HashMap<&'a str, Vec<Row<'a>>>,
    by_code: HashMap<(bool, &'a str), Vec<&'a AirportRow>>,
}

impl<'a> Surveys<'a> {
    fn new(sources: &'a Sources, airports: &'a Airports) -> Self {
        let mut ends: HashMap<&str, Vec<Row>> = HashMap::new();
        for r in sources.ends.rows() {
            ends.entry(r.text("SITE_NO")).or_default().push(r);
        }
        let mut by_code: HashMap<(bool, &str), Vec<&AirportRow>> = HashMap::new();
        for a in airports.airports.iter().filter(|a| !a.runways.is_empty()) {
            let icao = if a.icao.is_empty() { &a.ident } else { &a.icao };
            by_code.entry((true, icao)).or_default().push(a);
            by_code.entry((false, &a.local)).or_default().push(a);
        }
        let sites = sources.sites.rows().map(|r| (r.text("SITE_NO"), r)).collect();
        Self { sites, ends, by_code }
    }

    fn airport(&self, site: Row) -> Option<&'a AirportRow> {
        let at = place(site)?;
        [(true, site.text("ICAO_ID")), (false, site.text("ARPT_ID"))]
            .iter()
            .filter(|(_, code)| !code.is_empty())
            .flat_map(|code| self.by_code.get(code).into_iter().flatten())
            .find(|a| apart(at, a.at.map(|v| f64::from(v) / 1e7)) < SAME_M)
            .copied()
    }

    /// The runway end `row` is for, if the database has it.
    fn find(&self, row: Row) -> Option<Survey> {
        let site = row.text("SITE_NO");
        let ends = self.ends.get(site)?;
        let near = ends.iter().find(|e| e.text("RWY_END_ID") == row.text("RWY_END_ID"))?;
        let far = ends.iter().find(|e| {
            e.text("RWY_ID") == near.text("RWY_ID") && e.text("RWY_END_ID") != near.text("RWY_END_ID")
        })?;
        let airport = self.airport(*self.sites.get(site)?)?;
        let name = plain(row.text("RWY_END_ID"));
        let end = airport.runways.iter().flat_map(|r| &r.ids).find(|id| plain(id) == name)?;
        let near = place(*near)?;
        let [e, n] = level(near, place(*far)?);
        let length = (e * e + n * n).sqrt();
        let along = [e / length, n / length];
        Some(Survey { airport: airport.ident.clone(), end: end.clone(), near, along })
    }
}

/// A localizer's site, runway end and ident: what the rest of an ILS names it by.
type Key<'a> = [&'a str; 3];

fn key(row: Row) -> Key {
    ["SITE_NO", "RWY_END_ID", "ILS_LOC_ID"].map(|column| row.text(column))
}

fn landing(sources: &Sources, airports: &Airports, counts: &mut Counts) -> Result<Vec<LandingRow>, String> {
    let surveys = Surveys::new(sources, airports);
    let mut found: HashMap<Key, (Survey, LandingRow)> = HashMap::new();
    for r in sources.localizers.rows() {
        if r.text("COMPONENT_STATUS") == "SHUTDOWN" {
            count(counts, "localizer: shut down");
            continue;
        }
        let Some(survey) = surveys.find(r) else {
            count(counts, "localizer: its runway isn't in the database");
            continue;
        };
        let stated = (place(r), r.number("LOC_FREQ"), r.number("SITE_ELEVATION"));
        let (Some(at), Some(mhz), Some(elevation)) = stated else {
            count(counts, "localizer: no place, height or frequency");
            continue;
        };
        let kind = match r.text("SYSTEM_TYPE_CODE") {
            "LS" | "LD" | "LG" | "LC" | "LE" => LocalizerKind::Localizer,
            "LA" | "DD" => LocalizerKind::Lda,
            "SF" | "SD" => LocalizerKind::Sdf,
            other => return Err(format!("{:?} is a {other}", key(r))),
        };
        let mut localizer = survey.spot(at, elevation);
        let turned = if survey.lay(at)[1].abs() <= CENTERED_M {
            // It leads along the runway, whatever variation its stated course is by.
            localizer.across = 0;
            0.0
        } else {
            count(counts, "(noted) localizer: off the centerline");
            let stated = (r.number("APCH_BEAR"), r.number("MAG_VAR"));
            let (Some(course), Some(variation)) = stated else {
                return Err(format!("{:?} has no course", key(r)));
            };
            turn(survey.course(), course + signed(variation, r.text("MAG_VAR_HEMIS")))
        };
        let id = r.text("ILS_LOC_ID");
        let row = LandingRow {
            airport: survey.airport.clone(),
            end: survey.end.clone(),
            call: if kind == LocalizerKind::Sdf { id.to_owned() } else { format!("I{id}") },
            kind,
            category: r.text("CATEGORY").to_owned(),
            khz: nearest(mhz * 1000.0) as u32,
            localizer,
            turned: nearest(turned * 100.0) as i16,
            back: matches!(r.text("BK_COURSE_STATUS_CODE"), "N" | "R" | "Y"),
            slope: None,
            dme: None,
            markers: Vec::new(),
        };
        count(counts, &format!("localizers: {}", kind.name()));
        if found.insert(key(r), (survey, row)).is_some() {
            return Err(format!("{:?} is listed twice", key(r)));
        }
    }
    for (what, rows) in
        [("glideslope", &sources.slopes), ("ILS DME", &sources.dmes), ("marker", &sources.markers)]
    {
        for r in rows.rows() {
            let why = match found.get_mut(&key(r)) {
                None => Some("its localizer isn't in the database"),
                Some(_) if r.text("COMPONENT_STATUS") == "SHUTDOWN" => Some("shut down"),
                Some((survey, row)) => match (place(r), r.number("SITE_ELEVATION")) {
                    (Some(at), Some(elevation)) => join(what, r, survey.spot(at, elevation), row)?,
                    _ => Some("no place or height"),
                },
            };
            count(counts, &why.map_or(format!("{what}s"), |why| format!("{what}: {why}")));
        }
    }
    let mut rows: Vec<LandingRow> = found.into_values().map(|(_, row)| row).collect();
    for row in &mut rows {
        row.markers.sort_by_key(|(marker, spot)| (*marker, spot.along, spot.across));
    }
    Ok(rows)
}

/// Adds a glideslope, DME or marker to its localizer, or says why not.
fn join(what: &str, r: Row, spot: Spot, row: &mut LandingRow) -> Result<Option<&'static str>, String> {
    match what {
        "glideslope" => {
            let Some(angle) = r.number("G_S_ANGLE").filter(|angle| SLOPES.contains(angle)) else {
                return Ok(Some("no usable angle"));
            };
            row.slope = Some((spot, nearest(angle * 100.0) as i16));
        }
        "ILS DME" => {
            if paired(r.text("CHANNEL")) != Some(row.khz) {
                return Ok(Some("not on its localizer's channel"));
            }
            row.dme = Some(spot);
        }
        _ => {
            let code = r.text("ILS_COMP_TYPE_CODE");
            let marker = Marker::ALL.into_iter().find(|m| m.code() == code);
            row.markers.push((marker.ok_or_else(|| format!("no marker {code}"))?, spot));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ICAO Annex 10's pairing, at each end of each run of channels.
    #[test]
    fn a_dmes_channel_pairs_with_its_frequency() {
        for (channel, khz) in [
            ("17X", Some(108_000)),
            ("017Y", Some(108_050)),
            ("28X", Some(109_100)),
            ("59Y", Some(112_250)),
            ("70X", Some(112_300)),
            ("101X", Some(115_400)),
            ("126Y", Some(117_950)),
            ("16X", None),
            ("60X", None),
            ("69Y", None),
            ("127X", None),
            ("", None),
            ("40", None),
        ] {
            assert_eq!(paired(channel), khz, "{channel}");
        }
    }

    /// A runway heading northeast: what's ahead is along it, and what's to its right across it.
    #[test]
    fn a_survey_lays_points_along_and_across_the_runway() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let survey = Survey {
            airport: String::new(),
            end: String::new(),
            near: [0.0, 179.999_9],
            along: [half, half],
        };
        let east = 0.001 * DEG * 6_378_137.0;
        let [along, across] = survey.lay([0.0, -179.999_1]);
        assert!(
            (along - east * half).abs() < 0.01 && (across - east * half).abs() < 0.01,
            "{along} {across}"
        );
        assert!((survey.course() - 45.0).abs() < 1e-9);
    }
}
