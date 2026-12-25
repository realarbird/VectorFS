//! Every airport with a usable runway, and the larger ones without, from a database the app
//! carries (docs/design/m8-every-airport.md). It's read once, when it's first asked for.

pub mod table;

use std::cmp::Reverse;
use std::sync::OnceLock;

use vfs_core::geodesy::{WGS84_A, WGS84_E2};
use vfs_core::math::DEG;

use crate::airports::{Airport, Runway, airports};
use crate::dress::{Dress, Fixtures};
use table::{AirportRow, RunwayRow, Table};

static DATABASE: &[u8] = include_bytes!("../data/airports/airports.bin");

/// The mean radius distances are measured on, metres. The flattening moves them by at most 0.6%.
const EARTH_M: f64 = 6_371_008.8;

/// The airports, by ident.
pub struct Catalogue {
    table: Table,
    places: Vec<Place>,
}

/// A runway end as the app draws it: where it is and the other end, latitude and longitude in
/// radians, its height over the sea, and how far in its threshold is, metres.
pub(crate) struct RunwayEnd {
    pub near: (f64, f64),
    pub far: (f64, f64),
    pub elevation: f64,
    pub displaced: f64,
    /// The height of the pavement there as surveyed.
    pub surveyed: f64,
}

/// What finding an airport needs, worked out once.
struct Place {
    /// Its name, city and country in `fold`'s letters, each word after a space.
    text: String,
    /// Where in `text` the name ends, and the city.
    ends: [usize; 2],
    /// Its unit vector from the Earth's middle.
    up: [f64; 3],
    /// Its longest runway, metres; none is 0.
    longest: u32,
}

/// One airport of the catalogue.
#[derive(Clone, Copy)]
pub struct Entry<'a> {
    catalogue: &'a Catalogue,
    pub index: usize,
}

impl std::fmt::Debug for Entry<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.row().ident, self.row().name)
    }
}

/// The catalogue, read on the first call.
pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(Catalogue::read)
}

impl Catalogue {
    /// Reads the database afresh, for what times it; the app shares `catalogue()`.
    pub fn read() -> Self {
        Self::new(Table::decode(DATABASE).expect("the bundled database is as the recipe made it"))
    }

    fn new(table: Table) -> Self {
        let places = (table.airports.iter())
            .map(|row| {
                let mut text = String::new();
                fold(&row.name, &mut text);
                let name = text.len();
                fold(&row.city, &mut text);
                let city = text.len();
                fold(table.countries.get(&row.country).map_or("", String::as_str), &mut text);
                let longest = row.runways.iter().map(length).max().unwrap_or(0);
                Place { text, ends: [name, city], up: up(radians(row.at)), longest }
            })
            .collect();
        Self { table, places }
    }

    pub fn len(&self) -> usize {
        self.places.len()
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    pub fn entries(&self) -> impl ExactSizeIterator<Item = Entry<'_>> {
        (0..self.len()).map(|index| self.entry(index))
    }

