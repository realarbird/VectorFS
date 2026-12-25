//! The radio station database's file, written by `cargo xtask stations` and read here: columns, as
//! the airports' is. Coordinates are in 1e-7 degrees, heights and distances in decimetres, angles
//! in hundredths of a degree.

use std::io::{Read, Write};

use crate::columns::{BAD, In, MOST_BYTES, Out};
use crate::error::WorldError;

const MAGIC: &[u8; 8] = b"VFSNAV01";
/// Where a value may be missing.
const NONE: i32 = i32::MIN;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Vor,
    VorDme,
    Vortac,
    Dme,
    Tacan,
    Ndb,
    NdbDme,
}

impl Kind {
    pub const ALL: [Self; 7] =
        [Self::Vor, Self::VorDme, Self::Vortac, Self::Dme, Self::Tacan, Self::Ndb, Self::NdbDme];

    pub fn name(self) -> &'static str {
        match self {
            Self::Vor => "VOR",
            Self::VorDme => "VOR-DME",
            Self::Vortac => "VORTAC",
            Self::Dme => "DME",
            Self::Tacan => "TACAN",
            Self::Ndb => "NDB",
            Self::NdbDme => "NDB-DME",
        }
    }

    /// Whether it gives a civil radio a bearing.
    pub fn is_vor(self) -> bool {
        matches!(self, Self::Vor | Self::VorDme | Self::Vortac)
    }
}

/// How far a VOR or DME is published to reach: the FAA's standard service volumes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Volume {
    Terminal,
    Low,
    High,
    VorLow,
    VorHigh,
    DmeLow,
    DmeHigh,
}

impl Volume {
    pub const ALL: [Self; 7] =
        [Self::Terminal, Self::Low, Self::High, Self::VorLow, Self::VorHigh, Self::DmeLow, Self::DmeHigh];

    /// The FAA's code for it.
    pub fn code(self) -> &'static str {
        match self {
            Self::Terminal => "T",
            Self::Low => "L",
            Self::High => "H",
            Self::VorLow => "VL",
            Self::VorHigh => "VH",
            Self::DmeLow => "DL",
            Self::DmeHigh => "DH",
        }
    }
}

/// A station's distance measuring equipment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DmeRow {
    /// The VHF frequency it's tuned by.
    pub khz: u32,
    pub volume: Volume,
    pub at: [i32; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StationRow {
    pub ident: String,
    pub name: String,
    /// Its country's two-letter code.
    pub country: String,
    pub kind: Kind,
    pub at: [i32; 2],
    pub elevation: Option<i32>,
    pub khz: u32,
    /// How far its bearing reaches, where it gives one.
    pub vor: Option<Volume>,
    pub dme: Option<DmeRow>,
    /// The magnetic variation a VOR's radials were set to, east positive.
    pub variation: Option<i16>,
    /// Nobody states that variation: it's the magnetic model's.
    pub estimated: bool,
    /// The FAA lists it. Any other is OurAirports', and may have closed.
    pub faa: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalizerKind {
    Localizer,
    /// A localizer that doesn't lead along the runway.
    Lda,
    Sdf,
}

impl LocalizerKind {
    pub const ALL: [Self; 3] = [Self::Localizer, Self::Lda, Self::Sdf];

    pub fn name(self) -> &'static str {
        match self {
            Self::Localizer => "LOC",
            Self::Lda => "LDA",
            Self::Sdf => "SDF",
        }
    }
}

/// Where an antenna stands: along the runway from the end the approach is to, across it to the
/// right, and its height over the sea.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Spot {
    pub along: i32,
    pub across: i32,
    pub elevation: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Marker {
    Outer,
    Middle,
    Inner,
    BackCourse,
}

impl Marker {
    pub const ALL: [Self; 4] = [Self::Outer, Self::Middle, Self::Inner, Self::BackCourse];

    pub fn code(self) -> &'static str {
        match self {
            Self::Outer => "OM",
            Self::Middle => "MM",
            Self::Inner => "IM",
            Self::BackCourse => "BC",
        }
    }
}

