//! The clouds of NOAA's GFS over a place: which parts of a forecast's file hold them, and one
//! forecast hour's fields as covers and heights (docs/design/m8-layered-weather.md).

use std::ops::Range;

use vfs_core::fdlibm::{log, pow};

use super::grib::{Field, HIGH, POINTS, WIDE, decode};
use super::{Clouds, ModelLayer};
use crate::error::WorldError;

/// One of the fields read: its name and level in the file's index, whether it's an average, its
/// parameter and surface in the message, and the least and most it can be.
struct Wanted {
    name: &'static str,
    level: &'static str,
    average: bool,
    parameter: [u8; 3],
    surface: (u8, f64),
    within: [f32; 2],
}

const fn cover(name: &'static str, level: &'static str, number: u8, surface: u8) -> Wanted {
    Wanted {
        name,
        level,
        average: false,
        parameter: [0, 6, number],
        surface: (surface, 0.0),
        within: [0.0, 100.0],
    }
}

/// The model's cloud tops and bases come as averages alone.
const fn edge(level: &'static str, surface: u8) -> Wanted {
    Wanted {
        name: "PRES",
        level,
        average: true,
        parameter: [0, 3, 0],
        surface: (surface, 0.0),
        within: [100.0, 110_000.0],
    }
}

const fn height(level: &'static str, pascals: f64, within: [f32; 2]) -> Wanted {
    Wanted { name: "HGT", level, average: false, parameter: [0, 3, 5], surface: (100, pascals), within }
}

/// The pressures whose heights are read, Pa.
const LEVELS: [f64; 3] = [85_000.0, 50_000.0, 25_000.0];

pub const FIELDS: usize = 13;
const WANTED: [Wanted; FIELDS] = [
    cover("LCDC", "low cloud layer", 3, 214),
    cover("MCDC", "middle cloud layer", 4, 224),
    cover("HCDC", "high cloud layer", 5, 234),
    edge("low cloud bottom level", 212),
    edge("middle cloud bottom level", 222),
    edge("high cloud bottom level", 232),
    edge("low cloud top level", 213),
    edge("middle cloud top level", 223),
    edge("high cloud top level", 233),
    Wanted {
        name: "PRMSL",
        level: "mean sea level",
        average: false,
        parameter: [0, 3, 1],
        surface: (101, 0.0),
        within: [86_000.0, 110_000.0],
    },
    height("850 mb", LEVELS[0], [200.0, 2_500.0]),
    height("500 mb", LEVELS[1], [4_000.0, 6_500.0]),
    height("250 mb", LEVELS[2], [8_000.0, 12_500.0]),
];

/// Where the fields are in a forecast's file, by its `.idx`: a line for each message, with its
/// number, first byte, run, name, level and time.
pub fn ranges(index: &str) -> Result<[Range<u64>; FIELDS], WorldError> {
    let lines: Vec<Vec<&str>> = index.lines().map(|line| line.split(':').collect()).collect();
    let first = |line: usize| lines.get(line)?.get(1)?.parse::<u64>().ok();
    let mut found = [const { 0..0 }; FIELDS];
    for (range, wanted) in found.iter_mut().zip(&WANTED) {
        let mut here = (0..lines.len()).filter(|line| match lines[*line][..] {
            [_, _, _, name, level, time, ..] => {
                name == wanted.name && level == wanted.level && time.contains("ave") == wanted.average
            }
            _ => false,
        });
        let (Some(line), None) = (here.next(), here.next()) else {
            return Err(WorldError::Forecast("its index doesn't have each field once"));
        };
        *range = match (first(line), first(line + 1)) {
            // One field is about 0.1 MB.
            (Some(from), Some(to)) if from < to && to - from <= 1 << 20 => from..to,
            _ => return Err(WorldError::Forecast("a field's place in the file makes no sense")),
        };
    }
    Ok(found)
}

