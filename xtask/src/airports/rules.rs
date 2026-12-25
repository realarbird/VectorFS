//! Which runways are good enough, in the order docs/design/m8-every-airport.md gives the rules.
//! Every one left out is counted under its reason.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use vfs_world::airports::metres_per_radian;
use vfs_world::catalogue::table::{AirportRow, Kind, RunwayRow, Table};
use vfs_world::dress::Surface;
use vfs_world::geoid::Geoid;
use vfs_world::magnetic::MagneticModel;
use vfs_world::vfs_core::fdlibm::oracle as math;
use vfs_world::vfs_core::math::{DEG, FOOT};

use super::ground::GroundTable;
use super::sources::{Row, Sources};

/// The date runway numbers are judged at.
const YEAR: f64 = 2027.0;
const MATCH_M: f64 = 5_000.0;
const POLEWARD_DEG: f64 = 85.0;
const SHORTEST_M: f64 = 150.0;
const LONGEST_M: f64 = 5_600.0;
const LENGTH_OFF_M: f64 = 100.0;
const LENGTH_OFF: f64 = 0.15;
const THRESHOLDS_M: f64 = 30.0;
const NUMBER_OFF_DEG: f64 = 25.0;
const FAR_M: f64 = 10_000.0;
const ROUGH_M: f64 = 8.0;
const STEEP: f64 = 0.05;
const GROUND_OFF_M: f64 = 30.0;
const GROUND_WRONG_M: f64 = 100.0;
const WIDTHS_FT: std::ops::RangeInclusive<f64> = 18.0..=500.0;
const WIDTH_M: f64 = 18.0;

/// The countries and territories whose airports the FAA lists.
const FAA_COUNTRIES: [&str; 10] = ["US", "PR", "VI", "GU", "AS", "MP", "UM", "MH", "FM", "PW"];

pub type Counts = BTreeMap<String, u64>;

pub fn count(counts: &mut Counts, why: &str) {
    *counts.entry(why.to_owned()).or_default() += 1;
}

pub fn nearest(x: f64) -> f64 {
    (x + 0.5).floor()
}

pub fn wrap(lon: f64) -> f64 {
    (lon + 540.0).rem_euclid(360.0) - 180.0
}

type Point = [f64; 2];

/// Metres north and east from `p` to `q`, degrees, on the runway's own flat ground.
fn vector(p: Point, q: Point) -> Point {
    let [north, east] = metres_per_radian((p[0] + q[0]) / 2.0 * DEG);
    [(q[0] - p[0]) * DEG * north, wrap(q[1] - p[1]) * DEG * east]
}

fn distance(p: Point, q: Point) -> f64 {
    let [n, e] = vector(p, q);
    (n * n + e * e).sqrt()
}

fn middle([p, q]: [Point; 2]) -> Point {
    [(p[0] + q[0]) / 2.0, wrap(p[1] + wrap(q[1] - p[1]) / 2.0)]
}

/// The turn from one bearing to another, degrees, clockwise.
pub fn turn(from: f64, to: f64) -> f64 {
    (to - from + 180.0).rem_euclid(360.0) - 180.0
}

/// The angle between two bearings, degrees.
fn apart(a: f64, b: f64) -> f64 {
    turn(b, a).abs()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    OurAirports,
    Faa,
    /// The FAA's runway, its ends placed by OurAirports.
    FaaPlaced,
}

/// An open runway with both ends placed.
#[derive(Clone, Debug)]
pub struct Candidate {
    ident: String,
    source: Source,
    ids: [String; 2],
    /// Latitude and longitude, degrees.
    pub ends: [Point; 2],
    pub stated_heights: [Option<f64>; 2],
    /// Displaced thresholds, metres.
    displaced: [f64; 2],
    stated_length: Option<f64>,
    width_ft: Option<f64>,
    /// `None` on water.
    surface: Option<Surface>,
    edge: String,
    fixtures: [String; 2],
    /// Between the ends, metres, and the true course from the first, degrees.
    pub length: f64,
    course: f64,
    heights: [f64; 2],
    estimated_heights: bool,
    raised: bool,
    finals: [u8; 2],
}

impl Candidate {
    pub fn key(&self) -> (String, String) {
        (self.ident.clone(), self.ids.join("/"))
    }
}

