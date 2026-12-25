//! The airport database's file, written by `cargo xtask airports` and read here: columns, so
//! alike values lie together, then deflated. Coordinates are in 1e-7 degrees (about 1 cm),
//! heights and lengths in decimetres.

use std::collections::BTreeMap;
use std::io::{Read, Write};

use crate::dress::Surface;
use crate::error::WorldError;

const MAGIC: &[u8; 8] = b"VFSAIR01";
/// More than the file can ever need to unpack to: a damaged one can't ask for more.
const MOST_BYTES: u64 = 16 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Large,
    Medium,
    Small,
}

/// An airport's row. One with no runways is known, and can't be flown from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AirportRow {
    pub ident: String,
    pub icao: String,
    pub iata: String,
    pub gps: String,
    pub local: String,
    pub name: String,
    pub city: String,
    /// Its country's two-letter code.
    pub country: String,
    pub kind: Kind,
    pub at: [i32; 2],
    /// Its stated elevation, decimetres.
    pub elevation: Option<i32>,
    /// Its beacon's lens colors, as the FAA codes them; "-" where nobody says.
    pub beacon: String,
    pub runways: Vec<RunwayRow>,
}

/// A runway's row: both ends, in the order of its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunwayRow {
    pub ids: [String; 2],
    /// Each end's latitude and longitude.
    pub ends: [[i32; 2]; 2],
    /// Each end's height over the sea.
    pub heights: [i32; 2],
    pub width: u16,
    pub displaced: [u16; 2],
    /// The geoid's height at each end, centimetres.
    pub geoid: [i16; 2],
    pub surface: Surface,
    /// The FAA's edge light code, or "1" or "0" (`Dress::new`).
    pub edge: String,
    pub estimated_heights: bool,
    pub estimated_width: bool,
    /// Its ground, as the elevation tiles have it, stands off by the geoid's height.
    pub raised: bool,
    /// Nautical miles of clear final to each end.
    pub finals: [u8; 2],
    /// Each end's `Fixtures`.
    pub fixtures: [String; 2],
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Table {
    /// By ident.
    pub airports: Vec<AirportRow>,
    /// Country names by code.
    pub countries: BTreeMap<String, String>,
}

/// A column that is one of few values, as an index into them.
struct Words(Vec<String>);

impl Words {
    fn of<'a>(all: impl Iterator<Item = &'a String>) -> Self {
        let mut words: Vec<String> = all.cloned().collect();
        words.sort_unstable();
        words.dedup();
        Self(words)
    }
    fn index(&self, word: &String) -> u16 {
        u16::try_from(self.0.binary_search(word).expect("a word of the column")).expect("few words")
    }
}

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn count(&mut self, n: usize) {
        self.0.extend(u32::try_from(n).expect("a small table").to_le_bytes());
    }
    fn text<'a>(&mut self, lines: impl Iterator<Item = &'a str>) {
        let mut all = String::new();
        for line in lines {
            assert!(!line.contains('\n'), "a line break in {line:?}");
            all.push_str(line);
            all.push('\n');
        }
        self.count(all.len());
        self.0.extend(all.bytes());
    }
    /// Values with their like bytes together, which deflates better.
    fn column<const N: usize>(&mut self, values: impl Iterator<Item = [u8; N]> + Clone) {
        for byte in 0..N {
            self.0.extend(values.clone().map(|v| v[byte]));
        }
    }
}

struct In<'a>(&'a [u8]);

impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], WorldError> {
        let (taken, rest) = self.0.split_at_checked(n).ok_or(BAD)?;
        self.0 = rest;
        Ok(taken)
    }
    fn count(&mut self) -> Result<usize, WorldError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().map_err(|_| BAD)?) as usize)
    }
    fn text(&mut self) -> Result<Vec<&'a str>, WorldError> {
        let n = self.count()?;
        let all = std::str::from_utf8(self.take(n)?).map_err(|_| BAD)?;
        if all.is_empty() {
            return Ok(Vec::new());
        }
        Ok(all.strip_suffix('\n').ok_or(BAD)?.split('\n').collect())
    }
    fn lines(&mut self, n: usize) -> Result<std::vec::IntoIter<&'a str>, WorldError> {
        let lines = self.text()?;
        if lines.len() == n { Ok(lines.into_iter()) } else { Err(BAD) }
    }
    fn column<const N: usize>(&mut self, n: usize) -> Result<Vec<[u8; N]>, WorldError> {
        let bytes = self.take(n.checked_mul(N).ok_or(BAD)?)?;
        Ok((0..n).map(|i| std::array::from_fn(|byte| bytes[byte * n + i])).collect())
    }
    fn i32s(&mut self, n: usize) -> Result<Vec<i32>, WorldError> {
        Ok(self.column(n)?.into_iter().map(i32::from_le_bytes).collect())
    }
    fn u16s(&mut self, n: usize) -> Result<Vec<u16>, WorldError> {
        Ok(self.column(n)?.into_iter().map(u16::from_le_bytes).collect())
    }
}

const BAD: WorldError = WorldError::Airports("the file is damaged");

impl Table {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Out::default();
        let a = &self.airports;
        out.count(a.len());
        let fields: [fn(&AirportRow) -> &String; 9] = [
            |r| &r.ident,
            |r| &r.icao,
            |r| &r.iata,
            |r| &r.gps,
            |r| &r.local,
            |r| &r.name,
            |r| &r.city,
            |r| &r.country,
            |r| &r.beacon,
        ];
        for field in fields {
            out.text(a.iter().map(|r| field(r).as_str()));
        }
        out.column(a.iter().map(|r| [r.kind as u8]));
        out.column(a.iter().map(|r| r.at[0].to_le_bytes()));
        out.column(a.iter().map(|r| r.at[1].to_le_bytes()));
        out.column(a.iter().map(|r| r.elevation.unwrap_or(i32::MIN).to_le_bytes()));
        out.column(a.iter().map(|r| [u8::try_from(r.runways.len()).expect("few runways")]));

        let r: Vec<&RunwayRow> = a.iter().flat_map(|a| &a.runways).collect();
        let r = || r.iter().copied();
        out.text(r().map(|r| r.ids[0].as_str()));
        out.text(r().map(|r| r.ids[1].as_str()));
        for i in 0..2 {
            out.column(r().map(move |r| r.ends[0][i].to_le_bytes()));
            out.column(r().map(move |r| r.ends[1][i].wrapping_sub(r.ends[0][i]).to_le_bytes()));
        }
        out.column(r().map(|r| r.heights[0].to_le_bytes()));
        out.column(r().map(|r| (r.heights[1] - r.heights[0]).to_le_bytes()));
        out.column(r().map(|r| r.width.to_le_bytes()));
        for i in 0..2 {
            out.column(r().map(move |r| r.displaced[i].to_le_bytes()));
            out.column(r().map(move |r| r.geoid[i].to_le_bytes()));
        }
        out.column(r().map(|r| {
            let marks = [r.estimated_heights, r.estimated_width, r.raised];
            let marks = marks.iter().enumerate().fold(0, |all, (i, &on)| all | u8::from(on) << i);
            [r.surface as u8, marks, r.finals[0] | r.finals[1] << 4]
        }));
        let edges = Words::of(r().map(|r| &r.edge));
        out.text(edges.0.iter().map(String::as_str));
        out.column(r().map(|r| edges.index(&r.edge).to_le_bytes()));
        let fixtures = Words::of(r().flat_map(|r| &r.fixtures));
        out.text(fixtures.0.iter().map(String::as_str));
        for i in 0..2 {
            out.column(r().map(|r| fixtures.index(&r.fixtures[i]).to_le_bytes()));
        }
        out.text(self.countries.iter().flat_map(|(code, name)| [code.as_str(), name.as_str()]));

