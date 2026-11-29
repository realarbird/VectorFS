use super::{
    wire::{Feature, Layer, Value},
    *,
};
use prost::Message;
use std::mem::size_of;

// Borrowed preflight checks counts before Prost expands repeated empty messages or packed
// varints into heap objects. Groups are absent from MVT and rejected, without recursive parsing.
#[derive(Clone, Copy)]
struct Field<'a> {
    tag: u32,
    kind: u8,
    data: &'a [u8],
    value: u64,
}
fn varint(bytes: &mut &[u8]) -> Result<u64> {
    let mut n = 0;
    for i in 0..10 {
        let b = *bytes.first().ok_or(VectorError::Invalid("truncated varint"))?;
        *bytes = &bytes[1..];
        if i == 9 && b > 1 {
            return Err(VectorError::Invalid("varint overflow"));
        }
        n |= u64::from(b & 127) << (7 * i);
        if b & 128 == 0 {
            return Ok(n);
        }
    }
    Err(VectorError::Invalid("varint overflow"))
}
fn fields<'a>(mut b: &'a [u8], mut visit: impl FnMut(Field<'a>) -> Result<()>) -> Result<()> {
    while !b.is_empty() {
        let key = varint(&mut b)?;
        let tag = u32::try_from(key >> 3).map_err(|_| VectorError::Invalid("field tag"))?;
        if tag == 0 || tag >= (1 << 29) {
            return Err(VectorError::Invalid("field tag"));
        }
        let kind = (key & 7) as u8;
        let mut value = 0;
        let data = match kind {
            0 => {
                value = varint(&mut b)?;
                &[][..]
            }
            1 | 5 => {
                let n = if kind == 1 { 8 } else { 4 };
                let d = b.get(..n).ok_or(VectorError::Invalid("fixed field"))?;
                b = &b[n..];
                d
            }
            2 => {
                let n = usize::try_from(varint(&mut b)?).map_err(|_| VectorError::Invalid("field length"))?;
                let d = b.get(..n).ok_or(VectorError::Invalid("field length"))?;
                b = &b[n..];
                d
            }
            _ => return Err(VectorError::Invalid("wire type")),
        };
        visit(Field { tag, kind, data, value })?;
    }
    Ok(())
}
fn bump(n: &mut usize, max: usize, what: &'static str) -> Result<()> {
    *n += 1;
    if *n > max {
        return Err(VectorError::Limit(what));
    }
    Ok(())
}
fn string(b: &[u8]) -> Result<&str> {
    if b.len() > 4096 {
        return Err(VectorError::Limit("string"));
    }
    std::str::from_utf8(b).map_err(|_| VectorError::Invalid("UTF-8"))
}
fn packed(f: Field<'_>, count: &mut usize, max: usize) -> Result<()> {
    if f.kind == 0 {
        if f.value > u64::from(u32::MAX) {
            return Err(VectorError::Invalid("u32 overflow"));
        }
        bump(count, max, "packed integers")?;
    } else if f.kind == 2 {
        let mut b = f.data;
        while !b.is_empty() {
            if varint(&mut b)? > u64::from(u32::MAX) {
                return Err(VectorError::Invalid("u32 overflow"));
            }
            bump(count, max, "packed integers")?;
        }
    } else {
        return Err(VectorError::Invalid("packed wire type"));
    }
    Ok(())
}
/// The layers scenery reads; a far-sea tile's water alone.
const LAYERS: [&str; 6] = ["building", "water", "landuse", "landcover", "aeroway", "transportation"];
const FAR_SEA_LAYERS: [&str; 1] = ["water"];
fn layer(raw: &[u8], selected: &[&str]) -> Result<Option<Layer>> {
    let (mut name, mut version, mut extent) = (None, None, None);
    fields(raw, |f| {
        match f.tag {
            1 if f.kind == 2 && name.is_none() => name = Some(string(f.data)?),
            15 if f.kind == 0 && version.is_none() => version = Some(f.value),
            5 if f.kind == 0 && extent.is_none() => extent = Some(f.value),
            1 | 5 | 15 => return Err(VectorError::Invalid("duplicate/mistyped metadata")),
            _ => (),
        }
        Ok(())
    })?;
    let name = name.ok_or(VectorError::Invalid("missing layer name"))?;
    if !selected.contains(&name) {
        return Ok(None);
    }
    if version != Some(2) {
        return Err(VectorError::Invalid("requested layer version"));
    }
    if !extent.is_some_and(|e| e > 0 && e <= 1 << 20) {
        return Err(VectorError::Invalid("extent"));
    }
    let (mut features, mut keys, mut values) = (0, 0, 0);
    fields(raw, |f| {
        match f.tag {
            2 if f.kind == 2 => bump(&mut features, 65536, "features")?,
            3 if f.kind == 2 => {
                bump(&mut keys, 4096, "keys")?;
                string(f.data)?;
            }
            4 if f.kind == 2 => bump(&mut values, 65536, "values")?,
            2..=4 => return Err(VectorError::Invalid("layer child type")),
            _ => (),
        }
        Ok(())
    })?;
    Ok(Some(Layer::decode(raw)?))
}
fn value(raw: &[u8]) -> Result<Value> {
    let mut variants = 0;
    fields(raw, |f| {
        if (1..=7).contains(&f.tag) {
            bump(&mut variants, 1, "ambiguous Value")?;
            if f.tag == 1 {
                string(f.data)?;
            }
        }
        Ok(())
    })?;
    if variants != 1 {
        return Err(VectorError::Invalid("empty Value"));
    }
    let v = Value::decode(raw)?;
    if v.float.is_some_and(|x| !x.is_finite()) || v.double.is_some_and(|x| !x.is_finite()) {
        return Err(VectorError::Invalid("nonfinite value"));
    }
    Ok(v)
}
fn feature(raw: &[u8]) -> Result<Feature> {
    let (mut tags, mut geometry, mut ids, mut kinds) = (0, 0, 0, 0);
    let mut geometry_present = false;
    fields(raw, |f| {
        match f.tag {
            1 => bump(&mut ids, 1, "duplicate id")?,
            2 => packed(f, &mut tags, 256)?,
            3 => {
                if f.kind != 0 || f.value > 3 {
                    return Err(VectorError::Invalid("geometry enum"));
                }
                bump(&mut kinds, 1, "duplicate geometry type")?;
            }
            4 => {
                geometry_present = true;
                packed(f, &mut geometry, MAX_COORDINATES * 3)?;
            }
            _ => (),
        }
        Ok(())
    })?;
    if kinds == 0 || !geometry_present {
        return Err(VectorError::Invalid("missing feature type/geometry"));
    }
    if tags % 2 != 0 {
        return Err(VectorError::Invalid("odd tags"));
    }
    Ok(Feature::decode(raw)?)
}
struct Attributes<'a> {
    tags: &'a [u32],
    keys: &'a [String],
    values: &'a [Value],
}
impl Attributes<'_> {
    fn get(&self, key: &str) -> Option<&Value> {
        self.tags
            .as_chunks::<2>()
            .0
            .iter()
            .find(|p| self.keys[p[0] as usize] == key)
            .map(|p| &self.values[p[1] as usize])
    }
    fn text(&self, key: &str) -> Option<String> {
        self.get(key)?.string.clone()
    }
    fn number(&self, key: &str) -> Option<f64> {
        let v = self.get(key)?;
        v.double
            .or(v.float.map(f64::from))
            .or(v.int.map(|n| n as f64))
            .or(v.uint.map(|n| n as f64))
            .or(v.sint.map(|n| n as f64))
    }
    fn flag(&self, key: &str) -> Option<bool> {
        let v = self.get(key)?;
        v.boolean.or(v.int.map(|n| n != 0)).or(v.uint.map(|n| n != 0)).or(v.sint.map(|n| n != 0))
    }
}
fn geometry(kind: u32, commands: &[u32], extent: u32, emitted: &mut usize) -> Result<Option<Geometry>> {
    if !(1..=3).contains(&kind) || commands.is_empty() {
        return Err(VectorError::Invalid("geometry type/empty"));
    }
    let (mut x, mut y, mut pos) = (0_i32, 0_i32, 0);
    let mut parts: Vec<Vec<Point>> = Vec::new();
    let mut current = Vec::new();
    let mut closed = true;
    while pos < commands.len() {
        let word = commands[pos];
        pos += 1;
        let id = word & 7;
        let count = (word >> 3) as usize;
        if count == 0 {
            return Err(VectorError::Invalid("zero command count"));
        }
        if id == 7 {
            if kind != 3 || count != 1 || closed || current.len() < 3 {
                return Err(VectorError::Invalid("ClosePath order/count"));
            }
            parts.push(std::mem::take(&mut current));
            closed = true;
            continue;
        }
        if ![1, 2].contains(&id) || (kind == 1 && id != 1) {
            return Err(VectorError::Invalid("geometry command"));
        }
        if count > (commands.len() - pos) / 2 || count > MAX_COORDINATES.saturating_sub(*emitted) {
            return Err(VectorError::Limit("geometry coordinates"));
        }
        if id == 1 && kind != 1 {
            if count != 1 || (kind == 3 && !closed) {
                return Err(VectorError::Invalid("MoveTo order/count"));
            }
            if !current.is_empty() {
                if current.len() < 2 {
                    return Err(VectorError::Invalid("short line"));
                }
                parts.push(std::mem::take(&mut current));
            }
            closed = false;
        } else if id == 2 && (current.is_empty() || closed) {
            return Err(VectorError::Invalid("LineTo without MoveTo"));
        }
        for _ in 0..count {
            let dx = (commands[pos] >> 1) as i32 ^ -((commands[pos] & 1) as i32);
            let dy = (commands[pos + 1] >> 1) as i32 ^ -((commands[pos + 1] & 1) as i32);
            pos += 2;
            x = x.checked_add(dx).ok_or(VectorError::Invalid("coordinate overflow"))?;
            y = y.checked_add(dy).ok_or(VectorError::Invalid("coordinate overflow"))?;
            let bound = i64::from(extent) * 16;
            if i64::from(x).abs() > bound || i64::from(y).abs() > bound {
                return Err(VectorError::Limit("buffered coordinate"));
            }
            current.push(Point { x, y });
            *emitted += 1;
        }
    }
    if kind == 1 {
        return Ok(Some(Geometry::Points(current)));
    }
    if kind == 2 {
        if current.len() < 2 {
            return Err(VectorError::Invalid("short line"));
        }
        parts.push(current);
        return Ok(Some(Geometry::Lines(parts)));
    }
    if !closed {
        return Err(VectorError::Invalid("unclosed polygon"));
    }
    // All commands and coordinates have been validated before a feature-local drop, so a
    // degenerate ring cannot conceal a later command/count/overflow/limit violation.
    let mut zero_area = false;
    let mut polygons: Vec<Polygon> = Vec::new();
    for ring in parts {
        let area: i128 = ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .take(ring.len())
            .map(|(a, b)| i128::from(a.x) * i128::from(b.y) - i128::from(b.x) * i128::from(a.y))
            .sum();
        if area > 0 {
            polygons.push(Polygon { exterior: ring, holes: Vec::new() });
        } else if area < 0 {
            polygons.last_mut().ok_or(VectorError::Invalid("hole before exterior"))?.holes.push(ring);
        } else {
            zero_area = true;
        }
    }
    Ok((!zero_area).then_some(Geometry::Polygons(polygons)))
}

