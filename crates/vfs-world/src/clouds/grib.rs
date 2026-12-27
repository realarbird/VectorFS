//! Reads the one form of GRIB2 the GFS's 1° cloud fields come in (WMO Manual on Codes, No. 306,
//! volume I.2, FM 92). docs/design/m8-layered-weather.md says which: anything else is refused by
//! name. Octets are numbered from 1 here, as the manual numbers them.

/// The grid: the globe at 1°, from 90° N and 0° E, eastward and then south.
pub const WIDE: usize = 360;
pub const HIGH: usize = 181;
pub const POINTS: usize = WIDE * HIGH;

/// The largest message read. The fields wanted are under 0.11 MB.
const MOST_BYTES: usize = 1 << 20;
/// The furthest a packed whole number goes. Real ones stay under 2^20.
const FURTHEST: i64 = 1 << 40;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GribError {
    #[error("a GRIB message cut short in {0}")]
    Cut(&'static str),
    #[error("a GRIB message whose {what} is {is}, not {wanted}")]
    Form { what: &'static str, is: i64, wanted: &'static str },
}

fn wrong(what: &'static str, is: impl TryInto<i64>, wanted: &'static str) -> GribError {
    GribError::Form { what, is: is.try_into().unwrap_or(i64::MAX), wanted }
}

/// One field over the globe.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// The discipline, the category and the number in it that name the quantity.
    pub parameter: [u8; 3],
    /// What it's at: the kind of surface, and its value (a pressure level's is in Pa).
    pub surface: (u8, f64),
    /// The run: year, month, day and hour, UTC.
    pub run: [u16; 4],
    /// Hours from the run, at the end of the time an average is over.
    pub hours: u32,
    /// By row from the north, each from 0° E. NaN where the field has none.
    pub values: Box<[f32]>,
}

/// A section, or the whole message.
#[derive(Clone, Copy)]
struct Octets<'a>(&'a [u8], &'static str);
impl<'a> Octets<'a> {
    fn from(self, first: usize) -> Result<&'a [u8], GribError> {
        self.0.get(first - 1..).ok_or(GribError::Cut(self.1))
    }

    /// `count` octets from the `first`, the most significant first.
    fn number(self, first: usize, count: usize) -> Result<u64, GribError> {
        let octets = self.from(first)?.get(..count).ok_or(GribError::Cut(self.1))?;
        Ok(octets.iter().fold(0, |sum, octet| sum << 8 | u64::from(*octet)))
    }

    /// The same, whose first bit is a minus.
    fn signed(self, first: usize, count: usize) -> Result<i64, GribError> {
        let raw = self.number(first, count)?;
        let minus = 1 << (8 * count - 1);
        let size = (raw & (minus - 1)) as i64;
        Ok(if raw & minus == 0 { size } else { -size })
    }

    fn expect(
        self,
        first: usize,
        count: usize,
        is: u64,
        what: &'static str,
        wanted: &'static str,
    ) -> Result<(), GribError> {
        let found = self.number(first, count)?;
        if found == is { Ok(()) } else { Err(wrong(what, found, wanted)) }
    }
}

/// Whole numbers of up to 32 bits, one after another.
struct Bits<'a> {
    octets: &'a [u8],
    at: usize,
}
impl Bits<'_> {
    fn next(&mut self, bits: u32) -> Result<u64, GribError> {
        let mut sum = 0;
        let end = self.at + bits as usize;
        if end > self.octets.len() * 8 {
            return Err(GribError::Cut("its data"));
        }
        while self.at < end {
            let (octet, used) = (u64::from(self.octets[self.at / 8]), self.at % 8);
            let take = (8 - used).min(end - self.at);
            sum = sum << take | octet >> (8 - used - take) & ((1 << take) - 1);
            self.at += take;
        }
        Ok(sum)
    }

    /// Each list starts on an octet.
    fn align(&mut self) {
        self.at = self.at.next_multiple_of(8);
    }

    fn list(&mut self, count: usize, bits: u32) -> Result<Vec<u64>, GribError> {
        let list = (0..count).map(|_| self.next(bits)).collect();
        self.align();
        list
    }
}