    fn entry(&self, index: usize) -> Entry<'_> {
        Entry { catalogue: self, index }
    }

    /// The airport `ident` names here.
    fn by_ident(&self, ident: &str) -> Option<Entry<'_>> {
        let found = self.table.airports.binary_search_by(|row| row.ident.as_str().cmp(ident)).ok()?;
        Some(self.entry(found))
    }

    /// The runway end `end` of the airport `ident` names. Its length and bearing aren't worked out:
    /// that's most of what a `Runway` takes, and what stands by a runway has no use for them.
    pub(crate) fn end(&self, ident: &str, end: &str) -> Option<RunwayEnd> {
        let row = self.by_ident(ident)?.row();
        let (runway, side) =
            row.runways.iter().find_map(|r| Some((r, r.ids.iter().position(|id| same_end(id, end))?)))?;
        let surveyed = f64::from(runway.heights[side]) / 10.0;
        Some(match typed(ident) {
            Some(airport) => {
                let r = airport.runways.iter().find(|r| same_end(&r.id, end))?;
                RunwayEnd {
                    near: (r.lat, r.lon),
                    far: (r.end_lat, r.end_lon),
                    elevation: r.elevation,
                    displaced: r.displaced.unwrap_or(0.0),
                    surveyed,
                }
            }
            None => RunwayEnd {
                near: radians(runway.ends[side]),
                far: radians(runway.ends[1 - side]),
                elevation: height(runway, side),
                displaced: f64::from(runway.displaced[side]) / 10.0,
                surveyed,
            },
        })
    }

    /// The airport with exactly this code: its ident, else its ICAO, IATA, local or GPS code.
    /// Case and the space around it don't matter.
    pub fn by_exact_code(&self, code: &str) -> Option<Entry<'_>> {
        let code = code.trim().to_uppercase();
        if code.is_empty() {
            return None;
        }
        let ranked =
            |e: Entry| e.code_rank(&code).filter(|rank| *rank < 4).map(|r| (r, e.row().kind, e.index));
        self.entries().filter_map(ranked).min().map(|(.., index)| self.entry(index))
    }

    /// The name of the country with the two-letter `code`, or the code where nobody has one.
    pub fn country<'a>(&'a self, code: &'a str) -> &'a str {
        self.table.countries.get(code).map_or(code, String::as_str)
    }

    /// The airports `query` finds, best first and at most `limit`: a code, words of a name, city
    /// or country, or coordinates. An empty one finds nothing.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Entry<'_>> {
        if let Some((lat, lon)) = coordinates(query) {
            return self.nearest(lat, lon, limit).into_iter().map(|(entry, _)| entry).collect();
        }
        let code = query.trim().to_uppercase();
        let mut words = String::new();
        fold(query, &mut words);
        // Each with the space before it, which only a word's start has.
        let words: Vec<String> = words.split_whitespace().map(|w| format!(" {w}")).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<_> = (self.entries())
            .filter_map(|e| {
                let (rank, place) = match e.code_rank(&code) {
                    Some(rank) => (rank, 0),
                    None => self.places[e.index].rank(&words)?,
                };
                Some((rank, e.row().kind, place, Reverse(self.places[e.index].longest), e.index))
            })
            .collect();
        if found.len() > limit {
            found.select_nth_unstable(limit);
            found.truncate(limit);
        }
        found.sort_unstable();
        found.into_iter().map(|(.., index)| self.entry(index)).collect()
    }

    /// The airports nearest a point (radians), nearest first, and how far each is, metres.
    pub fn nearest(&self, lat: f64, lon: f64, limit: usize) -> Vec<(Entry<'_>, f64)> {
        self.nearest_of(lat, lon, limit, |_| true)
    }

    /// `nearest`, among those `wanted`.
    pub fn nearest_of(
        &self,
        lat: f64,
        lon: f64,
        limit: usize,
        wanted: impl Fn(Entry) -> bool,
    ) -> Vec<(Entry<'_>, f64)> {
        let here = up((lat, lon));
        let mut found: Vec<(f64, usize)> = (self.entries())
            .filter(|e| wanted(*e))
            .map(|e| {
                // The chord, which loses nothing close by as the cosine would.
                let [x, y, z] = std::array::from_fn(|i| self.places[e.index].up[i] - here[i]);
                (x * x + y * y + z * z, e.index)
            })
            .collect();
        let order = |a: &(f64, usize), b: &(f64, usize)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
        if found.len() > limit {
            found.select_nth_unstable_by(limit, order);
            found.truncate(limit);
        }
        found.sort_unstable_by(order);
        let metres = |chord2: f64| 2.0 * EARTH_M * (0.5 * chord2.sqrt()).min(1.0).asin();
        found.into_iter().map(|(chord2, index)| (self.entry(index), metres(chord2))).collect()
    }
}

impl Place {
    /// How well this place's words fit `words`, each with a space before it: 5 where all start
    /// words here and 6 where all are only somewhere in them, then 0 where the name alone has them
    /// all, 1 the name and city, and 2 the country too.
    fn rank(&self, words: &[String]) -> Option<(u8, u8)> {
        let within = |text: &str, rank: u8| {
            words.iter().all(|w| text.contains(if rank == 5 { w.as_str() } else { &w[1..] }))
        };
        let texts = [&self.text[..self.ends[0]], &self.text[..self.ends[1]], self.text.as_str()];
        let rank = if within(texts[2], 5) {
            5
        } else if within(texts[2], 6) {
            6
        } else {
            return None;
        };
        let place = texts.iter().position(|text| within(text, rank)).expect("the last one has them");
        Some((rank, place as u8))
    }
}