/// One of the fields from its message, by its place in [`ranges`]' order. It's refused if it isn't
/// the one its index gives, or has a value it can't have: the message has no checksum.
pub fn field(which: usize, message: &[u8]) -> Result<Field, WorldError> {
    let wanted = &WANTED[which];
    let field = decode(message)?;
    if (field.parameter, field.surface) != (wanted.parameter, wanted.surface) {
        return Err(WorldError::Forecast("a field isn't the one its index gives"));
    }
    let [least, most] = wanted.within;
    // Only an edge has points without a value.
    if field.values.iter().any(|v| !(least..=most).contains(v) && !(wanted.average && v.is_nan())) {
        return Err(WorldError::Forecast("a field has a value it can't have"));
    }
    Ok(field)
}

const LAPSE: f64 = 0.0065;
const GAS: f64 = 287.052_87;
const GRAVITY: f64 = 9.806_65;

/// The standard atmosphere's height for a pressure, geopotential metres, up to 20 km.
fn standard(pascals: f64) -> f64 {
    const TROPOPAUSE_K: f64 = 288.15 - LAPSE * 11_000.0;
    const TROPOPAUSE_PA: f64 = 22_632.06;
    if pascals > TROPOPAUSE_PA {
        288.15 / LAPSE * (1.0 - pow(pascals / 101_325.0, GAS * LAPSE / GRAVITY))
    } else {
        11_000.0 + GAS * TROPOPAUSE_K / GRAVITY * log(TROPOPAUSE_PA / pascals)
    }
}

/// The height of a pressure over a point, metres over the sea: the standard atmosphere's, and
/// what the model's own four heights there add to it, between them by the pressure's logarithm.
fn msl(pascals: f64, sea: f64, heights: [f64; 3]) -> f64 {
    const EARTH: f64 = 6_356_766.0;
    let pascals = pascals.max(10_000.0);
    let at = [sea, LEVELS[0], LEVELS[1], LEVELS[2]];
    let is = [0.0, heights[0], heights[1], heights[2]];
    let above = |k: usize| is[k] - standard(at[k]);
    let k = LEVELS[..2].iter().take_while(|level| pascals < **level).count();
    let part = log(pascals / at[k]) / log(at[k + 1] / at[k]);
    let geopotential = standard(pascals) + above(k) + (above(k + 1) - above(k)) * part;
    EARTH * geopotential / (EARTH - geopotential)
}

/// One forecast hour, by point: each class's cover, base and top.
pub struct Forecast {
    /// The run, and the hours from it.
    pub run: [u16; 4],
    pub hours: u32,
    clouds: Box<[Clouds]>,
}

impl Forecast {
    /// From the fields' messages, in [`ranges`]' order.
    pub fn read(messages: [&[u8]; FIELDS]) -> Result<Self, WorldError> {
        let mut fields = Vec::with_capacity(FIELDS);
        for (which, message) in messages.into_iter().enumerate() {
            fields.push(field(which, message)?);
        }
        let fields: [Field; FIELDS] = fields.try_into().expect("one for each");
        let (run, hours) = (fields[0].run, fields[0].hours);
        if fields.iter().any(|f| (f.run, f.hours) != (run, hours)) {
            return Err(WorldError::Forecast("its fields aren't of one time"));
        }
        let clouds = (0..POINTS).map(|point| {
            let value = |field: usize| f64::from(fields[field].values[point]);
            let height = |pascals| msl(pascals, value(9), [value(10), value(11), value(12)]);
            std::array::from_fn(|class| {
                let (cover, base, top) = (value(class), value(3 + class), value(6 + class));
                (cover > 0.0 && base > top).then(|| ModelLayer {
                    cover: cover / 100.0,
                    base_m: height(base),
                    top_m: height(top),
                })
            })
        });
        Ok(Self { run, hours, clouds: clouds.collect() })
    }

