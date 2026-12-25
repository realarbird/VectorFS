//! The pinned files the airport database is made from, and readers for their formats.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use vfs_world::catalogue::table::inflate;
use vfs_world::seed::Network;

use crate::package::sha256;

/// A pinned file: its name in a `--from` folder, where it's published, and what it must be.
pub struct Pin {
    pub name: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// OurAirports at commit 43299cf4 (24 December 2026), the FAA's cycle of that day, and WMM2025.
pub const PINS: [Pin; 5] = [
    Pin {
        name: "airports.csv",
        url: "https://raw.githubusercontent.com/davidmegginson/ourairports-data/43299cf4f504f743eca25bf0ba21758eea37ff1c/airports.csv",
        bytes: 12_792_648,
        sha256: "7826a6680bbd1b8a5199cf62df5fd5d6a7c3debac5d10cb7ee7c49d7d19cd73d",
    },
    Pin {
        name: "runways.csv",
        url: "https://raw.githubusercontent.com/davidmegginson/ourairports-data/43299cf4f504f743eca25bf0ba21758eea37ff1c/runways.csv",
        bytes: 4_093_418,
        sha256: "95fd8290f8ab0170ab63940bdb17a4a6c8dbffe12e9cf381a583cccc1541de68",
    },
    Pin {
        name: "countries.csv",
        url: "https://raw.githubusercontent.com/davidmegginson/ourairports-data/43299cf4f504f743eca25bf0ba21758eea37ff1c/countries.csv",
        bytes: 24_583,
        sha256: "2a9dbee691125b0cdb8ceb5fe227c48c903f99c488963b8e53e2ab366521c639",
    },
    Pin {
        name: "24_Dec_2026_APT_CSV.zip",
        url: "https://nfdc.faa.gov/webContent/28DaySub/extra/24_Dec_2026_APT_CSV.zip",
        bytes: 8_505_908,
        sha256: "986971fd334d2233df13be9879c1882584d2c7b18317ded4b8777b75897b3031",
    },
    Pin {
        name: "WMM2025COF.zip",
        url: "https://www.ncei.noaa.gov/sites/default/files/2024-12/WMM2025COF.zip",
        bytes: 42_887,
        sha256: "2e76569370d081f2cd7919490218bd094ca9afde347b198eff5621e0af460d03",
    },
];

/// The FAA's zip, which it takes down some cycles later. What's read of it is kept in `EXTRACT`.
const FAA_ZIP: &str = "24_Dec_2026_APT_CSV.zip";
pub const EXTRACT: &str = "faa.csv.gz";
/// The files in it that the rules read, and the columns they read, of land airports' rows.
const FAA_READ: [(&str, &[&str]); 3] = [
    (
        "APT_BASE.csv",
        &[
            "SITE_NO",
            "ARPT_ID",
            "ICAO_ID",
            "ARPT_NAME",
            "CITY",
            "LAT_DECIMAL",
            "LONG_DECIMAL",
            "ELEV",
            "ARPT_STATUS",
            "BCN_LENS_COLOR",
        ],
    ),
    ("APT_RWY.csv", &["SITE_NO", "RWY_ID", "RWY_LEN", "RWY_WIDTH", "SURFACE_TYPE_CODE", "RWY_LGT_CODE"]),
    (
        "APT_RWY_END.csv",
        &[
            "SITE_NO",
            "RWY_ID",
            "RWY_END_ID",
            "LAT_DECIMAL",
            "LONG_DECIMAL",
            "RWY_END_ELEV",
            "DISPLACED_THR_LEN",
            "RWY_MARKING_TYPE_CODE",
            "VGSI_CODE",
            "VISUAL_GLIDE_PATH_ANGLE",
            "APCH_LGT_SYSTEM_CODE",
            "RWY_END_LGTS_FLAG",
            "CNTRLN_LGTS_AVBL_FLAG",
            "TDZ_LGT_AVBL_FLAG",
        ],
    ),
];

/// The pinned files' contents, unpacked. The FAA's hold land airports alone.
pub struct Sources {
    pub airports: Csv,
    pub runways: Csv,
    pub countries: Csv,
    pub faa_base: Csv,
    pub faa_runways: Csv,
    pub faa_ends: Csv,
}

/// A pinned file's bytes, from `from` or else fetched. One that isn't the file pinned is refused.
pub fn pinned(pin: &Pin, from: Option<&Path>, network: &Network) -> Result<Vec<u8>, String> {
    let (bytes, whence) = match from.map(|f| f.join(pin.name)).filter(|p| p.exists()) {
        Some(path) => {
            (fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?, path.display().to_string())
        }
        None => {
            let bytes =
                network.fetch(pin.url, Some((0, pin.bytes))).map_err(|e| format!("{}: {e}", pin.url))?;
            (bytes, pin.url.to_owned())
        }
    };
    check(pin, &bytes, &whence)?;
    Ok(bytes)
}

pub fn check(pin: &Pin, bytes: &[u8], whence: &str) -> Result<(), String> {
    let hash = sha256(bytes);
    if bytes.len() as u64 == pin.bytes && hash == pin.sha256 {
        return Ok(());
    }
    Err(format!("{whence} isn't the pinned {}: {} bytes, SHA-256 {hash}", pin.name, bytes.len()))
}

/// What the rules read of the FAA's zip: each file as CSV, under a line with its name.
pub fn faa_extract(from: Option<&Path>) -> Result<String, String> {
    let pin = PINS.iter().find(|pin| pin.name == FAA_ZIP).expect("the FAA's is pinned");
    let zip = pinned(pin, from, &Network::default())?;
    let mut out = String::new();
    for (name, columns) in FAA_READ {
        extract(&zip, name, columns, |row| row.text("SITE_TYPE_CODE") == "A", &mut out)?;
    }
    Ok(out)
}

/// Adds the `columns` of a file in the FAA's `zip` to `out`, of the rows to `keep`.
pub fn extract(
    zip: &[u8],
    name: &str,
    columns: &[&str],
    keep: fn(&Row) -> bool,
    out: &mut String,
) -> Result<(), String> {
    // The FAA writes Latin-1, whose bytes are its characters.
    let text: String = unzip(zip, name)?.iter().map(|&b| char::from(b)).collect();
    let csv = Csv::parse(&text)?;
    writeln!(out, "# {name}\n{}", columns.join(",")).expect("a string");
    for row in csv.rows().filter(keep) {
        let cells: Vec<String> = columns.iter().map(|column| quoted(row.text(column))).collect();
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    Ok(())
}

/// A cell as CSV has it.
fn quoted(cell: &str) -> String {
    if cell.contains(['"', ',', '\n', '\r']) {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_owned()
    }
}

/// The part of an extract under `name`. A row's first cell is a site's number, never a `#`.
pub fn part<'a>(extract: &'a str, name: &str) -> Result<&'a str, String> {
    let title = format!("# {name}\n");
    let start = extract.find(&title).ok_or_else(|| format!("the FAA extract has no {name}"))? + title.len();
    let rest = &extract[start..];
    Ok(rest.find("\n# ").map_or(rest, |end| &rest[..=end]))
}

