//! docs/design/m8-radio-navigation.md's gates on the station database.

use std::collections::HashMap;

use vfs_world::catalogue::catalogue;
use vfs_world::catalogue::table::gunzip;
use vfs_world::stations::table::{LocalizerKind, StationRow, Table};

static BUNDLED: &[u8] = include_bytes!("../data/stations/stations.bin");
static EXTRACT: &[u8] = include_bytes!("../data/stations/faa.csv.gz");

type Row<'a> = HashMap<&'a str, &'a str>;

/// The rows of one of the FAA's files, each by its columns' names. None of these has a quoted cell.
fn faa<'a>(extract: &'a str, name: &str) -> Vec<Row<'a>> {
    let title = format!("# {name}\n");
    let part = &extract[extract.find(&title).unwrap() + title.len()..];
    let part = part.find("\n# ").map_or(part, |end| &part[..=end]);
    let mut lines = part.lines();
    let columns: Vec<&str> = lines.next().unwrap().split(',').collect();
    lines
        .map(|line| {
            assert!(!line.contains('"'), "{line}");
            let cells: Vec<&str> = line.split(',').collect();
            assert_eq!(cells.len(), columns.len(), "{line}");
            columns.iter().copied().zip(cells).collect()
        })
        .collect()
}

fn extract() -> String {
    String::from_utf8(gunzip(EXTRACT).unwrap()).unwrap()
}

/// "9L" for "09L".
fn plain(end: &str) -> &str {
    end.trim_start_matches('0')
}

/// Gate 2: every localizer, glideslope, DME and marker is a row of the FAA's, used once.
#[test]
fn gate_2_every_landing_aid_is_one_the_faa_lists() {
    let extract = extract();
    let table = Table::decode(BUNDLED).unwrap();
    // A localizer's ident is its own among the FAA's, but for a few; its runway end tells those.
    let mut listed: HashMap<_, Vec<_>> = HashMap::new();
    for r in faa(&extract, "ILS_BASE.csv") {
        listed.entry((r["ILS_LOC_ID"], plain(r["RWY_END_ID"]))).or_default().push(r);
    }
    let [slopes, dmes, markers] =
        ["ILS_GS.csv", "ILS_DME.csv", "ILS_MKR.csv"].map(|name| faa(&extract, name));
    let same = |a: &Row, b: &Row| ["SITE_NO", "RWY_END_ID", "ILS_LOC_ID"].iter().all(|c| a[c] == b[c]);
    assert_eq!(table.landing.len(), 1_541);
    for row in &table.landing {
        let sdf = row.kind == LocalizerKind::Sdf;
        let id = if sdf { &*row.call } else { row.call.strip_prefix('I').unwrap() };
        let rows =
            listed.get_mut(&(id, plain(&row.end))).unwrap_or_else(|| panic!("{row:?} isn't the FAA's"));
        let at = rows
            .iter()
            .position(|r| (r["LOC_FREQ"].parse::<f64>().unwrap() * 1e3).round() as u32 == row.khz)
            .unwrap_or_else(|| panic!("{row:?} is on another frequency"));
        let stated = rows.remove(at);
        assert_ne!(stated["COMPONENT_STATUS"], "SHUTDOWN", "{row:?}");
        assert_eq!(row.category, stated["CATEGORY"]);
        if let Some((_, angle)) = row.slope {
            let listed = slopes.iter().filter(|s| same(s, &stated));
            let angles: Vec<f64> = listed.map(|s| s["G_S_ANGLE"].parse().unwrap()).collect();
            assert!(angles.iter().any(|a| (a * 100.0).round() as i16 == angle), "{row:?} {angles:?}");
        }
        assert!(row.dme.is_none() || dmes.iter().any(|d| same(d, &stated)), "{row:?}");
        let mut markers: Vec<&Row> = markers.iter().filter(|m| same(m, &stated)).collect();
        for (marker, _) in &row.markers {
            let at = markers.iter().position(|m| m["ILS_COMP_TYPE_CODE"] == marker.code());
            markers.remove(at.unwrap_or_else(|| panic!("{row:?} has a marker the FAA doesn't list")));
        }
    }
}