/// Splits the message into its sections 1 and 3 to 7. Each must be there once, in order.
fn sections(message: &[u8]) -> Result<[Octets<'_>; 6], GribError> {
    const NAMES: [(u64, &str); 6] = [
        (1, "its section 1"),
        (3, "its section 3"),
        (4, "its section 4"),
        (5, "its section 5"),
        (6, "its section 6"),
        (7, "its section 7"),
    ];
    let whole = Octets(message, "its start");
    if message.len() > MOST_BYTES {
        return Err(wrong("length", message.len(), "at most 1 MiB"));
    }
    whole.expect(1, 4, u64::from(u32::from_be_bytes(*b"GRIB")), "first word", "GRIB")?;
    whole.expect(8, 1, 2, "edition", "2")?;
    let stated = whole.number(9, 8)?;
    match message.len() as u64 {
        length if length < stated => return Err(GribError::Cut("its end")),
        length if length > stated => return Err(wrong("stated length", stated, "its length")),
        _ => (),
    }
    let mut rest = whole.from(17)?;
    let mut found = [whole; 6];
    for (slot, (number, name)) in found.iter_mut().zip(NAMES) {
        loop {
            let head = Octets(rest, name);
            let (length, is) = (head.number(1, 4)? as usize, head.number(5, 1)?);
            if length < 5 {
                return Err(wrong("section's length", length, "at least 5"));
            }
            let (section, after) = rest.split_at_checked(length).ok_or(GribError::Cut(name))?;
            rest = after;
            // The second is the centre's own, and there may be none.
            if is == 2 && number == 3 {
                continue;
            }
            if is != number {
                return Err(wrong("section", is, "the next one"));
            }
            *slot = Octets(section, name);
            break;
        }
    }
    if rest == b"7777" { Ok(found) } else { Err(wrong("last section", rest.len(), "7777 alone")) }
}

/// The grid has to be the one this reads.
fn check_grid(grid: Octets) -> Result<(), GribError> {
    grid.expect(6, 1, 0, "grid's source", "0")?;
    grid.expect(7, 4, POINTS as u64, "number of points", "65160")?;
    grid.expect(11, 2, 0, "list of points in each row", "none")?;
    grid.expect(13, 2, 0, "grid template", "3.0")?;
    grid.expect(31, 4, WIDE as u64, "points along a row", "360")?;
    grid.expect(35, 4, HIGH as u64, "rows", "181")?;
    grid.expect(39, 4, 0, "basic angle", "0")?;
    for (first, is, wanted) in [
        (47, 90_000_000, "90° N"),
        (51, 0, "0° E"),
        (56, -90_000_000, "90° S"),
        (60, 359_000_000, "359° E"),
        (64, 1_000_000, "1°"),
        (68, 1_000_000, "1°"),
    ] {
        let found = grid.signed(first, 4)?;
        if found != is {
            return Err(wrong("grid", found, wanted));
        }
    }
    grid.expect(72, 1, 0, "scanning mode", "0, east and then south")
}

/// `10^power` as one division or multiplication's worth, with the same bits everywhere.
fn ten_to(power: u64) -> f64 {
    (0..power).fold(1.0, |product, _| product * 10.0)
}

/// What a forecast is of, and when.
fn product(product: Octets) -> Result<(u8, u8, (u8, f64), u32), GribError> {
    product.expect(6, 2, 0, "vertical coordinates", "none")?;
    let template = product.number(8, 2)?;
    if template != 0 && template != 8 {
        return Err(wrong("product template", template, "4.0 or 4.8"));
    }
    product.expect(18, 1, 1, "unit of time", "1, hours")?;
    let mut hours = product.number(19, 4)?;
    if template == 8 {
        // An average is over so many hours from there.
        product.expect(42, 1, 1, "number of time ranges", "1")?;
        product.expect(49, 1, 1, "unit of a time range", "1, hours")?;
        hours += product.number(50, 4)?;
    }
    if hours > 384 {
        return Err(wrong("hour", hours, "at most 384"));
    }
    let kind = product.number(23, 1)? as u8;
    let (scale, value) = (product.signed(24, 1)?, product.number(25, 4)?);
    let level = match scale {
        // Both missing: the surface needs no value.
        -127 => 0.0,
        0..=9 => value as f64 / ten_to(scale as u64),
        _ => return Err(wrong("surface's scale", scale, "0 to 9")),
    };
    Ok((product.number(10, 1)? as u8, product.number(11, 1)? as u8, (kind, level), hours as u32))
}

/// Which points have a value: `None` for all of them.
fn bitmap(section: Octets<'_>) -> Result<Option<&[u8]>, GribError> {
    match section.number(6, 1)? {
        255 => Ok(None),
        0 => {
            let bits = section.from(7)?;
            if bits.len() == POINTS.div_ceil(8) {
                Ok(Some(bits))
            } else {
                Err(wrong("bitmap's length", bits.len(), "8145"))
            }
        }
        other => Err(wrong("bitmap's kind", other, "0 or 255")),
    }
}