/// The pinned files, but for the FAA's, whose `extract` stands in for it.
pub fn load(from: Option<&Path>, extract: &str) -> Result<Sources, String> {
    let network = Network::default();
    let mut files = HashMap::new();
    for pin in PINS.iter().filter(|pin| pin.name != FAA_ZIP) {
        files.insert(pin.name, pinned(pin, from, &network)?);
    }
    let utf8 = |name: &str| {
        String::from_utf8(files[name].clone())
            .map_err(|e| format!("{name}: {e}"))
            .and_then(|t| Csv::parse(&t))
    };
    let model = unzip(&files["WMM2025COF.zip"], "WMM2025.COF")?;
    let bundled = crate::root().join("crates/vfs-world/data/magnetic/WMM2025.COF");
    if fs::read(&bundled).map_err(|e| format!("{}: {e}", bundled.display()))? != model {
        return Err("the bundled WMM2025.COF isn't NOAA's".to_owned());
    }
    let [faa_base, faa_runways, faa_ends] = FAA_READ.map(|(name, _)| Csv::parse(part(extract, name)?));
    Ok(Sources {
        airports: utf8("airports.csv")?,
        runways: utf8("runways.csv")?,
        countries: utf8("countries.csv")?,
        faa_base: faa_base?,
        faa_runways: faa_runways?,
        faa_ends: faa_ends?,
    })
}