pub struct Airports {
    rows: BTreeMap<String, AirportRow>,
    /// Each one's stated position and elevation, unrounded.
    stated: HashMap<String, (Point, Option<f64>)>,
}

/// The words for each surface, across about 220 spellings. The first piece of a description
/// that's one of them decides it.
const SURFACES: [(Option<Surface>, &str); 8] = [
    (None, "WAT|WATER"),
    (Some(Surface::Snow), "ICE|SNOW|BLUE ICE|SNO"),
    (
        Some(Surface::Asphalt),
        "ASP|ASPH|ASPHALT|ASHPHALT|APSH|BIT|BITUM|BITUMEN|SEALED BITUMEN|TAR|TARMAC|MAC|MACADAM|PEM|COP|COM\
         |COMPOSITE|PER|PAVED|SURFACE PAVED|HARD|ASPHALT CONCRETE|B|BRI|BRICK",
    ),
    (Some(Surface::Concrete), "CON|CONC|CONCRETE|FERRO|FERRO CONCRETE|C"),
    (Some(Surface::Gravel), "GRV|GVL|GRVL|GRAVEL|CRUSHED ROCK|COR|CORAL|CALICHE|OILGRAVEL|CALCRETE|PSP"),
    (
        Some(Surface::Dirt),
        "DIRT|CLA|CLAY|SAN|SAND|HARD SAND|EARTH|GROUND|LAT|SALT|TRTD|TREATED|TREATED DIRT|OILED DIRT",
    ),
    (Some(Surface::Grass), "TURF|TORF|GRS|GRASS|GRAS|SOD|ERBA|G|GRASS CLAY|GRS EMERGENCY STRIP"),
    (Some(Surface::Unpaved), "GRE|UNPAVED|GRADED EARTH"),
];

fn surface(text: &str) -> Option<Surface> {
    let all = text.to_uppercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let all = all.trim_end_matches(['.', '?']);
    let end = [all.find(['-', '/']), all.find(" AND ")].into_iter().flatten().min().unwrap_or(all.len());
    for piece in [all, all[..end].trim(), all.split(' ').next().unwrap_or("")] {
        if let Some((surface, _)) = SURFACES.iter().find(|(_, words)| words.split('|').any(|w| w == piece)) {
            return *surface;
        }
    }
    Some(Surface::Unknown)
}

/// A runway end's name without leading zeros, so "9L" and "09L" are one.
pub fn plain(id: &str) -> String {
    let id = id.trim().to_uppercase();
    let zeros = id.len() - id.trim_start_matches('0').len();
    let keep =
        if id[zeros..].starts_with(|c: char| c.is_ascii_digit()) { zeros } else { zeros.saturating_sub(1) };
    id[keep..].to_owned()
}

/// A name's number, 1 to 36, where it starts with one of one or two digits.
fn number(id: &str) -> Option<f64> {
    let id = id.trim_start_matches('0');
    let digits = id.len() - id.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let n: u32 = (1..=2).contains(&digits).then(|| id[..digits].parse().ok())??;
    (1..=36).contains(&n).then_some(f64::from(n))
}

/// "Moundville" for the FAA's "MOUNDVILLE".
pub fn title(text: &str) -> String {
    let word = |w: &str| {
        let mut letters = w.chars();
        letters.next().map_or(String::new(), |first| {
            first.to_uppercase().chain(letters.flat_map(char::to_lowercase)).collect()
        })
    };
    text.split_whitespace().map(word).collect::<Vec<_>>().join(" ")
}

fn point(row: Row, lat: &str, lon: &str) -> Option<Point> {
    Some([row.number(lat)?, row.number(lon)?])
}

fn faa_point(row: Row) -> Option<Point> {
    point(row, "LAT_DECIMAL", "LONG_DECIMAL")
}

type Pair = BTreeSet<String>;

fn pair(a: &str, b: &str) -> Pair {
    [plain(a), plain(b)].into()
}

/// The FAA's airport with its runways, each with its ends by name.
struct FaaSite<'a> {
    base: Row<'a>,
    runways: Vec<(Row<'a>, HashMap<&'a str, Row<'a>>)>,
}

struct Reader<'a> {
    ours: HashMap<&'a str, Vec<Row<'a>>>,
    faa: BTreeMap<&'a str, FaaSite<'a>>,
    airports: Airports,
    rows: Vec<Candidate>,
    counts: Counts,
}