/// Gate 2: no airport outside the FAA's list has one, and no US station is OurAirports'.
#[test]
fn gate_2_nothing_is_made_up_where_nobody_lists_it() {
    let table = Table::decode(BUNDLED).unwrap();
    let ours = |s: &&StationRow| !s.faa;
    assert!(table.stations.iter().filter(ours).all(|s| s.country != "US"));
    assert_eq!(table.stations.iter().filter(ours).count(), 8_104);
    for row in &table.landing {
        let airport = catalogue().by_exact_code(&row.airport).unwrap();
        let country = airport.row().country.as_str();
        assert!(["US", "PR", "VI", "GU", "AS", "MP"].contains(&country), "{row:?} in {country}");
        assert!(airport.row().runways.iter().any(|r| r.ids.contains(&row.end)), "{row:?}");
    }
    for known in ["EGLL", "RJTT", "LFPG", "VNLK"] {
        assert!(!table.landing.iter().any(|row| row.airport == known), "{known}");
    }
}

/// Rule 4: a class is the FAA's own, a DME's its VOR's where the FAA leaves it blank, and the
/// smallest only where both are.
#[test]
fn a_dme_without_a_class_has_its_vors() {
    let extract = extract();
    let table = Table::decode(BUNDLED).unwrap();
    let (mut theirs, mut neither) = (Vec::new(), 0);
    for r in faa(&extract, "NAV_BASE.csv") {
        let at = ["LAT_DECIMAL", "LONG_DECIMAL"].map(|c| (r[c].parse::<f64>().unwrap() * 1e7).round() as i32);
        let near = |s: &&StationRow| (0..2).all(|i| s.at[i].abs_diff(at[i]) <= 1);
        let kind = r["NAV_TYPE"].replace('/', "-");
        let named = |s: &&StationRow| s.faa && s.ident == r["NAV_ID"] && s.kind.name() == kind;
        let Some(station) = table.stations.iter().filter(named).find(near) else { continue };
        let [vor, dme] = ["ALT_CODE", "DME_SSV"].map(|column| r[column]);
        let or_smallest = |code: &str| if code.is_empty() { "T".to_owned() } else { code.to_owned() };
        if let Some(volume) = station.vor {
            assert_eq!(volume.code(), or_smallest(vor), "{station:?}");
        }
        if let Some(row) = station.dme {
            assert_eq!(row.volume.code(), or_smallest(if dme.is_empty() { vor } else { dme }), "{station:?}");
            if dme.is_empty() && !vor.is_empty() {
                theirs.push(format!("{} {vor}", station.ident));
            }
            neither += usize::from(dme.is_empty() && vor.is_empty());
        }
    }
    theirs.sort();
    let known = "ANU H, BDA H, BGI H, CDO H, DEL H, FOF H, MAM H, PJM H, PNA H, PPR H, PTA H, PVN H, \
                 TIJ L, YDC H, YQL H, YVR H, ZFP H";
    assert_eq!(theirs.join(", "), known);
    assert_eq!(neither, 39);
}

/// Some that are well known, as their charts have them.
#[test]
fn known_stations_are_as_published() {
    let table = Table::decode(BUNDLED).unwrap();
    let station = |ident: &str, name: &str| {
        table
            .stations
            .iter()
            .find(|s| s.ident == ident && s.name == name)
            .unwrap_or_else(|| panic!("{ident}"))
    };
    let jac = station("JAC", "Jackson");
    assert_eq!((jac.khz, jac.kind.name(), jac.vor.unwrap().code()), (115_400, "VOR-DME", "VL"));
    assert_eq!(jac.dme.unwrap().khz, 115_400);
    let ils = |airport: &str, end: &str| {
        table
            .landing
            .iter()
            .find(|l| l.airport == airport && l.end == end)
            .unwrap_or_else(|| panic!("{airport} {end}"))
    };
    let jac = ils("KJAC", "19");
    assert_eq!((jac.call.as_str(), jac.khz, jac.slope.unwrap().1, jac.turned), ("IJAC", 109_100, 300, 0));
}