        let mut packed = MAGIC.to_vec();
        let mut deflate = flate2::write::ZlibEncoder::new(&mut packed, flate2::Compression::best());
        deflate.write_all(&out.0).and_then(|()| deflate.finish()).expect("writing to memory");
        packed
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WorldError> {
        let packed = bytes.strip_prefix(MAGIC.as_slice()).ok_or(BAD)?;
        let mut raw = Vec::with_capacity(2 << 20);
        flate2::read::ZlibDecoder::new(packed).take(MOST_BYTES).read_to_end(&mut raw).map_err(|_| BAD)?;
        let mut from = In(&raw);
        let n = from.count()?;
        let mut words = Vec::new();
        for _ in 0..9 {
            words.push(from.lines(n)?);
        }
        let kinds = from.column::<1>(n)?;
        let (lat, lon, elevation) = (from.i32s(n)?, from.i32s(n)?, from.i32s(n)?);
        let counts = from.column::<1>(n)?;
        let total = counts.iter().map(|c| usize::from(c[0])).sum();
        let mut runways = Self::decode_runways(&mut from, total)?.into_iter();
        let pairs = from.text()?;
        if !from.0.is_empty() || pairs.len() % 2 != 0 {
            return Err(BAD);
        }
        let countries =
            pairs.as_chunks::<2>().0.iter().map(|[c, n]| ((*c).to_owned(), (*n).to_owned())).collect();
        let mut airports = Vec::with_capacity(n);
        for i in 0..n {
            let mut word = words.iter_mut().map(|column| column.next().unwrap_or("").to_owned());
            let mut word = || word.next().unwrap_or_default();
            airports.push(AirportRow {
                ident: word(),
                icao: word(),
                iata: word(),
                gps: word(),
                local: word(),
                name: word(),
                city: word(),
                country: word(),
                beacon: word(),
                kind: match kinds[i][0] {
                    0 => Kind::Large,
                    1 => Kind::Medium,
                    2 => Kind::Small,
                    _ => return Err(BAD),
                },
                at: [lat[i], lon[i]],
                elevation: (elevation[i] != i32::MIN).then_some(elevation[i]),
                runways: runways.by_ref().take(usize::from(counts[i][0])).collect(),
            });
        }
        Ok(Self { airports, countries })
    }

    fn decode_runways(from: &mut In, n: usize) -> Result<Vec<RunwayRow>, WorldError> {
        let (mut near, mut far) = (from.lines(n)?, from.lines(n)?);
        let (lat, dlat, lon, dlon) = (from.i32s(n)?, from.i32s(n)?, from.i32s(n)?, from.i32s(n)?);
        let (height, rise, width) = (from.i32s(n)?, from.i32s(n)?, from.u16s(n)?);
        let (shift0, geoid0) = (from.u16s(n)?, from.column::<2>(n)?);
        let (shift1, geoid1) = (from.u16s(n)?, from.column::<2>(n)?);
        let marks = from.column::<3>(n)?;
        let edges = from.text()?;
        let edge = from.u16s(n)?;
        let fixtures = from.text()?;
        let (fixed0, fixed1) = (from.u16s(n)?, from.u16s(n)?);
        let word = |words: &[&str], i: u16| words.get(usize::from(i)).map(|w| (*w).to_owned()).ok_or(BAD);
        (0..n)
            .map(|i| {
                let [surface, bits, finals] = marks[i];
                Ok(RunwayRow {
                    ids: [near.next().ok_or(BAD)?.to_owned(), far.next().ok_or(BAD)?.to_owned()],
                    ends: [[lat[i], lon[i]], [lat[i].wrapping_add(dlat[i]), lon[i].wrapping_add(dlon[i])]],
                    heights: [height[i], height[i].wrapping_add(rise[i])],
                    width: width[i],
                    displaced: [shift0[i], shift1[i]],
                    geoid: [i16::from_le_bytes(geoid0[i]), i16::from_le_bytes(geoid1[i])],
                    surface: *Surface::ALL.get(usize::from(surface)).ok_or(BAD)?,
                    edge: word(&edges, edge[i])?,
                    estimated_heights: bits & 1 != 0,
                    estimated_width: bits & 2 != 0,
                    raised: bits & 4 != 0,
                    finals: [finals & 15, finals >> 4],
                    fixtures: [word(&fixtures, fixed0[i])?, word(&fixtures, fixed1[i])?],
                })
            })
            .collect()
    }
}