/// Every open land runway with two placed ends, and every airport, with what was left out.
pub fn candidates(sources: &Sources) -> (Airports, Vec<Candidate>, Counts) {
    let mut ours: HashMap<&str, Vec<Row>> = HashMap::new();
    for r in sources.runways.rows() {
        ours.entry(r.text("airport_ref")).or_default().push(r);
    }
    let mut ends: HashMap<(&str, &str), HashMap<&str, Row>> = HashMap::new();
    for e in sources.faa_ends.rows() {
        ends.entry((e.text("SITE_NO"), e.text("RWY_ID"))).or_default().insert(e.text("RWY_END_ID"), e);
    }
    let mut faa: BTreeMap<&str, FaaSite> = sources
        .faa_base
        .rows()
        .map(|base| (base.text("SITE_NO"), FaaSite { base, runways: Vec::new() }))
        .collect();
    for w in sources.faa_runways.rows() {
        if let Some(site) = faa.get_mut(w.text("SITE_NO")) {
            let ends = ends.remove(&(w.text("SITE_NO"), w.text("RWY_ID"))).unwrap_or_default();
            site.runways.push((w, ends));
        }
    }
    let airports = Airports { rows: BTreeMap::new(), stated: HashMap::new() };
    let mut reader = Reader { ours, faa, airports, rows: Vec::new(), counts: Counts::new() };
    reader.read(sources);
    (reader.airports, reader.rows, reader.counts)
}