/// Unpacks template 5.3: groups of whole numbers, each its own width, of the first or second
/// differences along the points.
fn unpack(form: Octets, data: &[u8], wanted: usize) -> Result<Vec<f64>, GribError> {
    form.expect(6, 4, wanted as u64, "number of packed values", "its bitmap's")?;
    form.expect(10, 2, 3, "packing template", "5.3")?;
    let reference = f64::from(f32::from_bits(form.number(12, 4)? as u32));
    let (two, ten) = (form.signed(16, 2)?, form.signed(18, 2)?);
    if !reference.is_finite() {
        return Err(wrong("reference value", 0, "finite"));
    }
    if two.abs() > 40 {
        return Err(wrong("binary scale", two, "at most 40 either way"));
    }
    if !(0..=9).contains(&ten) {
        return Err(wrong("decimal scale", ten, "0 to 9"));
    }
    form.expect(22, 1, 1, "group splitting", "1, general")?;
    form.expect(23, 1, 0, "missing value management", "0, none")?;
    let bits = |first| match form.number(first, 1)? {
        bits @ 0..=32 => Ok(bits as u32),
        bits => Err(wrong("number of bits", bits, "at most 32")),
    };
    let (value_bits, width_bits, length_bits) = (bits(20)?, bits(37)?, bits(47)?);
    let groups = form.number(32, 4)? as usize;
    if groups == 0 || groups > wanted {
        return Err(wrong("number of groups", groups, "1 to its values"));
    }
    let order = form.number(48, 1)? as usize;
    if order != 1 && order != 2 {
        return Err(wrong("order of differences", order, "1 or 2"));
    }
    let extra = form.number(49, 1)? as usize;
    if !(1..=4).contains(&extra) {
        return Err(wrong("octets for a difference", extra, "1 to 4"));
    }
    if wanted < order {
        return Err(wrong("number of packed values", wanted, "at least its order"));
    }

    // The first values as they are, and what's been taken off every difference.
    let head = Octets(data, "its data");
    let first: Vec<i64> = (0..order).map(|k| head.signed(1 + k * extra, extra)).collect::<Result<_, _>>()?;
    let least = head.signed(1 + order * extra, extra)?;

    let mut bits = Bits { octets: head.from(1 + (order + 1) * extra)?, at: 0 };
    let bases = bits.list(groups, value_bits)?;
    let widths = bits.list(groups, width_bits)?;
    let mut lengths = bits.list(groups, length_bits)?;
    let (width_least, length_least) = (form.number(36, 1)?, form.number(38, 4)?);
    let length_step = form.number(42, 1)?;
    lengths.iter_mut().for_each(|length| *length = length_least + *length * length_step);
    lengths[groups - 1] = form.number(43, 4)?;
    let total: u64 = lengths.iter().sum();
    if total != wanted as u64 {
        return Err(wrong("groups' lengths together", total, "its number of values"));
    }

    let scale = if two < 0 { 1.0 / (1_u64 << -two) as f64 } else { (1_u64 << two) as f64 };
    let ten = ten_to(ten as u64);
    let mut values = Vec::with_capacity(wanted);
    let (mut last, mut before) = (0_i64, 0_i64);
    for ((base, width), length) in bases.into_iter().zip(widths).zip(lengths) {
        let width = width_least + width;
        if width > 32 {
            return Err(wrong("group's width", width, "at most 32"));
        }
        for _ in 0..length {
            let packed = (base + bits.next(width as u32)?) as i64;
            let at = values.len();
            let now = match first.get(at) {
                Some(value) => *value,
                None if order == 1 => last + packed + least,
                None => 2 * last - before + packed + least,
            };
            if now.abs() > FURTHEST {
                return Err(wrong("packed value", now, "within 2^40"));
            }
            (before, last) = (last, now);
            values.push((reference + now as f64 * scale) / ten);
        }
    }
    bits.align();
    if bits.at != bits.octets.len() * 8 {
        return Err(wrong("data's length", data.len(), "its groups'"));
    }
    Ok(values)
}

/// Reads one message, which is all of `message`.
pub fn decode(message: &[u8]) -> Result<Field, GribError> {
    let [stamp, grid, forecast, form, map, data] = sections(message)?;
    check_grid(grid)?;
    let (category, number, surface, hours) = product(forecast)?;
    stamp.expect(12, 1, 1, "reference time", "1, the forecast's start")?;
    let (year, month) = (stamp.number(13, 2)?, stamp.number(15, 1)?);
    let run = [year, month, stamp.number(16, 1)?, stamp.number(17, 1)?].map(|n| n as u16);
    let map = bitmap(map)?;
    let there = |point: usize| map.is_none_or(|map| map[point / 8] >> (7 - point % 8) & 1 == 1);
    let wanted = (0..POINTS).filter(|point| there(*point)).count();
    let mut packed = unpack(form, data.from(6)?, wanted)?.into_iter();
    let values = (0..POINTS)
        .map(|point| there(point).then(|| packed.next()).flatten().map_or(f32::NAN, |value| value as f32))
        .collect();
    Ok(Field { parameter: [message[6], category, number], surface, run, hours, values })
}