/// What leads to one runway end: its localizer and what stands with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandingRow {
    /// The airport's ident in the airport database, and the runway end's name there.
    pub airport: String,
    pub end: String,
    /// What it sends in Morse.
    pub call: String,
    pub kind: LocalizerKind,
    pub category: String,
    pub khz: u32,
    pub localizer: Spot,
    /// How far its course is turned from the runway's, clockwise.
    pub turned: i16,
    /// The FAA lists a back course that can be used.
    pub back: bool,
    /// The glideslope's antenna, and its angle.
    pub slope: Option<(Spot, i16)>,
    pub dme: Option<Spot>,
    pub markers: Vec<(Marker, Spot)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Table {
    pub stations: Vec<StationRow>,
    /// By airport, then end.
    pub landing: Vec<LandingRow>,
}

fn place<T: Copy + PartialEq>(all: &[T], one: T) -> u8 {
    all.iter().position(|v| *v == one).expect("every value is listed") as u8
}

fn from<T: Copy>(all: &[T], at: u8) -> Result<T, WorldError> {
    all.get(usize::from(at)).copied().ok_or(BAD)
}

fn volume(v: Option<Volume>) -> u8 {
    v.map_or(u8::MAX, |v| place(&Volume::ALL, v))
}

fn volume_from(at: u8) -> Result<Option<Volume>, WorldError> {
    if at == u8::MAX { Ok(None) } else { from(&Volume::ALL, at).map(Some) }
}

fn out_spots(out: &mut Out, spots: &[Spot]) {
    out.column(spots.iter().map(|s| s.along.to_le_bytes()));
    out.column(spots.iter().map(|s| s.across.to_le_bytes()));
    out.column(spots.iter().map(|s| s.elevation.to_le_bytes()));
}

fn in_spots(raw: &mut In, n: usize) -> Result<std::vec::IntoIter<Spot>, WorldError> {
    let (along, across, elevation) = (raw.i32s(n)?, raw.i32s(n)?, raw.i32s(n)?);
    let spots: Vec<Spot> =
        (0..n).map(|i| Spot { along: along[i], across: across[i], elevation: elevation[i] }).collect();
    Ok(spots.into_iter())
}

impl Table {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Out::default();
        let s = &self.stations;
        out.count(s.len());
        let fields: [fn(&StationRow) -> &String; 3] = [|r| &r.ident, |r| &r.name, |r| &r.country];
        for field in fields {
            out.text(s.iter().map(|r| field(r).as_str()));
        }
        out.column(s.iter().map(|r| {
            let marks = u8::from(r.estimated) | u8::from(r.faa) << 1;
            [place(&Kind::ALL, r.kind), marks, volume(r.vor), volume(r.dme.map(|d| d.volume))]
        }));
        for i in 0..2 {
            out.column(s.iter().map(move |r| r.at[i].to_le_bytes()));
            // Most stand with their station.
            let away = move |r: &StationRow| r.dme.map_or(0, |d| d.at[i].wrapping_sub(r.at[i]));
            out.column(s.iter().map(move |r| away(r).to_le_bytes()));
        }
        out.column(s.iter().map(|r| r.elevation.unwrap_or(NONE).to_le_bytes()));
        out.column(s.iter().map(|r| r.khz.to_le_bytes()));
        out.column(s.iter().map(|r| r.dme.map_or(0, |d| d.khz ^ r.khz).to_le_bytes()));
        out.column(s.iter().map(|r| r.variation.unwrap_or(i16::MIN).to_le_bytes()));