impl<'a> Reader<'a> {
    fn read(&mut self, sources: &'a Sources) {
        let mut by_code: HashMap<&str, Vec<&str>> = HashMap::new();
        for (site, faa) in &self.faa {
            let codes: BTreeSet<&str> = [faa.base.text("ARPT_ID"), faa.base.text("ICAO_ID")].into();
            for code in codes.into_iter().filter(|c| !c.is_empty()) {
                by_code.entry(code).or_default().push(site);
            }
        }
        let mut used: HashSet<&str> = HashSet::new();
        let mut rows: Vec<Row> = sources.airports.rows().collect();
        rows.sort_by_key(|r| r.text("id").parse::<u64>().unwrap_or(u64::MAX));
        for a in rows {
            let kind = match a.text("type") {
                "large_airport" => Kind::Large,
                "medium_airport" => Kind::Medium,
                "small_airport" => Kind::Small,
                other => {
                    count(&mut self.counts, &format!("airport: {}", other.replace('_', " ")));
                    continue;
                }
            };
            let Some(here) = point(a, "latitude_deg", "longitude_deg") else {
                count(&mut self.counts, "airport: not placed");
                continue;
            };
            let mut site = None;
            if FAA_COUNTRIES.contains(&a.text("iso_country")) {
                for code in ["local_code", "icao_code", "gps_code", "ident"].map(|c| a.text(c)) {
                    let near = (by_code.get(code).into_iter().flatten())
                        .filter(|site| !used.contains(*site))
                        .filter_map(|site| Some((distance(here, faa_point(self.faa[site].base)?), *site)))
                        .filter(|(metres, _)| *metres <= MATCH_M);
                    if let Some((_, found)) = near.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1))) {
                        site = Some(found);
                        used.insert(found);
                        break;
                    }
                }
            }
            if site.is_some_and(|s| self.faa[s].base.text("ARPT_STATUS") != "O") {
                count(&mut self.counts, "airport: closed, by the FAA's list");
                continue;
            }
            let ident = a.text("ident");
            let text = |name: &str| a.text(name).to_owned();
            let beacon = site.map_or("-", |s| self.faa[s].base.text("BCN_LENS_COLOR")).to_owned();
            let row = AirportRow {
                ident: ident.to_owned(),
                icao: text("icao_code"),
                iata: text("iata_code"),
                gps: text("gps_code"),
                local: text("local_code"),
                name: text("name"),
                city: text("municipality"),
                country: text("iso_country"),
                kind,
                at: here.map(|v| nearest(v * 1e7) as i32),
                elevation: None,
                beacon,
                runways: Vec::new(),
            };
            self.airport(row, here, a.number("elevation_ft"));
            let ours = self.ours.remove(a.text("id")).unwrap_or_default();
            match site {
                Some(site) => self.faa_runways(ident, site, &ours),
                None => self.our_runways(ident, &ours),
            }
        }
        let alone: Vec<&str> = self.faa.keys().copied().filter(|site| !used.contains(site)).collect();
        for site in alone {
            let base = self.faa[site].base;
            let ident = Some(base.text("ICAO_ID")).filter(|i| !i.is_empty()).unwrap_or(base.text("ARPT_ID"));
            if base.text("ARPT_STATUS") != "O" {
                continue;
            }
            let here = faa_point(base);
            let (Some(here), false, false) =
                (here, self.airports.rows.contains_key(ident), self.faa[site].runways.is_empty())
            else {
                count(&mut self.counts, "airport: the FAA's alone, its code taken or no runway");
                continue;
            };
            let row = AirportRow {
                ident: ident.to_owned(),
                icao: base.text("ICAO_ID").to_owned(),
                iata: String::new(),
                gps: String::new(),
                local: base.text("ARPT_ID").to_owned(),
                name: title(base.text("ARPT_NAME")),
                city: title(base.text("CITY")),
                country: "US".to_owned(),
                kind: Kind::Small,
                at: here.map(|v| nearest(v * 1e7) as i32),
                elevation: None,
                beacon: base.text("BCN_LENS_COLOR").to_owned(),
                runways: Vec::new(),
            };
            count(&mut self.counts, "(added) airport: the FAA's alone");
            self.airport(row, here, base.number("ELEV"));
            self.faa_runways(ident, site, &[]);
        }
    }

    fn airport(&mut self, mut row: AirportRow, here: Point, elevation_ft: Option<f64>) {
        let elevation = elevation_ft.map(|ft| ft * FOOT);
        row.elevation = elevation.map(|m| nearest(m * 10.0) as i32);
        self.airports.stated.insert(row.ident.clone(), (here, elevation));
        self.airports.rows.insert(row.ident.clone(), row);
    }

    fn our_runways(&mut self, ident: &str, runways: &[Row]) {
        for &r in runways {
            if r.text("closed") != "0" {
                count(&mut self.counts, "runway: closed");
                continue;
            }
            let Some(ends) = our_ends(r) else {
                count(&mut self.counts, "runway: ends not placed");
                continue;
            };
            let shifted = |name: &str| r.number(name).unwrap_or(0.0) * FOOT;
            self.rows.push(Candidate {
                ident: ident.to_owned(),
                source: Source::OurAirports,
                ids: [r.text("le_ident"), r.text("he_ident")].map(|i| i.trim().to_uppercase()),
                ends,
                stated_heights: our_heights(r),
                displaced: [shifted("le_displaced_threshold_ft"), shifted("he_displaced_threshold_ft")],
                stated_length: r.number("length_ft").map(|ft| ft * FOOT),
                width_ft: r.number("width_ft"),
                surface: surface(r.text("surface")),
                edge: if r.text("lighted") == "1" { "1" } else { "0" }.to_owned(),
                fixtures: [String::new(), String::new()],
                ..Candidate::blank()
            });
        }
    }

    fn faa_runways(&mut self, ident: &str, site: &str, ours: &[Row]) {
        let ours: HashMap<Pair, Row> = (ours.iter())
            .filter(|r| r.text("closed") == "0" && our_ends(**r).is_some())
            .map(|&r| (pair(r.text("le_ident"), r.text("he_ident")), r))
            .collect();
        let mut listed: HashSet<Pair> = HashSet::new();
        for (w, ends) in &self.faa[site].runways {
            let ids: Vec<&str> = w.text("RWY_ID").split('/').collect();
            let (near, far) = match ids.as_slice() {
                [a, b] if a != b && ends.len() == 2 => (ends.get(a), ends.get(b)),
                _ => (None, None),
            };
            let (Some(&near), Some(&far)) = (near, far) else {
                count(&mut self.counts, "runway: the FAA lists a helipad or one end");
                continue;
            };
            let both = [near, far];
            let key = pair(ids[0], ids[1]);
            listed.insert(key.clone());
            let mut heights = both.map(|e| e.number("RWY_END_ELEV").map(|ft| ft * FOOT));
            let (source, placed) = match (faa_point(near), faa_point(far)) {
                (Some(p), Some(q)) => (Source::Faa, [p, q]),
                _ => {
                    let Some(&r) = ours.get(&key) else {
                        count(&mut self.counts, "runway: ends not placed");
                        continue;
                    };
                    let mut placed = our_ends(r).expect("placed, as kept");
                    let mut theirs = our_heights(r);
                    if plain(r.text("le_ident")) != plain(ids[0]) {
                        placed.reverse();
                        theirs.reverse();
                    }
                    heights = [heights[0].or(theirs[0]), heights[1].or(theirs[1])];
                    (Source::FaaPlaced, placed)
                }
            };
            let edge = Some(w.text("RWY_LGT_CODE")).filter(|c| !c.is_empty()).unwrap_or("-");
            self.rows.push(Candidate {
                ident: ident.to_owned(),
                source,
                ids: [ids[0], ids[1]].map(|i| i.trim().to_uppercase()),
                ends: placed,
                stated_heights: heights,
                displaced: both.map(|e| e.number("DISPLACED_THR_LEN").unwrap_or(0.0) * FOOT),
                stated_length: w.number("RWY_LEN").map(|ft| ft * FOOT),
                width_ft: w.number("RWY_WIDTH"),
                surface: surface(w.text("SURFACE_TYPE_CODE")),
                edge: edge.to_owned(),
                fixtures: both.map(|e| {
                    [
                        "RWY_MARKING_TYPE_CODE",
                        "VGSI_CODE",
                        "VISUAL_GLIDE_PATH_ANGLE",
                        "APCH_LGT_SYSTEM_CODE",
                        "RWY_END_LGTS_FLAG",
                        "CNTRLN_LGTS_AVBL_FLAG",
                        "TDZ_LGT_AVBL_FLAG",
                    ]
                    .map(|name| e.text(name))
                    .join("|")
                }),
                ..Candidate::blank()
            });
        }
        for _ in ours.keys().filter(|key| !listed.contains(*key)) {
            count(&mut self.counts, "runway: not on the FAA's list");
        }
    }
}