/// The entry of a zip whose path ends in `name`.
pub fn unzip(zip: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let bad = || format!("{name}: the zip is damaged");
    let u16_at = |at: usize| {
        zip.get(at..at + 2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]]))).ok_or_else(bad)
    };
    let u32_at = |at: usize| {
        zip.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or_else(bad)
    };
    let end = zip.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or_else(bad)?;
    let (count, mut at) = (u16_at(end + 10)?, u32_at(end + 16)?);
    for _ in 0..count {
        if zip.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(bad());
        }
        let (method, packed, size) = (u16_at(at + 10)?, u32_at(at + 20)?, u32_at(at + 24)?);
        let (named, extra, comment) = (u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?);
        let entry = zip.get(at + 46..at + 46 + named).ok_or_else(bad)?;
        if entry.rsplit(|&b| b == b'/').next() == Some(name.as_bytes()) {
            let local = u32_at(at + 42)?;
            let start = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
            let bytes = zip.get(start..start + packed).ok_or_else(bad)?;
            return match method {
                0 => Ok(bytes.to_vec()),
                8 => inflate(bytes, size).map_err(|e| format!("{name}: {e}")),
                _ => Err(format!("{name}: packed in a way this doesn't read")),
            };
        }
        at += 46 + named + extra + comment;
    }
    Err(format!("the zip has no {name}"))
}

/// A CSV file: its rows by its header's names.
#[derive(Debug)]
pub struct Csv {
    columns: HashMap<String, usize>,
    rows: Vec<Vec<String>>,
}

#[derive(Clone, Copy)]
pub struct Row<'a> {
    csv: &'a Csv,
    cells: &'a [String],
}

impl Csv {
    /// RFC 4180: quoted cells may hold commas, line breaks and doubled quotes.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut rows: Vec<Vec<String>> = Vec::new();
        let (mut row, mut cell, mut quoted) = (Vec::new(), String::new(), false);
        let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = !quoted,
                _ if quoted => cell.push(c),
                ',' => row.push(std::mem::take(&mut cell)),
                '\r' if chars.peek() == Some(&'\n') => {}
                '\n' => {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                }
                _ => cell.push(c),
            }
        }
        if quoted {
            return Err("a quote that never closes".to_owned());
        }
        if !cell.is_empty() || !row.is_empty() {
            row.push(cell);
            rows.push(row);
        }
        let mut rows = rows.into_iter();
        let header = rows.next().ok_or("an empty CSV file")?;
        let columns: HashMap<String, usize> = header.into_iter().enumerate().map(|(i, h)| (h, i)).collect();
        let rows: Vec<_> = rows.filter(|r| r.len() > 1 || columns.len() == 1).collect();
        if let Some(row) = rows.iter().find(|r| r.len() < columns.len()) {
            return Err(format!("a CSV row cut short: {row:?}"));
        }
        Ok(Self { columns, rows })
    }

    pub fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        self.rows.iter().map(|cells| Row { csv: self, cells })
    }
}