        let l = &self.landing;
        out.count(l.len());
        let fields: [fn(&LandingRow) -> &String; 4] =
            [|r| &r.airport, |r| &r.end, |r| &r.call, |r| &r.category];
        for field in fields {
            out.text(l.iter().map(|r| field(r).as_str()));
        }
        out.column(l.iter().map(|r| {
            let marks = [r.back, r.slope.is_some(), r.dme.is_some()];
            let marks = marks.iter().enumerate().fold(0, |all, (i, &on)| all | u8::from(on) << i);
            [place(&LocalizerKind::ALL, r.kind), marks, u8::try_from(r.markers.len()).expect("few markers")]
        }));
        out.column(l.iter().map(|r| r.khz.to_le_bytes()));
        out.column(l.iter().map(|r| r.turned.to_le_bytes()));
        out_spots(&mut out, &l.iter().map(|r| r.localizer).collect::<Vec<_>>());
        let slopes: Vec<(Spot, i16)> = l.iter().filter_map(|r| r.slope).collect();
        out_spots(&mut out, &slopes.iter().map(|s| s.0).collect::<Vec<_>>());
        out.column(slopes.iter().map(|s| s.1.to_le_bytes()));
        out_spots(&mut out, &l.iter().filter_map(|r| r.dme).collect::<Vec<_>>());
        let markers: Vec<(Marker, Spot)> = l.iter().flat_map(|r| r.markers.iter().copied()).collect();
        out.column(markers.iter().map(|m| [place(&Marker::ALL, m.0)]));
        out_spots(&mut out, &markers.iter().map(|m| m.1).collect::<Vec<_>>());

        let mut packed = MAGIC.to_vec();
        let mut deflate = flate2::write::ZlibEncoder::new(&mut packed, flate2::Compression::best());
        deflate.write_all(&out.0).and_then(|()| deflate.finish()).expect("writing to memory");
        packed
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WorldError> {
        let packed = bytes.strip_prefix(MAGIC.as_slice()).ok_or(BAD)?;
        let mut raw = Vec::with_capacity(1 << 20);
        flate2::read::ZlibDecoder::new(packed).take(MOST_BYTES).read_to_end(&mut raw).map_err(|_| BAD)?;
        let mut raw = In(&raw);
        let table = Self { stations: stations(&mut raw)?, landing: landing(&mut raw)? };
        if raw.0.is_empty() { Ok(table) } else { Err(BAD) }
    }
}

fn stations(raw: &mut In) -> Result<Vec<StationRow>, WorldError> {
    let n = raw.count()?;
    let (mut ident, mut name, mut country) = (raw.lines(n)?, raw.lines(n)?, raw.lines(n)?);
    let marks = raw.column::<4>(n)?;
    let (lat, dlat, lon, dlon) = (raw.i32s(n)?, raw.i32s(n)?, raw.i32s(n)?, raw.i32s(n)?);
    let (elevation, khz) = (raw.i32s(n)?, raw.column::<4>(n)?);
    let (dme_khz, variation) = (raw.column::<4>(n)?, raw.column::<2>(n)?);
    (0..n)
        .map(|i| {
            let [kind, bits, vor, dme] = marks[i];
            let khz = u32::from_le_bytes(khz[i]);
            let at = [lat[i], lon[i]];
            let dme = volume_from(dme)?.map(|volume| DmeRow {
                khz: u32::from_le_bytes(dme_khz[i]) ^ khz,
                volume,
                at: [at[0].wrapping_add(dlat[i]), at[1].wrapping_add(dlon[i])],
            });
            let variation = i16::from_le_bytes(variation[i]);
            Ok(StationRow {
                ident: ident.next().ok_or(BAD)?.to_owned(),
                name: name.next().ok_or(BAD)?.to_owned(),
                country: country.next().ok_or(BAD)?.to_owned(),
                kind: from(&Kind::ALL, kind)?,
                at,
                elevation: (elevation[i] != NONE).then_some(elevation[i]),
                khz,
                vor: volume_from(vor)?,
                dme,
                variation: (variation != i16::MIN).then_some(variation),
                estimated: bits & 1 != 0,
                faa: bits & 2 != 0,
            })
        })
        .collect()
}