/// Decode the six scenery layers, or a far-sea tile's water alone. Structural/limit violations fail
/// the tile. Unknown geometry, zero-area rings and schema geometry mismatches skip only that feature
/// and increment its counter.
pub fn decode_tile(key: TileKey, generation: &str, bytes: &[u8]) -> Result<VectorTile> {
    let key = vector_key(key)?;
    let selected: &[&str] = if key.z == FAR_SEA_ZOOM { &FAR_SEA_LAYERS } else { &LAYERS };
    if generation.len() > 256 {
        return Err(VectorError::Limit("generation label"));
    }
    if bytes.len() > MAX_PBF_BYTES {
        return Err(VectorError::Limit("PBF"));
    }
    let mut tile = VectorTile {
        key,
        generation: generation.into(),
        content_hash: hash(bytes),
        buildings: Vec::new(),
        water: Vec::new(),
        landuse: Vec::new(),
        landcover: Vec::new(),
        aeroways: Vec::new(),
        transportation: Vec::new(),
        piers: Vec::new(),
        dropped_features: 0,
        decoded_bytes: 0,
        reusable_until: None,
    };
    let (mut layers, mut coordinates) = (0, 0);
    let mut names = BTreeSet::new();
    fields(bytes, |f| {
        if f.tag != 3 {
            return Ok(());
        }
        if f.kind != 2 {
            return Err(VectorError::Invalid("layer wire type"));
        }
        bump(&mut layers, 64, "layers")?;
        let Some(l) = layer(f.data, selected)? else {
            return Ok(());
        };
        let name = l.name.as_deref().unwrap();
        if !names.insert(name.to_owned()) {
            return Err(VectorError::Invalid("duplicate selected layer"));
        }
        let values: Vec<Value> = l.values.iter().map(|b| value(b)).collect::<Result<_>>()?;
        let extent = l.extent.unwrap_or(4096);
        for (ordinal, raw) in l.features.iter().enumerate() {
            let f = feature(raw)?;
            let mut seen = BTreeSet::new();
            for pair in f.tags.as_chunks::<2>().0 {
                if pair[0] as usize >= l.keys.len()
                    || pair[1] as usize >= values.len()
                    || !seen.insert(&l.keys[pair[0] as usize])
                {
                    return Err(VectorError::Invalid("tag index/duplicate attribute"));
                }
            }
            let attrs = Attributes { tags: &f.tags, keys: &l.keys, values: &values };
            let kind = f.kind.unwrap(); // Required field checked by feature preflight.
            if kind == 0 {
                tile.dropped_features += 1;
                continue;
            }
            let Some(geometry) = geometry(kind, &f.geometry, extent, &mut coordinates)? else {
                tile.dropped_features += 1;
                continue;
            };
            // The transportation layer's areas (piers, bridge decks) and points are in its schema
            // but aren't lines: piers are kept apart, the rest left out, none counted as drift.
            let pier = name == "transportation"
                && matches!(geometry, Geometry::Polygons(_))
                && attrs.text("class").as_deref() == Some("pier");
            if name == "transportation" && !pier && !matches!(geometry, Geometry::Lines(_)) {
                continue;
            }
            if !["aeroway", "transportation"].contains(&name) && !matches!(geometry, Geometry::Polygons(_)) {
                tile.dropped_features += 1;
                continue;
            }
            macro_rules! push {
                ($collection:ident,$attributes:expr) => {
                    tile.$collection.push(VectorFeature {
                        id: f.id,
                        ordinal: ordinal as u32,
                        extent,
                        geometry,
                        attributes: $attributes,
                    })
                };
            }
            match name {
                "building" => push!(
                    buildings,
                    Building {
                        render_height: attrs.number("render_height"),
                        render_min_height: attrs.number("render_min_height"),
                        hide_3d: attrs.flag("hide_3d"),
                        colour: attrs.text("colour")
                    }
                ),
                "water" => push!(
                    water,
                    Water {
                        class: attrs.text("class"),
                        intermittent: attrs.flag("intermittent"),
                        brunnel: attrs.text("brunnel")
                    }
                ),
                "landuse" => push!(landuse, Landuse { class: attrs.text("class") }),
                "landcover" => {
                    push!(
                        landcover,
                        Landcover { class: attrs.text("class"), subclass: attrs.text("subclass") }
                    )
                }
                "aeroway" => {
                    push!(aeroways, Aeroway { class: attrs.text("class"), reference: attrs.text("ref") })
                }
                "transportation" if pier => push!(
                    piers,
                    Transportation {
                        class: attrs.text("class"),
                        subclass: attrs.text("subclass"),
                        brunnel: attrs.text("brunnel"),
                        service: attrs.text("service"),
                        oneway: 0,
                        surface: attrs.text("surface"),
                    }
                ),
                "transportation" => push!(
                    transportation,
                    Transportation {
                        class: attrs.text("class"),
                        subclass: attrs.text("subclass"),
                        brunnel: attrs.text("brunnel"),
                        service: attrs.text("service"),
                        oneway: oneway(attrs.number("oneway")),
                        surface: attrs.text("surface"),
                    }
                ),
                _ => unreachable!(),
            }
        }
        Ok(())
    })?;
    tile.decoded_bytes = payload_size(&tile);
    Ok(tile)
}
fn geometry_bytes(g: &Geometry) -> usize {
    let points = |p: &Vec<Point>| p.capacity() * size_of::<Point>();
    match g {
        Geometry::Points(p) => points(p),
        Geometry::Lines(l) => l.capacity() * size_of::<Vec<Point>>() + l.iter().map(points).sum::<usize>(),
        Geometry::Polygons(p) => {
            p.capacity() * size_of::<Polygon>()
                + p.iter()
                    .map(|p| {
                        points(&p.exterior)
                            + p.holes.capacity() * size_of::<Vec<Point>>()
                            + p.holes.iter().map(points).sum::<usize>()
                    })
                    .sum::<usize>()
        }
    }
}
fn payload_size(t: &VectorTile) -> usize {
    fn features<A>(v: &Vec<VectorFeature<A>>, attrs: impl Fn(&A) -> usize) -> usize {
        v.capacity() * size_of::<VectorFeature<A>>()
            + v.iter().map(|f| geometry_bytes(&f.geometry) + attrs(&f.attributes)).sum::<usize>()
    }
    let text = |s: &Option<String>| s.as_ref().map_or(0, String::capacity);
    size_of::<VectorTile>()
        + t.generation.capacity()
        + t.content_hash.capacity()
        + features(&t.buildings, |a| text(&a.colour))
        + features(&t.water, |a| text(&a.class) + text(&a.brunnel))
        + features(&t.landuse, |a| text(&a.class))
        + features(&t.landcover, |a| text(&a.class) + text(&a.subclass))
        + features(&t.aeroways, |a| text(&a.class) + text(&a.reference))
        + features(&t.transportation, |a| {
            text(&a.class) + text(&a.subclass) + text(&a.brunnel) + text(&a.service) + text(&a.surface)
        })
        + features(&t.piers, |a| {
            text(&a.class) + text(&a.subclass) + text(&a.brunnel) + text(&a.service) + text(&a.surface)
        })
}
/// OpenMapTiles' `oneway`: 1 along the line, -1 against it, 0 (or absent) both ways. Not
/// `signum`, which makes 0 one way: `0.0_f64.signum()` is 1.
fn oneway(value: Option<f64>) -> i8 {
    match value {
        Some(n) if n > 0.0 => 1,
        Some(n) if n < 0.0 => -1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests;