/// `packed`, a zip entry's raw deflate stream, unpacked to its stated `size`: for the recipe,
/// which has the FAA's and NOAA's files in zips.
pub fn inflate(packed: &[u8], size: usize) -> Result<Vec<u8>, WorldError> {
    let mut out = Vec::with_capacity(size);
    flate2::read::DeflateDecoder::new(packed).take(size as u64 + 1).read_to_end(&mut out)?;
    if out.len() == size { Ok(out) } else { Err(WorldError::Airports("a zip entry of the wrong size")) }
}

/// A gzip file's contents, and contents as one, with nothing in its header that changes from run
/// to run.
pub fn gunzip(packed: &[u8]) -> Result<Vec<u8>, WorldError> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(packed).take(MOST_BYTES).read_to_end(&mut out)?;
    Ok(out)
}

pub fn gzip(bytes: &[u8]) -> Result<Vec<u8>, WorldError> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    gz.write_all(bytes)?;
    Ok(gz.finish()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(ident: &str, runways: usize) -> AirportRow {
        let runway = |i: usize| RunwayRow {
            ids: ["09".to_owned(), "27L".to_owned()],
            ends: [[-855_000_000, 1_799_999_999], [899, -1_799_999_998]],
            heights: [-4_300, 41_000 + i as i32],
            width: 457,
            displaced: [0, 7_148],
            geoid: [-10_600, 8_500],
            surface: Surface::ALL[i % 8],
            edge: ["-", "HIGH", "1"][i % 3].to_owned(),
            estimated_heights: i.is_multiple_of(2),
            estimated_width: i.is_multiple_of(3),
            raised: i.is_multiple_of(5),
            finals: [i as u8 % 4, 3],
            fixtures: [String::new(), "PIR|P4L|3|MALSR||Y|Y".to_owned()],
        };
        AirportRow {
            ident: ident.to_owned(),
            icao: String::new(),
            iata: "FAE".to_owned(),
            gps: String::new(),
            local: String::new(),
            name: "Vágar — ท่าอากาศยาน".to_owned(),
            city: String::new(),
            country: "FO".to_owned(),
            kind: Kind::Medium,
            at: [620_632_560, -72_757_820],
            elevation: (runways > 0).then_some(-3_860),
            beacon: "-".to_owned(),
            runways: (0..runways).map(runway).collect(),
        }
    }

    #[test]
    fn a_table_reads_back_as_written() {
        let countries = [("FO".to_owned(), "Faroe Islands".to_owned())].into();
        let table = Table { airports: vec![row("A", 0), row("B", 30), row("C", 1)], countries };
        assert_eq!(Table::decode(&table.encode()).unwrap(), table);
        assert_eq!(Table::decode(&Table::default().encode()).unwrap(), Table::default());
    }

    #[test]
    fn a_damaged_file_is_an_error_and_never_a_panic() {
        let whole = Table { airports: vec![row("A", 3)], countries: BTreeMap::new() }.encode();
        for cut in 0..whole.len() {
            assert!(Table::decode(&whole[..cut]).is_err(), "cut at {cut}");
        }
        for at in 0..whole.len() {
            let mut hurt = whole.clone();
            hurt[at] ^= 0x15;
            let _ = Table::decode(&hurt);
        }
    }

    #[test]
    fn gzip_and_back() {
        let packed = gzip(b"ground").unwrap();
        assert_eq!(gunzip(&packed).unwrap(), b"ground");
        assert_eq!(packed, gzip(b"ground").unwrap());
        assert_eq!(&packed[4..8], &[0; 4], "a date in the header");
    }
}