impl<'a> Entry<'a> {
    pub fn row(self) -> &'a AirportRow {
        &self.catalogue.table.airports[self.index]
    }

    /// How `code` (upper case) fits this airport's codes: 0 its ident, 1 its ICAO, 2 its IATA, 3
    /// its local or GPS code, 4 the start of one of them.
    fn code_rank(self, code: &str) -> Option<u8> {
        let row = self.row();
        let codes = [&row.ident, &row.icao, &row.iata, &row.local, &row.gps];
        match codes.iter().position(|c| *c == code) {
            Some(place) => Some(place.min(3) as u8),
            None => codes.iter().any(|c| c.starts_with(code)).then_some(4),
        }
    }

    /// The code it goes by: its ICAO code, or the ident where it has none of its own.
    pub fn code(self) -> &'a str {
        let row = self.row();
        let own = !row.icao.is_empty()
            && self.catalogue.by_ident(&row.icao).is_none_or(|other| other.index == self.index);
        if own { &row.icao } else { &row.ident }
    }

    pub fn country(self) -> &'a str {
        self.catalogue.country(&self.row().country)
    }

    /// Its latitude and longitude, radians.
    pub fn position(self) -> (f64, f64) {
        radians(self.row().at)
    }

    /// Whether it has a runway to fly from.
    pub fn usable(self) -> bool {
        !self.row().runways.is_empty()
    }

    /// The airport as the app flies it, or none where no runway of it is usable. The six typed-in
    /// airports are theirs (`airport_data.rs`).
    pub fn airport(self) -> Option<Airport> {
        let row = self.row();
        if let Some(typed) = typed(&row.ident) {
            return Some(typed.clone());
        }
        let runways: Vec<Runway> = row.runways.iter().flat_map(ends).collect();
        let first = runways.first()?;
        // On raised ground its stated elevation is raised with it, as its runways are.
        let raised = row.runways[0].raised;
        let raise = if raised { first.undulation.unwrap_or(0.0) } else { 0.0 };
        let elevation = row.elevation.map_or(first.elevation, |dm| f64::from(dm) / 10.0 + raise);
        let (lat, lon) = self.position();
        Some(Airport { icao: self.code().to_owned(), name: row.name.clone(), lat, lon, elevation, runways })
    }
}

/// Whether two names are one runway end's: the typed-in Los Angeles has "6L" for "06L".
pub(crate) fn same_end(a: &str, b: &str) -> bool {
    a.trim_start_matches('0') == b.trim_start_matches('0')
}

/// The typed-in airport `ident` names.
fn typed(ident: &str) -> Option<&'static Airport> {
    // Made once: a search asks for fifty airports at a time.
    static TYPED: OnceLock<Vec<Airport>> = OnceLock::new();
    TYPED.get_or_init(airports).iter().find(|a| a.icao == ident)
}

/// How high the app has a row's runway at `end`, metres over the sea. A raised one's tiles hold
/// heights over the ellipsoid, and the app reads them as over the sea. Until they're corrected the
/// runway goes up or down with its ground.
fn height(row: &RunwayRow, end: usize) -> f64 {
    let raise = if row.raised { f64::from(row.geoid[end]) / 100.0 } else { 0.0 };
    f64::from(row.heights[end]) / 10.0 + raise
}

/// A row's two ends, each as the runway it starts.
fn ends(row: &RunwayRow) -> [Runway; 2] {
    let at = row.ends.map(radians);
    let undulation = row.geoid.map(|cm| f64::from(cm) / 100.0);
    [(0, 1), (1, 0)].map(|(near, far)| {
        let mut runway = Runway::between(at[near], at[far]);
        let fixtures = Fixtures(&row.fixtures[near]);
        let mut dress = Dress::new(row.surface, &row.edge, fixtures, runway.length, row.finals[near]);
        dress.estimated_heights = row.estimated_heights;
        dress.estimated_width = row.estimated_width;
        runway.id.clone_from(&row.ids[near]);
        runway.elevation = height(row, near);
        runway.end_elevation = height(row, far);
        runway.width = f64::from(row.width) / 10.0;
        runway.displaced = Some(f64::from(row.displaced[near]) / 10.0);
        runway.undulation = Some(undulation[near]);
        runway.dress = Some(dress);
        runway
    })
}

fn radians(at: [i32; 2]) -> (f64, f64) {
    let [lat, lon] = at.map(|v| f64::from(v) / 1e7 * DEG);
    (lat, lon)
}

// What follows orders and measures airports for people to read, and nothing flies by it. So it takes
// the platform's mathematics: the simulation's own, the same to the last bit everywhere, takes a
// tenth of a second over them all.

/// A runway's length, whole metres, as `Runway::between` has it.
fn length(row: &RunwayRow) -> u32 {
    let [(lat, lon), (end_lat, end_lon)] = row.ends.map(radians);
    let (sin, cos) = (0.5 * (lat + end_lat)).sin_cos();
    let w = 1.0 - WGS84_E2 * sin * sin;
    let north = (end_lat - lat) * WGS84_A * (1.0 - WGS84_E2) / (w * w.sqrt());
    let east = (end_lon - lon) * WGS84_A / w.sqrt() * cos;
    north.hypot(east) as u32
}

