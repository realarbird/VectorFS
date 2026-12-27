//! The world's radio stations and the US's landing aids, from a database the app carries
//! (docs/design/m8-radio-navigation.md). It's read once, when it's first asked for.

pub mod table;

use std::collections::HashMap;
use std::sync::OnceLock;

use vfs_core::fdlibm::oracle as math;
use vfs_core::geodesy::to_ecef;
use vfs_core::math::{DEG, FOOT, Vec3, add, cross, dot, scale, sub, unit};

use crate::catalogue::{RunwayEnd, catalogue, fold};
use crate::radio::{Antenna, flat};
use table::{LandingRow, LocalizerKind, Marker, Spot, StationRow, Table};

static DATABASE: &[u8] = include_bytes!("../data/stations/stations.bin");

/// A localizer's needle is two dots off this far from the course at the threshold.
const HALF_WIDTH_M: f64 = 350.0 * FOOT;
/// But its course is never narrower or wider than this, each side.
const NARROWEST: f64 = 1.5 * DEG;
const WIDEST: f64 = 3.0 * DEG;

/// The stations and the landing aids, by the frequency that tunes them.
pub struct Stations {
    stations: Vec<StationRow>,
    aids: Vec<LandingAid>,
    by_khz: HashMap<u32, Vec<Tuned>>,
}

/// What a frequency tunes: an index into the stations, or into the landing aids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tuned {
    Station(u32),
    Aid(u32),
}

/// A runway end's localizer and what stands with it, laid off against the runway as the app
/// draws it.
#[derive(Clone, Debug)]
pub struct LandingAid {
    pub row: LandingRow,
    pub localizer: Antenna,
    /// The way its course leads to the runway, level at the antenna.
    pub(crate) toward: Vec3,
    /// From the course to two dots of the needle, radians. Its stop is at two and a half.
    pub half_width: f64,
    /// The glideslope's antenna, and its angle, radians.
    pub slope: Option<(Antenna, f64)>,
    pub dme: Option<Antenna>,
    pub markers: Vec<(Marker, Antenna)>,
}

/// The stations, read on the first call.
pub fn stations() -> &'static Stations {
    static STATIONS: OnceLock<Stations> = OnceLock::new();
    STATIONS.get_or_init(Stations::read)
}

impl Stations {
    /// Reads the database afresh, for what times it; the app shares `stations()`.
    pub fn read() -> Self {
        Self::new(Table::decode(DATABASE).expect("the bundled database is as the recipe made it"))
    }

    fn new(table: Table) -> Self {
        let aids: Vec<LandingAid> = table
            .landing
            .into_iter()
            .map(|row| {
                let end =
                    catalogue().end(&row.airport, &row.end).expect("each is laid off against the catalogue");
                LandingAid::new(row, &end)
            })
            .collect();
        let mut by_khz: HashMap<u32, Vec<Tuned>> = HashMap::new();
        for (i, s) in table.stations.iter().enumerate() {
            let mut tune = |khz: u32| by_khz.entry(khz).or_default().push(Tuned::Station(i as u32));
            if s.kind.is_vor() {
                tune(s.khz);
            }
            if let Some(dme) = s.dme.filter(|dme| !(s.kind.is_vor() && dme.khz == s.khz)) {
                tune(dme.khz);
            }
        }
        for (i, aid) in aids.iter().enumerate() {
            by_khz.entry(aid.row.khz).or_default().push(Tuned::Aid(i as u32));
        }
        Self { stations: table.stations, aids, by_khz }
    }

    /// Every station, by ident.
    pub fn all(&self) -> &[StationRow] {
        &self.stations
    }

    /// Every landing aid, by airport, then runway end.
    pub fn aids(&self) -> &[LandingAid] {
        &self.aids
    }

    /// The landing aids of the airport `ident` names in the catalogue.
    pub fn aids_at(&self, ident: &str) -> &[LandingAid] {
        let from = self.aids.partition_point(|a| a.row.airport.as_str() < ident);
        let to = self.aids.partition_point(|a| a.row.airport.as_str() <= ident);
        &self.aids[from..to]
    }