impl Candidate {
    pub(super) fn blank() -> Self {
        Self {
            ident: String::new(),
            source: Source::Faa,
            ids: [String::new(), String::new()],
            ends: [[0.0; 2]; 2],
            stated_heights: [None; 2],
            displaced: [0.0; 2],
            stated_length: None,
            width_ft: None,
            surface: None,
            edge: String::new(),
            fixtures: [String::new(), String::new()],
            length: 0.0,
            course: 0.0,
            heights: [0.0; 2],
            estimated_heights: false,
            raised: false,
            finals: [0; 2],
        }
    }
}

fn our_ends(r: Row) -> Option<[Point; 2]> {
    Some([point(r, "le_latitude_deg", "le_longitude_deg")?, point(r, "he_latitude_deg", "he_longitude_deg")?])
}

fn our_heights(r: Row) -> [Option<f64>; 2] {
    ["le_elevation_ft", "he_elevation_ft"].map(|name| r.number(name).map(|ft| ft * FOOT))
}

/// The rules that need no elevation. What passes has its length and course.
pub fn shaped(airports: &Airports, rows: Vec<Candidate>, counts: &mut Counts) -> Vec<Candidate> {
    let mut kept = Vec::new();
    for mut r in rows {
        match shape(airports, &mut r, counts) {
            Some(why) => count(counts, &format!("runway: {why}")),
            None => kept.push(r),
        }
    }
    kept
}