fn landing(raw: &mut In) -> Result<Vec<LandingRow>, WorldError> {
    let n = raw.count()?;
    let (mut airport, mut end) = (raw.lines(n)?, raw.lines(n)?);
    let (mut call, mut category) = (raw.lines(n)?, raw.lines(n)?);
    let marks = raw.column::<3>(n)?;
    let (khz, turned) = (raw.column::<4>(n)?, raw.column::<2>(n)?);
    let mut localizer = in_spots(raw, n)?;
    let with = |bit: u8| marks.iter().filter(|m| m[1] & bit != 0).count();
    let mut slope = in_spots(raw, with(2))?;
    let mut angle = raw.column::<2>(with(2))?.into_iter();
    let mut dme = in_spots(raw, with(4))?;
    let total = marks.iter().map(|m| usize::from(m[2])).sum();
    let mut marker = raw.column::<1>(total)?.into_iter();
    let mut marker_at = in_spots(raw, total)?;
    (0..n)
        .map(|i| {
            let [kind, bits, markers] = marks[i];
            Ok(LandingRow {
                airport: airport.next().ok_or(BAD)?.to_owned(),
                end: end.next().ok_or(BAD)?.to_owned(),
                call: call.next().ok_or(BAD)?.to_owned(),
                category: category.next().ok_or(BAD)?.to_owned(),
                kind: from(&LocalizerKind::ALL, kind)?,
                khz: u32::from_le_bytes(khz[i]),
                turned: i16::from_le_bytes(turned[i]),
                localizer: localizer.next().ok_or(BAD)?,
                back: bits & 1 != 0,
                slope: if bits & 2 == 0 {
                    None
                } else {
                    let angle = i16::from_le_bytes(angle.next().ok_or(BAD)?);
                    Some((slope.next().ok_or(BAD)?, angle))
                },
                dme: if bits & 4 == 0 { None } else { Some(dme.next().ok_or(BAD)?) },
                markers: (0..markers)
                    .map(|_| {
                        let [kind] = marker.next().ok_or(BAD)?;
                        Ok((from(&Marker::ALL, kind)?, marker_at.next().ok_or(BAD)?))
                    })
                    .collect::<Result<_, WorldError>>()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        let station = |i: usize| StationRow {
            ident: format!("S{i}"),
            name: "Vágar".to_owned(),
            country: "FO".to_owned(),
            kind: Kind::ALL[i % 7],
            at: [620_632_560, -1_799_999_999],
            elevation: (!i.is_multiple_of(3)).then_some(-3_860),
            khz: 115_400,
            vor: (!i.is_multiple_of(2)).then_some(Volume::ALL[i % 7]),
            dme: i.is_multiple_of(4).then_some(DmeRow {
                khz: 112_600,
                volume: Volume::DmeHigh,
                at: [620_632_000, 1_799_999_999],
            }),
            variation: (!i.is_multiple_of(5)).then_some(-1_234),
            estimated: i.is_multiple_of(2),
            faa: i.is_multiple_of(3),
        };
        let spot = Spot { along: 22_298, across: -811, elevation: 19_534 };
        let landing = |i: usize| LandingRow {
            airport: "KJAC".to_owned(),
            end: "19".to_owned(),
            call: "IJAC".to_owned(),
            kind: LocalizerKind::ALL[i % 3],
            category: "I".to_owned(),
            khz: 109_100,
            localizer: spot,
            turned: -6_575,
            back: i.is_multiple_of(2),
            slope: (!i.is_multiple_of(3)).then_some((spot, 300)),
            dme: i.is_multiple_of(4).then_some(spot),
            markers: Marker::ALL[..i % 5].iter().map(|m| (*m, spot)).collect(),
        };
        Table { stations: (0..20).map(station).collect(), landing: (0..20).map(landing).collect() }
    }

    #[test]
    fn a_table_reads_back_as_written() {
        assert_eq!(Table::decode(&table().encode()).unwrap(), table());
        assert_eq!(Table::decode(&Table::default().encode()).unwrap(), Table::default());
    }

    #[test]
    fn a_damaged_file_is_an_error_and_never_a_panic() {
        let whole = table().encode();
        for cut in 0..whole.len() {
            assert!(Table::decode(&whole[..cut]).is_err(), "cut at {cut}");
        }
        for at in 0..whole.len() {
            let mut hurt = whole.clone();
            hurt[at] ^= 0x15;
            let _ = Table::decode(&hurt);
        }
    }
}