fn up((lat, lon): (f64, f64)) -> [f64; 3] {
    let ((sin, cos), (east, along)) = (lat.sin_cos(), lon.sin_cos());
    [cos * along, cos * east, sin]
}

/// Adds `text`'s words to `out`, each after a space, in lower case without accents. Apostrophes
/// join what they part ("O'Hare" is "ohare"), and anything else between letters parts them.
pub(crate) fn fold(text: &str, out: &mut String) {
    let mut fresh = true;
    for c in text.chars() {
        // An apostrophe, or an accent written after its letter.
        if matches!(c, '\'' | '’' | '‘' | 'ʻ' | '`' | '´' | '\u{300}'..='\u{36f}') {
            continue;
        }
        if !c.is_alphanumeric() {
            fresh = true;
            continue;
        }
        if fresh {
            out.push(' ');
            fresh = false;
        }
        for c in c.to_lowercase() {
            match plain(c) {
                Some(letters) => out.push_str(letters),
                // An accent on its own, as "İ" leaves in lower case.
                None if ('\u{300}'..'\u{370}').contains(&c) => {}
                None => out.push(c),
            }
        }
    }
}

/// An accented lower-case Latin letter without its accent.
fn plain(c: char) -> Option<&'static str> {
    Some(match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ạ'..='ặ' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ə' | 'ẹ'..='ệ' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ỉ' | 'ị' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ọ'..='ợ' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ß' => "ss",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'þ' => "th",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ụ'..='ự' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' | 'ỳ'..='ỹ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

/// "43.6, -110.7" or "43.6N 110.7W" as a latitude and longitude, radians.
fn coordinates(query: &str) -> Option<(f64, f64)> {
    let parts: Vec<&str> = query.split([',', ' ']).filter(|p| !p.is_empty()).collect();
    let [lat, lon] = parts.as_slice() else { return None };
    let read = |part: &str, sides: [char; 2], most: f64| {
        let side = part.chars().last().map(|c| c.to_ascii_uppercase()).filter(|c| sides.contains(c));
        let number = if side.is_some() { &part[..part.len() - 1] } else { part };
        if !number.starts_with(['-', '+', '.', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9']) {
            return None;
        }
        let value: f64 = number.parse().ok()?;
        let value = if side == Some(sides[1]) { -value } else { value };
        (value.abs() <= most).then_some(value * DEG)
    };
    Some((read(lat, ['N', 'S'], 90.0)?, read(lon, ['E', 'W'], 180.0)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_fold_to_plain_letters() {
        for (text, is) in [
            ("São Paulo/Guarulhos–Governor", " sao paulo guarulhos governor"),
            ("Chicago O'Hare", " chicago ohare"),
            ("Łódź  Władysław", " lodz wladyslaw"),
            ("TROMSØ, Ísafjörður", " tromso isafjordur"),
            // The same letters with their accents apart, as macOS writes file names.
            ("Sa\u{303}o Paulo", " sao paulo"),
            ("I\u{301}safjo\u{308}r\u{f0}ur", " isafjordur"),
            ("İstanbul Straße", " istanbul strasse"),
            ("St. Louis", " st louis"),
            ("--", ""),
        ] {
            let mut out = String::new();
            fold(text, &mut out);
            assert_eq!(out, is, "{text}");
        }
    }

    #[test]
    fn a_runway_is_as_long_for_the_order_as_it_is_to_fly() {
        for entry in catalogue().entries().filter(|e| e.usable()) {
            for row in &entry.row().runways {
                let true_length = ends(row)[0].length;
                assert!((f64::from(length(row)) - true_length).abs() <= 1.0, "{entry:?} {true_length}");
            }
        }
    }

    #[test]
    fn coordinates_read_and_names_dont() {
        let near = |query: &str, lat: f64, lon: f64| {
            let (a, b) = coordinates(query).unwrap_or_else(|| panic!("{query}"));
            assert!((a / DEG - lat).abs() < 1e-9 && (b / DEG - lon).abs() < 1e-9, "{query}");
        };
        near("43.6, -110.7", 43.6, -110.7);
        near("43.6n 110.7w", 43.6, -110.7);
        near("33.9S,18.6E", -33.9, 18.6);
        for none in ["91 0", "0 181", "43.6", "1G4", "nan inf", "10 mile", "1 2 3", "n w", "é é", ""] {
            assert_eq!(coordinates(none), None, "{none}");
        }
    }
}