fn shape(airports: &Airports, r: &mut Candidate, counts: &mut Counts) -> Option<&'static str> {
    let first = &r.ids[0];
    let digits = first.trim_start_matches(|c: char| c.is_ascii_digit());
    if r.surface.is_none() || digits == "W" && first.len() > 1 {
        return Some("on water");
    }
    if first.starts_with('H') {
        return Some("a helipad");
    }
    if r.ends.iter().any(|end| end[0].abs() > POLEWARD_DEG) {
        return Some("poleward of 85 degrees");
    }
    let stated = r.stated_length.filter(|l| *l > 0.0);
    let off = |length: f64, stated: f64| (length - stated).abs() > (LENGTH_OFF * stated).max(LENGTH_OFF_M);
    r.length = distance(r.ends[0], r.ends[1]);
    let shifts = r.displaced[0] + r.displaced[1];
    if let Some(stated) = stated
        && r.source != Source::Faa
        && shifts > 0.0
        && r.length < stated
        && off(r.length, stated)
        && (r.length + shifts - stated).abs() <= THRESHOLDS_M
    {
        // The ends given are the landing thresholds.
        let [p, q] = r.ends;
        let along = |t: f64| [p[0] + (q[0] - p[0]) * t, wrap(p[1] + wrap(q[1] - p[1]) * t)];
        r.ends = [along(-r.displaced[0] / r.length), along(1.0 + r.displaced[1] / r.length)];
        r.length = distance(r.ends[0], r.ends[1]);
        count(counts, "(mended) runway: ends were its landing thresholds");
    }
    let [north, east] = vector(r.ends[0], r.ends[1]);
    r.course = (math::atan2(east, north) / DEG).rem_euclid(360.0);
    if r.length < SHORTEST_M {
        return Some("shorter than 150 m");
    }
    if r.length > LONGEST_M {
        return Some("longer than 5,600 m");
    }
    if stated.is_some_and(|stated| off(r.length, stated)) {
        return Some("its ends disagree with its stated length");
    }
    if r.displaced.iter().any(|d| *d >= 0.5 * r.length) {
        return Some("a displaced threshold past its middle");
    }
    let middle = middle(r.ends);
    if let Some(number) = number(first) {
        let variation =
            MagneticModel::bundled().variation_degrees(middle[0] * DEG, middle[1] * DEG, 0.0, YEAR);
        let number = number * 10.0;
        if apart(r.course, number).min(apart(r.course - variation, number)) > NUMBER_OFF_DEG {
            return Some("its ends disagree with its number");
        }
    }
    (distance(airports.stated[&r.ident].0, middle) > FAR_M).then_some("over 10 km from its airport")
}

/// The rules that need the ground. What passes has its heights and its clear finals.
pub fn grounded(
    airports: &Airports,
    rows: Vec<Candidate>,
    ground: &GroundTable,
    geoid: &Geoid,
    counts: &mut Counts,
) -> Result<Vec<Candidate>, String> {
    let mut kept = Vec::new();
    for mut r in rows {
        let said = ground.get(&r.key()).ok_or_else(|| format!("no ground for {:?}", r.key()))?;
        let raise = geoid.sample(r.ends[0][0] * DEG, r.ends[0][1] * DEG);
        let [a, b] = said.ends;
        let runway_like = said.rough <= ROUGH_M && (b - a).abs() / r.length <= STEEP;
        let field = airports.stated[&r.ident].1;
        let why = if let [Some(near), Some(far)] = r.stated_heights {
            let miss = |raise: f64| (near + raise - a).abs().max((far + raise - b).abs());
            r.raised = said.arctic && miss(raise) < miss(0.0);
            let raise = if r.raised { raise } else { 0.0 };
            // Ground under the sea can be the sea bed's, from a survey that has the land wrong.
            let drowned = a.min(b) - raise < 0.0 && near.min(far) > 0.0;
            if runway_like && miss(raise) > GROUND_WRONG_M {
                Some("its stated elevations are over 100 m from the ground")
            } else if runway_like && miss(raise) > GROUND_OFF_M && !drowned {
                r.heights = [a - raise, b - raise];
                r.estimated_heights = true;
                count(
                    counts,
                    "(mended) runway: stated elevations 30 to 100 m from the ground, the ground's used",
                );
                None
            } else if (far - near).abs() / r.length > STEEP
                && !(said.rough <= ROUGH_M && miss(raise) <= GROUND_OFF_M)
            {
                Some("steeper than 5%, and the ground disagrees")
            } else {
                r.heights = [near, far];
                None
            }
        } else {
            r.raised = said.arctic;
            let raise = if r.raised { raise } else { 0.0 };
            if !runway_like {
                Some("no elevations, and the ground isn't a runway's")
            } else if field.is_some_and(|field| ((a + b) / 2.0 - raise - field).abs() > GROUND_WRONG_M) {
                Some("no elevations, and the ground is over 100 m from the airport's")
            } else {
                r.heights = [a - raise, b - raise];
                r.estimated_heights = true;
                count(counts, "(mended) runway: no elevations, the ground's used");
                None
            }
        };
        if let Some(why) = why {
            count(counts, &format!("runway: {why}"));
            continue;
        }
        r.finals = std::array::from_fn(|end| {
            said.needs[end].iter().take_while(|need| **need <= r.heights[end]).count() as u8
        });
        kept.push(r);
    }
    Ok(kept)
}