    /// The clouds over a place, degrees: cover goes evenly between the four points round it. A
    /// base and a top are of the points that have one.
    pub fn over(&self, lat: f64, lon: f64) -> Clouds {
        let y = (90.0 - lat).clamp(0.0, 180.0);
        let x = lon.rem_euclid(360.0);
        let (row, column) = ((y as usize).min(HIGH - 2), (x as usize).min(WIDE - 1));
        let (down, along) = (y - row as f64, x - column as f64);
        let at = |south: usize, east: usize| &self.clouds[(row + south) * WIDE + (column + east) % WIDE];
        blend([
            (at(0, 0), (1.0 - down) * (1.0 - along)),
            (at(0, 1), (1.0 - down) * along),
            (at(1, 0), down * (1.0 - along)),
            (at(1, 1), down * along),
        ])
    }
}

/// Clouds between others, whose weights add up to 1.
pub fn blend<const N: usize>(of: [(&Clouds, f64); N]) -> Clouds {
    std::array::from_fn(|class| {
        let there = || of.iter().filter_map(|(clouds, weight)| Some((clouds[class]?, *weight)));
        let sum = |value: fn(ModelLayer) -> f64| there().map(|(layer, w)| w * value(layer)).sum::<f64>();
        let weight: f64 = there().map(|(_, w)| w).sum();
        (weight > 0.0).then(|| ModelLayer {
            cover: sum(|l| l.cover),
            base_m: sum(|l| l.base_m) / weight,
            top_m: sum(|l| l.top_m) / weight,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_between_its_own_four_points() {
        let mut clouds = vec![[None; 3]; POINTS];
        let mut put = |lat: usize, east: usize, cover: f64| {
            clouds[(90 - lat) * WIDE + east][1] =
                Some(ModelLayer { cover, base_m: 4_000.0 * cover, top_m: 6_000.0 });
        };
        put(40, 359, 1.0);
        put(40, 0, 0.5);
        put(90, 7, 0.8);
        let forecast = Forecast { run: [2026, 12, 25, 0], hours: 3, clouds: clouds.into() };
        let over = |lat, lon| forecast.over(lat, lon)[1].map(|l| (l.cover, l.base_m));
        assert_eq!(over(40.0, -1.0), Some((1.0, 4_000.0)));
        assert_eq!(over(40.0, 360.0), Some((0.5, 2_000.0)));
        // Across the grid's seam, and halfway to a row with none.
        assert_eq!(over(40.0, -0.5), Some((0.75, 3_000.0)));
        assert_eq!(over(40.5, 359.5), Some((0.375, 3_000.0)));
        assert_eq!(over(39.0, -0.5), None);
        assert_eq!(over(-40.0, -0.5), None);
        assert_eq!(over(90.0, 7.0), Some((0.8, 3_200.0)));
        assert_eq!(over(-90.0, 180.0), None);
    }

    #[test]
    fn a_pressure_s_height_goes_through_the_model_s_own() {
        let (sea, heights) = (98_000.0, [1_200.0, 5_300.0, 10_000.0]);
        let over = |geopotential: f64| 6_356_766.0 * geopotential / (6_356_766.0 - geopotential);
        for (pascals, height) in [(sea, 0.0), (85_000.0, 1_200.0), (50_000.0, 5_300.0), (25_000.0, 10_000.0)]
        {
            assert!((msl(pascals, sea, heights) - over(height)).abs() < 0.01, "{pascals}");
        }
        // The standard atmosphere's own pressures give its heights.
        let own = [85_000.0, 50_000.0, 25_000.0].map(standard);
        for (pascals, height) in [(70_108.5, 3_000.0), (35_599.8, 8_000.0), (16_510.4, 13_000.0)] {
            assert!((standard(pascals) - height).abs() < 0.5, "{pascals}: {}", standard(pascals));
            assert!((msl(pascals, 101_325.0, own) - over(standard(pascals))).abs() < 0.01);
        }
        let every: Vec<f64> = (100..1_050).map(|k| msl(f64::from(k) * 100.0, sea, heights)).collect();
        assert!(every.windows(2).all(|w| w[0] > w[1]));
    }
}