impl<'a> Row<'a> {
    /// The cell under `name`.
    pub fn text(self, name: &str) -> &'a str {
        let column = self.csv.columns.get(name).unwrap_or_else(|| panic!("no column {name}"));
        &self.cells[*column]
    }

    /// The cell under `name` as a finite number, if it is one.
    pub fn number(self, name: &str) -> Option<f64> {
        self.text(name).trim().parse().ok().filter(|v: &f64| v.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_reads_quotes_line_breaks_and_both_line_endings() {
        let csv = Csv::parse("a,b\r\n\"x, \"\"y\"\"\nz\",1.5\n,nan\n").unwrap();
        let rows: Vec<Row> = csv.rows().collect();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].text("a"), rows[0].number("b")), ("x, \"y\"\nz", Some(1.5)));
        assert_eq!((rows[1].text("a"), rows[1].number("b")), ("", None));
        assert!(Csv::parse("a,b\n1\"").is_err());
        assert!(Csv::parse("a,b,c\n1,2\n").is_err());
    }

    #[test]
    fn an_extracts_parts_read_back() {
        let extract = format!("# A.csv\nN,V\n1,{}\n2,\n# B.csv\nN,V\n3,x\n", quoted("a \"b\",\n# c"));
        let csv = Csv::parse(part(&extract, "B.csv").unwrap()).unwrap();
        assert_eq!(csv.rows().map(|r| r.text("V").to_owned()).collect::<Vec<_>>(), ["x"]);
        assert!(part(&extract, "C.csv").is_err());
        assert_eq!(quoted("PLAIN"), "PLAIN");
        assert_eq!(
            Csv::parse(&format!("N\n{}\n", quoted("a \"b\", c"))).unwrap().rows().next().unwrap().text("N"),
            "a \"b\", c"
        );
    }

    #[test]
    fn a_file_one_byte_off_its_pin_is_refused() {
        let mut bytes = b"some bytes".to_vec();
        let hash: &'static str = sha256(&bytes).leak();
        let pin = Pin { name: "x", url: "", bytes: 10, sha256: hash };
        check(&pin, &bytes, "here").unwrap();
        bytes[3] ^= 1;
        assert!(check(&pin, &bytes, "here").unwrap_err().contains("isn't the pinned x"));
    }

    /// A stored entry and a deflated one, in a zip made by hand.
    #[test]
    fn a_zip_gives_its_entries() {
        let deflated = [0x4b, 0xcb, 0xcf, 0x57, 0x48, 0x4a, 0x2c, 0x02, 0x00]; // "foo bar"
        let mut zip = Vec::new();
        let mut directory = Vec::new();
        for (name, method, bytes, size) in
            [("d/a.csv", 0_u16, b"plain".as_slice(), 5_u32), ("b.csv", 8, &deflated, 7)]
        {
            let at = zip.len() as u32;
            let packed = (bytes.len() as u32).to_le_bytes();
            zip.extend(b"PK\x03\x04");
            zip.extend([0; 22]);
            zip.extend((name.len() as u16).to_le_bytes());
            zip.extend([0; 2]);
            zip.extend(name.bytes());
            zip.extend(bytes);
            directory.extend(b"PK\x01\x02");
            directory.extend([0; 6]);
            directory.extend(method.to_le_bytes());
            directory.extend([0; 8]);
            directory.extend(packed);
            directory.extend(size.to_le_bytes());
            directory.extend((name.len() as u16).to_le_bytes());
            directory.extend([0; 12]);
            directory.extend(at.to_le_bytes());
            directory.extend(name.bytes());
        }
        let start = zip.len() as u32;
        zip.extend(directory);
        zip.extend(b"PK\x05\x06");
        zip.extend([0, 0, 0, 0, 2, 0, 2, 0, 0, 0, 0, 0]);
        zip.extend(start.to_le_bytes());
        zip.extend([0; 2]);
        assert_eq!(unzip(&zip, "a.csv").unwrap(), b"plain");
        assert_eq!(unzip(&zip, "b.csv").unwrap(), b"foo bar");
        assert!(unzip(&zip, "c.csv").is_err());
        assert!(unzip(&zip[..40], "a.csv").is_err());
    }
}