/// Of two rows that are one strip, drops the worse: the smaller airport's, then OurAirports'
/// before the FAA's, then the shorter, then the later by name.
pub fn apart_from_each_other(
    airports: &Airports,
    rows: Vec<Candidate>,
    counts: &mut Counts,
) -> Vec<Candidate> {
    let rank = |r: &Candidate| {
        let kind = airports.rows[&r.ident].kind;
        (kind, r.source == Source::OurAirports, -(nearest(r.length) as i64), r.key())
    };
    let cell = |r: &Candidate| middle(r.ends).map(|v| (v * 20.0).floor() as i32);
    let mut grid: HashMap<[i32; 2], Vec<&Candidate>> = HashMap::new();
    for r in &rows {
        grid.entry(cell(r)).or_default().push(r);
    }
    let mut drop: BTreeSet<(String, String)> = BTreeSet::new();
    for r in &rows {
        let [i, j] = cell(r);
        let around = (-1..=1).flat_map(|di| (-1..=1).map(move |dj| [i + di, j + dj]));
        for other in around.filter_map(|cell| grid.get(&cell)).flatten() {
            if std::ptr::eq(*other, r) || rank(other) < rank(r) {
                continue;
            }
            if apart(r.course, other.course).min(apart(r.course, other.course + 180.0)) > 5.0 {
                continue;
            }
            let (sin, cos) = (math::sin(r.course * DEG), math::cos(r.course * DEG));
            let [p, q] = other.ends.map(|end| {
                let [n, e] = vector(r.ends[0], end);
                (n * cos + e * sin, e * cos - n * sin)
            });
            let together = p.0.max(q.0).min(r.length) - p.0.min(q.0).max(0.0);
            let beside = p.1.abs().max(q.1.abs());
            let width = r.width_ft.filter(|w| *w > 0.0).unwrap_or(60.0) * FOOT;
            if together > 0.5 * r.length.min(other.length) && beside < (width / 2.0).max(15.0) {
                drop.insert(other.key());
            }
        }
    }
    *counts.entry("runway: another runway's strip".to_owned()).or_default() += drop.len() as u64;
    rows.into_iter().filter(|r| !drop.contains(&r.key())).collect()
}