    /// The stations `query` finds, at most `limit`: those of just that ident, then those whose
    /// ident starts with it, then those with its words in their names, each nearest `here`
    /// (latitude and longitude, radians) first.
    pub fn search(&self, query: &str, here: (f64, f64), limit: usize) -> Vec<&StationRow> {
        let ident = query.trim().to_uppercase();
        let mut words = String::new();
        fold(query, &mut words);
        // Each with the space before it, which only a word's start has.
        let words: Vec<String> = words.split_whitespace().map(|word| format!(" {word}")).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let up = |lat: f64, lon: f64| [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()];
        let here = up(here.0, here.1);
        let mut name = String::new();
        let mut found: Vec<(u8, f64, &StationRow)> = Vec::new();
        for station in &self.stations {
            let rank = if station.ident == ident {
                0
            } else if station.ident.starts_with(&ident) {
                1
            } else {
                name.clear();
                fold(&station.name, &mut name);
                if !words.iter().all(|word| name.contains(word.as_str())) {
                    continue;
                }
                2
            };
            let [lat, lon] = station.at.map(|v| f64::from(v) / 1e7 * DEG);
            found.push((rank, -dot(up(lat, lon), here), station));
        }
        // The order they're kept in, by ident, settles a tie.
        found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        found.into_iter().take(limit).map(|(.., station)| station).collect()
    }

    pub(crate) fn tuned(&self, khz: u32) -> &[Tuned] {
        self.by_khz.get(&khz).map_or(&[], Vec::as_slice)
    }
}

impl LandingAid {
    /// `row`'s antennas about `runway`.
    fn new(row: LandingRow, runway: &RunwayEnd) -> Self {
        let near = to_ecef(runway.near.0, runway.near.1, 0.0);
        let up = unit(flat(near));
        // Along the runway, level at its near end.
        let run = sub(to_ecef(runway.far.0, runway.far.1, 0.0), near);
        let along = unit(level(run, up));
        let right = cross(along, up);
        let lift = runway.elevation - runway.surveyed;
        let lay = |spot: Spot| {
            let [ahead, across, elevation] =
                [spot.along, spot.across, spot.elevation].map(|dm| f64::from(dm) / 10.0);
            let at = add(near, add(scale(along, ahead), scale(right, across)));
            Antenna::over(at, elevation + lift)
        };
        let localizer = lay(row.localizer);
        let turn = f64::from(row.turned) / 100.0 * DEG;
        let led = add(scale(along, math::cos(turn)), scale(right, math::sin(turn)));
        let toward = unit(level(led, localizer.up));
        let half_width = if row.kind == LocalizerKind::Sdf {
            WIDEST
        } else {
            let threshold = add(near, scale(along, runway.displaced));
            let away = level(sub(threshold, localizer.at), localizer.up);
            let distance = dot(away, away).sqrt();
            math::atan2(HALF_WIDTH_M, distance).clamp(NARROWEST, WIDEST)
        };
        let slope = row.slope.map(|(spot, angle)| (lay(spot), f64::from(angle) / 100.0 * DEG));
        let dme = row.dme.map(lay);
        let markers = row.markers.iter().map(|&(marker, spot)| (marker, lay(spot))).collect();
        Self { row, localizer, toward, half_width, slope, dme, markers }
    }

    /// The course to the runway, true, radians from north.
    pub fn course(&self) -> f64 {
        let [north, east] = self.localizer.compass();
        math::atan2(dot(self.toward, east), dot(self.toward, north))
    }

    /// Where the glideslope meets the ground, metres along the course from the localizer's antenna,
    /// which it's short of.
    pub fn slope_along(&self) -> Option<f64> {
        self.slope.as_ref().map(|(antenna, _)| dot(sub(antenna.at, self.localizer.at), self.toward))
    }
}

/// The part of `v` that's level where `up` is up.
pub(crate) fn level(v: Vec3, up: Vec3) -> Vec3 {
    sub(v, scale(up, dot(v, up)))
}
