//! The world's windsocks where OpenStreetMap has them, from a file the app carries
//! (docs/design/m8-real-windsocks.md). It's read once, when it's first asked for.
//!
//! The file is a database of its own, under the ODbL: © OpenStreetMap contributors.

use std::sync::OnceLock;

use vfs_core::math::{DEG, hypot};

use crate::airports::{Airport, Runway, metres_per_radian};
use crate::catalogue::table::gunzip;
use crate::error::WorldError;

static FILE: &[u8] = include_bytes!("../data/windsocks/windsocks.csv.gz");

/// How far from the middle line of one of an airport's runways a windsock is still the airport's.
pub const NEAR_M: f64 = 1_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Windsock {
    /// OpenStreetMap's number for it.
    pub node: u64,
    /// 1e-7 degrees, as the map has them.
    pub at: [i32; 2],
    /// Whether it's lit, where the map says.
    pub lit: Option<bool>,
}

impl Windsock {
    /// Its latitude and longitude, radians.
    pub fn position(&self) -> (f64, f64) {
        let [lat, lon] = self.at.map(|v| f64::from(v) * 1e-7 * DEG);
        (lat, lon)
    }

    /// How far it stands from the middle line of `runway`, metres.
    pub fn from_runway(&self, runway: &Runway) -> f64 {
        let [north, east] = metres_per_radian(runway.lat);
        let turn = 2.0 * std::f64::consts::PI;
        let from_start = |lat: f64, lon: f64| {
            let around = lon - runway.lon;
            [(lat - runway.lat) * north, (around - turn * (around / turn).round()) * east]
        };
        let (lat, lon) = self.position();
        let (p, end) = (from_start(lat, lon), from_start(runway.end_lat, runway.end_lon));
        let along = (p[0] * end[0] + p[1] * end[1]) / (end[0] * end[0] + end[1] * end[1]).max(1e-9);
        let along = along.clamp(0.0, 1.0);
        hypot(&[p[0] - along * end[0], p[1] - along * end[1]])
    }

    /// Whether it's within `NEAR_M` of `runway`.
    pub fn is_near(&self, runway: &Runway) -> bool {
        // Most are nowhere near, and their latitude shows it. A radian is over 6,300 km.
        let (lat, _) = self.position();
        let (low, high) = (runway.lat.min(runway.end_lat), runway.lat.max(runway.end_lat));
        let margin = NEAR_M / 6.3e6;
        (low - margin..=high + margin).contains(&lat) && self.from_runway(runway) <= NEAR_M
    }

    /// Its line in the file.
    pub fn line(&self) -> String {
        let [lat, lon] = self.at.map(degrees);
        let lit = self.lit.map_or("", |lit| if lit { "y" } else { "n" });
        format!("{},{lat},{lon},{lit}\n", self.node)
    }

    fn parse(line: &str) -> Option<Self> {
        let mut fields = line.split(',');
        let node = fields.next()?.parse().ok()?;
        let at = [fixed(fields.next()?)?, fixed(fields.next()?)?];
        let lit = match fields.next()? {
            "" => None,
            "y" => Some(true),
            "n" => Some(false),
            _ => return None,
        };
        let there = at[0].abs() <= 900_000_000 && at[1].abs() <= 1_800_000_000;
        (there && fields.next().is_none()).then_some(Self { node, at, lit })
    }
}

/// 1e-7 degrees as the map writes them, with all seven decimals.
fn degrees(v: i32) -> String {
    let sign = if v < 0 { "-" } else { "" };
    let v = v.unsigned_abs();
    format!("{sign}{}.{:07}", v / 10_000_000, v % 10_000_000)
}

fn fixed(text: &str) -> Option<i32> {
    let (whole, part) = text.split_once('.')?;
    (part.len() == 7).then(|| format!("{whole}{part}").parse().ok())?
}

/// Reads the file's text: a line for each windsock, by its node, after lines that start with `#`.
pub fn parse(text: &str) -> Result<Vec<Windsock>, WorldError> {
    let lines = text.lines().filter(|line| !line.starts_with('#'));
    let all: Option<Vec<_>> = lines.map(Windsock::parse).collect();
    all.filter(|all| all.windows(2).all(|w| w[0].node < w[1].node))
        .ok_or(WorldError::Database("a line of the windsocks' isn't one, or isn't in its place"))
}