/// The database: every airport with a runway, and the large and medium ones without.
pub fn table(
    airports: Airports,
    rows: Vec<Candidate>,
    sources: &Sources,
    geoid: &Geoid,
    counts: &mut Counts,
) -> Table {
    let mut airports = airports.rows;
    for r in rows {
        let width = r.width_ft.filter(|w| WIDTHS_FT.contains(w)).map(|w| w * FOOT);
        if width.is_none() {
            count(counts, "(mended) runway: no usable width, 18 m used");
        }
        let decimetres = |m: f64| nearest(m * 10.0);
        let ends = r.ends.map(|end| end.map(|v| nearest(v * 1e7) as i32));
        airports.get_mut(&r.ident).expect("a runway's airport").runways.push(RunwayRow {
            geoid: ends.map(|end| {
                let [lat, lon] = end.map(|v| f64::from(v) / 1e7 * DEG);
                nearest(geoid.sample(lat, lon) * 100.0) as i16
            }),
            ends,
            ids: r.ids,
            heights: r.heights.map(|m| decimetres(m) as i32),
            width: decimetres(width.unwrap_or(WIDTH_M)) as u16,
            displaced: r.displaced.map(|m| decimetres(m) as u16),
            surface: r.surface.expect("not on water"),
            edge: r.edge,
            estimated_heights: r.estimated_heights,
            estimated_width: width.is_none(),
            raised: r.raised,
            finals: r.finals,
            fixtures: r.fixtures,
        });
    }
    airports.retain(|_, a| !a.runways.is_empty() || a.kind != Kind::Small);
    for a in airports.values_mut() {
        a.runways.sort_by(|a, b| a.ids.cmp(&b.ids));
    }
    let used: HashSet<&str> = airports.values().map(|a| a.country.as_str()).collect();
    let countries = (sources.countries.rows())
        .filter(|c| used.contains(c.text("code")))
        .map(|c| (c.text("code").to_owned(), c.text("name").to_owned()))
        .collect();
    Table { countries, airports: airports.into_values().collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surfaces_are_read_from_many_spellings() {
        for (text, is) in [
            ("ASPH-G", Some(Surface::Asphalt)),
            ("asphalt/concrete", Some(Surface::Asphalt)),
            ("CONC", Some(Surface::Concrete)),
            ("Turf-F", Some(Surface::Grass)),
            ("GRAVEL AND DIRT", Some(Surface::Gravel)),
            ("GRE", Some(Surface::Unpaved)),
            ("Hard Sand", Some(Surface::Dirt)),
            ("snow", Some(Surface::Snow)),
            ("WATER", None),
            ("", Some(Surface::Unknown)),
            ("mystery", Some(Surface::Unknown)),
        ] {
            assert_eq!(surface(text), is, "{text}");
        }
    }

    #[test]
    fn names_and_numbers() {
        assert_eq!(["09L", "9L", "00", "N", "0", "36"].map(plain), ["9L", "9L", "0", "N", "0", "36"]);
        assert_eq!(number("09L"), Some(9.0));
        assert_eq!(number("36"), Some(36.0));
        for none in ["N", "163", "37", "00", ""] {
            assert_eq!(number(none), None, "{none}");
        }
        assert_eq!(title("SUNTRAX AIR"), "Suntrax Air");
    }

    #[test]
    fn a_vector_crosses_the_antimeridian_the_short_way() {
        let [north, east] = vector([0.0, 179.99], [0.0, -179.99]);
        assert!(north.abs() < 1e-9 && (east - 2_226.4).abs() < 0.1, "{east}");
        assert!((middle([[0.0, 179.98], [2.0, -179.96]])[1] + 179.99).abs() < 1e-9);
    }

    #[test]
    fn ground_under_the_sea_never_replaces_stated_heights_over_it() {
        use super::super::ground::Ground;
        let geoid = Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).unwrap();
        // A runway's stated heights and its ground's over the sea to the heights it's given, and
        // whether they're the ground's. ArcticDEM's ground has the geoid's height on it.
        let given = |at: Point, arctic: bool, stated: [f64; 2], sea: [f64; 2]| {
            let on = if arctic { geoid.sample(at[0] * DEG, at[1] * DEG) } else { 0.0 };
            let row = Candidate {
                ends: [at, [at[0] + 0.01, at[1]]],
                length: 1_000.0,
                stated_heights: stated.map(Some),
                ..Candidate::blank()
            };
            let airports =
                Airports { rows: BTreeMap::new(), stated: HashMap::from([(String::new(), (at, None))]) };
            let said =
                Ground { ends: sea.map(|h| h + on), rough: 0.2, arctic, needs: [[f64::INFINITY; 3]; 2] };
            let ground = BTreeMap::from([(row.key(), said)]);
            let kept = grounded(&airports, vec![row], &ground, &geoid, &mut Counts::new()).unwrap();
            assert_eq!((kept.len(), kept[0].raised), (1, arctic), "{stated:?} {sea:?}");
            (kept[0].heights.map(|h| (h * 100.0).round() / 100.0), kept[0].estimated_heights)
        };
        let maniitsoq = [65.41, -52.94];
        let stated = [25.6, 27.13];
        assert_eq!(given(maniitsoq, false, stated, [-8.6, -11.67]), (stated, false));
        // One end is enough, and ground just over the sea is still used.
        assert_eq!(given(maniitsoq, false, [31.0; 2], [-0.01, 0.5]), ([31.0; 2], false));
        assert_eq!(given(maniitsoq, false, [31.0; 2], [0.01, 0.5]), ([0.01, 0.5], true));
        // Some airports are under the sea.
        assert_eq!(given(maniitsoq, false, [-2.0, 1.0], [-40.0; 2]), ([-40.0; 2], true));
        assert_eq!(given(maniitsoq, false, [0.0, 1.0], [-40.0; 2]), ([-40.0; 2], true));
        // The geoid is some 75 m over the ellipsoid here and some 100 m under it there. It comes
        // off before the ground is called under the sea.
        assert_eq!(given([-6.0, 145.0], true, [10.0; 2], [-21.0; 2]), ([10.0; 2], false));
        assert_eq!(given([5.0, 79.0], true, [40.0; 2], [5.0; 2]), ([5.0; 2], true));
    }
}