/// Every windsock in the file, by its node.
pub fn windsocks() -> &'static [Windsock] {
    static WINDSOCKS: OnceLock<Vec<Windsock>> = OnceLock::new();
    WINDSOCKS.get_or_init(|| {
        let text = gunzip(FILE).expect("the windsocks' file unpacks");
        parse(std::str::from_utf8(&text).expect("the windsocks' file is text")).expect("the windsocks' file")
    })
}

/// The windsocks within `NEAR_M` of a runway of `airport`'s, by their node.
pub fn windsocks_at(airport: &Airport) -> Vec<Windsock> {
    let near = |sock: &&Windsock| airport.runways.iter().any(|runway| sock.is_near(runway));
    windsocks().iter().filter(near).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airports::{airports, find_airport};
    use crate::catalogue::catalogue;

    #[test]
    fn a_line_reads_back_as_it_was() {
        for (at, lit, line) in [
            ([423_555_500, -709_943_630], None, "7,42.3555500,-70.9943630,\n"),
            ([-5, 1_799_999_999], Some(true), "7,-0.0000005,179.9999999,y\n"),
            ([10_000_000, -1], Some(false), "7,1.0000000,-0.0000001,n\n"),
        ] {
            let sock = Windsock { node: 7, at, lit };
            assert_eq!(sock.line(), line);
            assert_eq!(parse(&format!("# about it\n{line}")).unwrap(), [sock]);
        }
        for bad in [
            "7,42.35555,-70.9943630,",
            "7,42.3555500,-70.9943630",
            "7,42.3555500,-70.9943630,x",
            "7,42.3555500,-70.9943630,y,",
            "7,90.0000001,0.0000000,",
            "7,0.0000000,180.0000001,",
            "x,0.0000000,0.0000000,",
            "",
        ] {
            assert!(parse(&format!("{bad}\n")).is_err(), "{bad}");
        }
        let (one, two) = ("1,0.0000000,0.0000000,\n", "2,0.0000000,0.0000000,\n");
        assert!(parse(&format!("{one}{two}")).is_ok());
        assert!(parse(&format!("{two}{one}")).is_err() && parse(&format!("{one}{one}")).is_err());
    }

    /// Gate W2: each is some airport's, and an airport has all of its own.
    #[test]
    fn every_windsock_is_within_a_kilometre_of_a_runway() {
        let mut of = std::collections::BTreeSet::new();
        let mut with = 0;
        for airport in airports().into_iter().chain(catalogue().entries().filter_map(|e| e.airport())) {
            let here = windsocks_at(&airport);
            with += usize::from(!here.is_empty());
            of.extend(here.iter().map(|s| s.node));
        }
        println!(
            "{} windsocks, {with} airports with one, the six twice where the catalogue has them",
            of.len()
        );
        assert_eq!(of.len(), windsocks().len(), "one belongs to no airport");
        assert!(of.len() > 6_000);
    }

    /// Boston's are the eight looked up by hand on 26 December, and Jackson Hole has none mapped.
    #[test]
    fn boston_has_its_eight() {
        let nodes = |icao| -> Vec<u64> {
            windsocks_at(&find_airport(icao).unwrap()).iter().map(|s| s.node).collect()
        };
        let boston = [
            12102834414,
            12102834415,
            12102834417,
            12102834418,
            12102834419,
            12102834420,
            12102834427,
            12108741018,
        ];
        assert_eq!(nodes("KBOS"), boston);
        assert!(nodes("KJAC").is_empty() && nodes("KJFK").is_empty());
    }

    /// The distance is to the runway itself, past its ends too, and over the 180th meridian.
    #[test]
    fn the_distance_is_to_the_runway() {
        let deg = |lat: f64, lon: f64| (lat * DEG, lon * DEG);
        let runway = Runway::between(deg(0.0, 179.99), deg(0.0, -179.99));
        let at = |lat: f64, lon: f64| {
            let at = [lat, lon].map(|v| (v * 1e7).round() as i32);
            Windsock { node: 1, at, lit: None }.from_runway(&runway)
        };
        let [north, east] = metres_per_radian(0.0).map(|m| m * DEG);
        for (lat, lon, metres) in [
            (0.001, 180.0, 0.001 * north),
            (-0.001, -179.995, 0.001 * north),
            (0.0, 179.98, 0.01 * east),
            (0.0, -179.98, 0.01 * east),
            (0.0, 179.995, 0.0),
        ] {
            assert!((at(lat, lon) - metres).abs() < 0.05, "{lat} {lon}: {} for {metres}", at(lat, lon));
        }
    }
}
