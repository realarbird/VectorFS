//! Taxiways and aprons at an airport without a bake, generated from the aeroway layer of the
//! streamed vector tiles (`docs/design/m8-pavement.md`, part 5 step 2).
//!
//! The scenery's vector stream fetches the airport's area ahead of the buildings
//! (`Scenery::update`) and offers each tile here. Once every tile has come, the layout is
//! generated, once. It's installed only while a flight is held before its start: a taxiway
//! appearing under a rolling aircraft would be a step in the ground, and a recording's identity
//! would change partway through. A layout that comes later waits for the next flight.
//!
//! All or nothing: a partial layout would put false edges where a tile is missing, so a tile that
//! fails gives up the layout, and the flight flies runway-only with a notice saying why. A tile
//! that got no answer (`VectorError::Unreached`) hasn't failed: the stream asks for it again, and
//! the load keeps collecting, so a later flight here can take the layout
//! (`docs/design/m8-pavement-retry.md`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use anyhow::Result;
use vfs_airport::NearTile;
use vfs_world::airports::Airport;
use vfs_world::pavement::{GeneratedPavement, PavementLayout, area, generate, has_bake};
use vfs_world::tiles::TileKey;
use vfs_world::vector::{VectorError, VectorTile};

/// What a flight without a layout says, before why.
pub const NOTICE: &str = "Taxiways and aprons aren't loaded here: off the runways the ground is grass.";

/// How much the area's tiles are wanted: ahead of every building tile, whose priority is minus
/// its distance in tiles (`Scenery::update`).
pub const PRIORITY: f32 = 1.0e3;

/// Whether a generated layout is drawn with KJAC's yellow centrelines and blue edge lights, or as
/// its asphalt alone: the user's choice (`docs/design/m8-pavement.md`, "The user's choice"), here
/// the lead's recommendation until they choose.
pub const PAINT_AND_LIGHTS: bool = true;

/// Why there's no layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// No tile cache (`VFS_CACHE` in a checkout), so no vector stream.
    NoCache,
    /// Offline, and a tile isn't in the cache.
    Offline,
    /// A tile couldn't be fetched.
    Unavailable,
    /// A tile didn't decode.
    Undecodable,
    /// The tiles hadn't all come when the flight started.
    Late,
    /// The tiles came, but gave no valid layout.
    NotMade,
    /// A tile got no answer, and is asked for again.
    Unanswered,
}

impl Missing {
    pub fn reason(self) -> &'static str {
        match self {
            Self::NoCache => "There's no tile cache to fetch their tiles into.",
            Self::Offline => "VectorFS is offline, and their tiles aren't cached.",
            Self::Unavailable => "One of their tiles couldn't be fetched.",
            Self::Undecodable => "One of their tiles didn't decode.",
            Self::Late => "Their tiles hadn't arrived when the flight started; the next flight takes them.",
            Self::NotMade => "Their tiles didn't make a valid layout.",
            Self::Unanswered => {
                "One of their tiles got no answer. It's asked for again, and the next flight here takes them once they come."
            }
        }
    }

    /// What a failed tile means for the layout. `None`: not a failure, as the stream takes
    /// OpenFreeMap's newer planet and fetches the tile again (`Scenery::update`), or asks again
    /// for a tile that got no answer (m8-vector-retry.md).
    fn of(error: &VectorError) -> Option<Self> {
        match error {
            VectorError::SourceGenerationChanged | VectorError::Unreached(_) => None,
            VectorError::Invalid("offline cache miss") => Some(Self::Offline),
            VectorError::Protobuf(_) | VectorError::Invalid(_) => Some(Self::Undecodable),
            _ => Some(Self::Unavailable),
        }
    }
}

enum State {
    /// Collecting the area's tiles.
    Waiting(BTreeMap<TileKey, Arc<VectorTile>>),
    /// Generated, and not yet installed.
    Ready(GeneratedPavement),
    /// Installed in the world's surface: as it was made, and as it's drawn.
    Installed(GeneratedPavement, Box<PavementLayout>),
    GaveUp(Missing),
}

/// One airport's generated pavement, from its tiles to the world's surface.
pub struct PavementLoad {
    airport: Airport,
    area: Vec<TileKey>,
    state: State,
    /// The area's tiles that got no answer and haven't come since: still to come, asked for again.
    unanswered: BTreeSet<TileKey>,
    /// The building footprints and the water of each of the area's tiles that has come, whatever
    /// became of the layout: what an airport's Tier 2 fixtures keep clear of.
    near: BTreeMap<TileKey, NearTile>,
}

/// `ring` of a feature of `extent` in tile `key`, as `(lat_rad, lon_rad)`, or `None` where it's no ring
/// or runs far out of the tile.
fn geodetic(key: TileKey, extent: u32, ring: &[vfs_world::vector::Point]) -> Option<Vec<(f64, f64)>> {
    let bound = i64::from(extent) * 16;
    if ring.len() < 3 || ring.iter().any(|p| i64::from(p.x).abs() > bound || i64::from(p.y).abs() > bound) {
        return None;
    }
    let (n, extent) = (f64::from(1_u32 << key.z), f64::from(extent));
    let at = |p: &vfs_world::vector::Point| {
        let u = (f64::from(key.x) + f64::from(p.x) / extent) / n;
        let v = (f64::from(key.y) + f64::from(p.y) / extent) / n;
        (vfs_world::tiles::inverse_mercator_v(v), u * std::f64::consts::TAU - std::f64::consts::PI)
    };
    Some(ring.iter().map(at).collect())
}

/// The outlines of a tile's water that's seen.
fn outlines(
    key: TileKey,
    water: &[vfs_world::vector::VectorFeature<vfs_world::vector::Water>],
) -> Vec<vfs_airport::WaterOutline> {
    let mut out = Vec::new();
    for feature in water.iter().filter(|f| f.seen()) {
        let vfs_world::vector::Geometry::Polygons(polygons) = &feature.geometry else { continue };
        out.extend(polygons.iter().filter_map(|polygon| {
            let rings = std::iter::once(&polygon.exterior).chain(&polygon.holes);
            let rings: Option<_> = rings.map(|ring| geodetic(key, feature.extent, ring)).collect();
            Some(vfs_airport::WaterOutline { rings: rings? })
        }));
    }
    out
}

/// The footprints of a tile's buildings that are drawn.
fn footprints(
    key: TileKey,
    buildings: &[vfs_world::vector::VectorFeature<vfs_world::vector::Building>],
) -> Vec<vfs_airport::BuildingFootprint> {
    let mut out = Vec::new();
    for feature in buildings {
        if feature.attributes.hide_3d == Some(true) || feature.extent == 0 || feature.extent > 1 << 20 {
            continue;
        }
        let vfs_world::vector::Geometry::Polygons(polygons) = &feature.geometry else { continue };
        let rings = polygons.iter().filter_map(|p| geodetic(key, feature.extent, &p.exterior));
        out.extend(rings.map(|ring| vfs_airport::BuildingFootprint { ring }));
    }
    out
}

impl PavementLoad {
    /// `airport`'s generated pavement, or `None` for an airport with a bake, which keeps it.
    /// `cache`: whether there is a tile cache, and so a vector stream to fetch the tiles.
    pub fn new(airport: &Airport, cache: bool) -> Option<Self> {
        (!has_bake(airport)).then(|| Self::generating(airport, cache))
    }

    /// As `new`, whether or not the airport has a bake.
    fn generating(airport: &Airport, cache: bool) -> Self {
        let (area, state) = match area(airport) {
            _ if !cache => (Vec::new(), State::GaveUp(Missing::NoCache)),
            Ok(keys) => (keys, State::Waiting(BTreeMap::new())),
            Err(error) => {
                log::warn!("pavement: no area at {}: {error}", airport.icao);
                (Vec::new(), State::GaveUp(Missing::NotMade))
            }
        };
        Self { airport: airport.clone(), area, state, unanswered: BTreeSet::new(), near: BTreeMap::new() }
    }

    /// The tiles still to come, to ask the stream for: the area's while collecting, else none.
    pub fn wanted(&self) -> &[TileKey] {
        if matches!(self.state, State::Waiting(_)) { &self.area } else { &[] }
    }

    /// The area's tiles that haven't been taken, to offer where they're resident. Unlike `wanted`,
    /// they're not none once the layout is given up: their buildings and water are still drawn.
    pub fn untaken(&self) -> Vec<TileKey> {
        self.area.iter().copied().filter(|key| !self.near.contains_key(key)).collect()
    }

    /// Takes a tile that has arrived or is resident. Tiles outside the area are ignored. Its
    /// buildings and water are kept; once the area is complete, generates the layout.
    pub fn offer(&mut self, tile: &Arc<VectorTile>) {
        if self.area.binary_search(&tile.key).is_err() {
            return;
        }
        self.near.entry(tile.key).or_insert_with(|| {
            NearTile::new(footprints(tile.key, &tile.buildings), outlines(tile.key, &tile.water))
        });
        let State::Waiting(tiles) = &mut self.state else { return };
        self.unanswered.remove(&tile.key);
        tiles.insert(tile.key, Arc::clone(tile));
        if tiles.len() < self.area.len() {
            return;
        }
        let ordered: Vec<&VectorTile> = tiles.values().map(Arc::as_ref).collect();
        self.state = match generate(&self.airport, &ordered) {
            Ok(layout) => {
                let report = layout.report();
                log::info!(
                    "pavement: generated {} at {}: {} features, {} vertices, from {} tiles",
                    layout.hash(),
                    self.airport.icao,
                    report.features,
                    report.vertices,
                    report.tiles
                );
                State::Ready(layout)
            }
            Err(error) => {
                log::warn!("pavement: no layout at {}: {error}", self.airport.icao);
                State::GaveUp(Missing::NotMade)
            }
        };
    }

    /// A tile of the area failed to come.
    pub fn failed(&mut self, key: TileKey, error: &VectorError) {
        if !matches!(self.state, State::Waiting(_)) || self.area.binary_search(&key).is_err() {
            return;
        }
        if let Some(missing) = Missing::of(error) {
            log::warn!("pavement: tile 14/{}/{} at {}: {error}", key.x, key.y, self.airport.icao);
            self.state = State::GaveUp(missing);
        } else if matches!(error, VectorError::Unreached(_)) {
            let (x, y, icao) = (key.x, key.y, &self.airport.icao);
            if self.unanswered.insert(key) {
                log::warn!("pavement: tile 14/{x}/{y} at {icao}: {error}; asked for again");
            } else {
                log::debug!("pavement: tile 14/{x}/{y} at {icao}: {error}; asked for again");
            }
        }
    }

    /// The stream took OpenFreeMap's newer planet: what was collected is of the old one, and a
    /// layout's tiles must be of one planet. The area is collected afresh, so a tile that got no
    /// answer of the old planet is still to be asked of the new (Antigravity's review).
    /// A layout already made stays, and so do the buildings and water of its tiles.
    pub fn restart(&mut self) {
        match &mut self.state {
            State::Waiting(tiles) => {
                tiles.clear();
                self.unanswered.clear();
                self.near.clear();
            }
            State::GaveUp(_) => self.near.clear(),
            State::Ready(_) | State::Installed(..) => {}
        }
    }

    /// Whether the start may stop waiting for the pavement: its layout is made or given up, or a
    /// tile got no answer and hasn't come since.
    pub fn settled(&self) -> bool {
        !self.waiting() || !self.unanswered.is_empty()
    }

    /// Whether the area's tiles are still being collected.
    pub fn waiting(&self) -> bool {
        matches!(self.state, State::Waiting(_))
    }

    /// Installs a made layout with `install`, but only while the flight is held before its start
    /// (`before_start`), as it was made and as it's drawn. Returns whether it installed one. A layout
    /// `install` refuses is given up.
    pub fn install(
        &mut self,
        before_start: bool,
        install: impl FnOnce(&GeneratedPavement, &PavementLayout) -> Result<()>,
    ) -> bool {
        let State::Ready(layout) = &self.state else { return false };
        if !before_start {
            return false;
        }
        let installed = PavementLayout::generated(&self.airport, layout)
            .map_err(anyhow::Error::from)
            .and_then(|drawn| install(layout, &drawn).map(|()| drawn));
        let state = std::mem::replace(&mut self.state, State::GaveUp(Missing::NotMade));
        match (installed, state) {
            (Ok(drawn), State::Ready(layout)) => {
                self.state = State::Installed(layout, Box::new(drawn));
                return true;
            }
            (Err(error), _) => log::warn!("pavement: layout at {} refused: {error:#}", self.airport.icao),
            _ => {}
        }
        false
    }

    /// The layout installed, to put back if the world goes back to this airport.
    pub fn installed(&self) -> Option<&GeneratedPavement> {
        match &self.state {
            State::Installed(layout, _) => Some(layout),
            _ => None,
        }
    }

    /// The layout installed, as it's drawn: what the airport's fixtures keep clear of.
    pub fn drawn(&self) -> Option<&PavementLayout> {
        match &self.state {
            State::Installed(_, drawn) => Some(drawn),
            _ => None,
        }
    }

    /// The buildings and the water in the area's tiles that have come, the same in whatever order they
    /// came.
    pub fn near(&self) -> Vec<&NearTile> {
        self.near.values().collect()
    }

    /// Those buildings, all together.
    #[cfg(test)]
    pub fn buildings(&self) -> Vec<vfs_airport::BuildingFootprint> {
        self.near.values().flat_map(NearTile::buildings).cloned().collect()
    }

    /// That water, likewise.
    #[cfg(test)]
    pub fn water(&self) -> Vec<&vfs_airport::WaterOutline> {
        self.near.values().flat_map(NearTile::water).collect()
    }

    /// Why a flight started now flies without the layout, or `None` with it installed.
    pub fn missing(&self) -> Option<Missing> {
        match self.state {
            State::Installed(..) => None,
            State::GaveUp(missing) => Some(missing),
            State::Waiting(_) if !self.unanswered.is_empty() => Some(Missing::Unanswered),
            State::Waiting(_) | State::Ready(_) => Some(Missing::Late),
        }
    }

    /// The flight's notice when it flies without the layout: what's missing, and why.
    pub fn notice(&self) -> Option<String> {
        self.missing().map(|missing| format!("{NOTICE} {}", missing.reason()))
    }
}

/// Whether a held flight may start: terrain under the aircraft is resident, and the view and the
/// pavement have settled, or loading has taken `limit`, after which the flight starts
/// runway-only.
pub fn may_start(
    terrain_ready: bool,
    world_settled: bool,
    pavement_settled: bool,
    loading: f64,
    limit: f64,
) -> bool {
    terrain_ready && ((world_settled && pavement_settled) || loading > limit)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vfs_world::geoid::Geoid;
    use vfs_world::surface::SurfaceSnapshot;
    use vfs_world::vector::decode_tile;

    /// The KJAC fixtures' planet (`vfs-world/tests/fixtures/vector/kjac/README.md`).
    const GENERATION: &str = "0d6c0060f370a3cceb3a155ca10c9b107a843e26e23174bc73174d1f31b7a45d";

    fn kjac() -> Airport {
        crate::world::airport("KJAC").expect("KJAC")
    }

    /// KJAC's whole area, 12 tiles, from vfs-world's fixtures. KJAC has a bake, so these tests
    /// generate there with `generating`, as the app does at an airport without one.
    pub(crate) fn tiles() -> Vec<Arc<VectorTile>> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../vfs-world/tests/fixtures/vector/kjac");
        area(&kjac())
            .unwrap()
            .into_iter()
            .map(|k| {
                let bytes = std::fs::read(format!("{dir}/14-{}-{}.pbf", k.x, k.y)).expect("fixture tile");
                Arc::new(decode_tile(k, GENERATION, &bytes).expect("decodes"))
            })
            .collect()
    }

    /// KJAC's runways alone, as a surface without a layout has them.
    fn surface() -> SurfaceSnapshot {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let geoid = Geoid::parse_pgm(&std::fs::read(path).expect("geoid file")).expect("geoid");
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        surface.set_runways(&kjac().runways).expect("runways");
        surface
    }

    fn install(load: &mut PavementLoad, before_start: bool, surface: &mut SurfaceSnapshot) -> bool {
        let airport = kjac();
        load.install(before_start, |layout, _| Ok(surface.set_airport_generated(&airport, layout)?))
    }

    const LIMIT: f64 = 15.0;

    #[test]
    fn an_airport_with_a_bake_keeps_it_and_one_without_a_cache_gives_up() {
        assert!(PavementLoad::new(&kjac(), true).is_none());
        let kbos = crate::world::airport("KBOS").unwrap();
        let load = PavementLoad::new(&kbos, false).expect("KBOS has no bake");
        assert!(load.settled() && load.wanted().is_empty());
        assert_eq!(load.missing(), Some(Missing::NoCache));
        let waiting = PavementLoad::new(&kbos, true).unwrap();
        assert!(!waiting.settled());
        assert_eq!(waiting.wanted(), area(&kbos).unwrap().as_slice());
    }

    /// Gate 6: a needed tile missing offline, and a tile that doesn't decode, each leave the
    /// surface runway-only, with the notice, and the flight starts by its normal rule.
    #[test]
    fn gate_6_a_missing_or_undecodable_tile_leaves_the_runways_alone_with_the_notice() {
        let tiles = tiles();
        let runway_only = surface().patch_hash().to_owned();
        let garbage = decode_tile(tiles[5].key, GENERATION, b"\x0a\x05not a tile").unwrap_err();
        let offline = VectorError::Invalid("offline cache miss");
        for (error, missing) in [(&offline, Missing::Offline), (&garbage, Missing::Undecodable)] {
            let mut load = PavementLoad::generating(&kjac(), true);
            // Not settled while a tile is to come: the start waits for it, up to the limit.
            assert!(!may_start(true, true, load.settled(), 1.0, LIMIT));
            for tile in tiles.iter().filter(|t| t.key != tiles[5].key) {
                load.offer(tile);
            }
            load.failed(tiles[5].key, error);
            // The tile coming after all doesn't revive it: all or nothing.
            load.offer(&tiles[5]);
            assert!(load.settled() && load.wanted().is_empty());
            assert!(may_start(true, true, load.settled(), 1.0, LIMIT), "starts by the normal rule");
            let mut surface = surface();
            assert!(!install(&mut load, true, &mut surface));
            assert_eq!(surface.patch_hash(), runway_only, "runway-only");
            assert_eq!(load.missing(), Some(missing));
            let notice = load.notice().unwrap();
            assert!(notice.starts_with(NOTICE) && notice.ends_with(missing.reason()), "{notice}");
        }
        // A newer planet isn't a failure: the stream fetches the tile again.
        let mut load = PavementLoad::generating(&kjac(), true);
        load.offer(&tiles[0]);
        load.failed(tiles[5].key, &VectorError::SourceGenerationChanged);
        load.restart();
        assert!(!load.settled());
        for tile in &tiles {
            load.offer(tile);
        }
        assert!(load.settled() && load.missing() == Some(Missing::Late), "made, not yet installed");
    }

    /// m8-pavement-retry.md, gate 1: a tile that got no answer is still to come, not failed.
    #[test]
    fn a_tile_that_got_no_answer_doesnt_give_up_the_layout() {
        let tiles = tiles();
        let unreached = || VectorError::Unreached("offline".into());
        let runway_only = surface().patch_hash().to_owned();

        // (a) Settled, so the start doesn't wait for it; still wanting the area; and once every
        // tile has come, the layout is made and the next held flight installs it.
        let mut load = PavementLoad::generating(&kjac(), true);
        load.failed(tiles[5].key, &unreached());
        assert!(load.settled(), "the start doesn't wait for a tile that got no answer");
        assert!(may_start(true, true, load.settled(), 1.0, LIMIT));
        assert_eq!(load.wanted(), area(&kjac()).unwrap().as_slice());
        assert_eq!(load.missing(), Some(Missing::Unanswered));
        let notice = load.notice().unwrap();
        assert!(notice.starts_with(NOTICE) && notice.ends_with(Missing::Unanswered.reason()), "{notice}");
        load.failed(tiles[5].key, &unreached());
        assert_eq!(load.missing(), Some(Missing::Unanswered), "asked again, and unanswered again");
        for tile in &tiles {
            load.offer(tile);
        }
        assert!(load.settled() && load.wanted().is_empty());
        let mut ground = surface();
        assert!(install(&mut load, true, &mut ground));
        assert_ne!(ground.patch_hash(), runway_only);
        assert_eq!((load.missing(), load.notice()), (None, None));

        // (b) The unanswered tile comes while another is still to come: the start waits again,
        // by its normal rule.
        let mut load = PavementLoad::generating(&kjac(), true);
        load.failed(tiles[5].key, &unreached());
        assert!(load.settled());
        load.offer(&tiles[5]);
        assert!(!load.settled(), "waiting for the rest");
        assert!(!may_start(true, true, load.settled(), 1.0, LIMIT));
        assert!(may_start(true, true, load.settled(), LIMIT + 0.5, LIMIT));
        assert_eq!(load.missing(), Some(Missing::Late));

        // (c) Another tile's final failure gives up, as before.
        let mut load = PavementLoad::generating(&kjac(), true);
        load.failed(tiles[5].key, &unreached());
        load.failed(tiles[6].key, &VectorError::Http("connection reset".into()));
        assert!(load.settled() && load.wanted().is_empty());
        assert_eq!(load.missing(), Some(Missing::Unavailable));
        for tile in &tiles {
            load.offer(tile);
        }
        let mut ground = surface();
        assert!(!install(&mut load, true, &mut ground), "all or nothing");
        assert_eq!(ground.patch_hash(), runway_only);
    }

    /// m8-pavement-retry.md, the review follow-up: a newer planet collects the area afresh, a
    /// tile that got no answer of the old planet included.
    #[test]
    fn a_newer_planet_asks_again_for_a_tile_that_got_no_answer() {
        let tiles = tiles();
        let unreached = || VectorError::Unreached("offline".into());
        let runway_only = surface().patch_hash().to_owned();

        // (a) The start waits for the fresh collection by its normal rule.
        let mut load = PavementLoad::generating(&kjac(), true);
        load.failed(tiles[5].key, &unreached());
        assert!(load.settled());
        load.offer(&tiles[0]);
        load.failed(tiles[1].key, &VectorError::SourceGenerationChanged);
        load.restart();
        assert!(!load.settled(), "the newer planet hasn't been asked for tile 5 yet");
        assert!(!may_start(true, true, load.settled(), 1.0, LIMIT));
        assert!(may_start(true, true, load.settled(), LIMIT + 0.5, LIMIT));
        assert_eq!(load.missing(), Some(Missing::Late));
        assert_eq!(load.wanted(), area(&kjac()).unwrap().as_slice());

        // (b) No answer of the newer planet either: unanswered again.
        load.failed(tiles[5].key, &unreached());
        assert!(load.settled());
        assert_eq!(load.missing(), Some(Missing::Unanswered));

        // (c) Every tile comes: the layout is made, and the next held flight installs it.
        for tile in &tiles {
            load.offer(tile);
        }
        let mut ground = surface();
        assert!(install(&mut load, true, &mut ground));
        assert_ne!(ground.patch_hash(), runway_only);
        assert_eq!(load.missing(), None);
    }

    /// Gate 6: a layout ready after the flight started isn't installed, and the surface's patch
    /// hash stays the same through the flight; the next flight installs it.
    #[test]
    fn gate_6_a_layout_made_during_a_flight_waits_for_the_next() {
        let tiles = tiles();
        let mut load = PavementLoad::generating(&kjac(), true);
        let mut surface = surface();
        let runway_only = surface.patch_hash().to_owned();
        for tile in &tiles[..6] {
            load.offer(tile);
        }
        // The limit passes: the flight starts runway-only, saying the tiles were late.
        assert!(!may_start(true, true, load.settled(), LIMIT - 0.5, LIMIT));
        assert!(may_start(true, true, load.settled(), LIMIT + 0.5, LIMIT));
        assert_eq!(load.missing(), Some(Missing::Late));
        // The rest come during the flight. Each frame of it offers the layout; none takes it.
        for tile in &tiles[6..] {
            load.offer(tile);
        }
        for _ in 0..3 {
            assert!(!install(&mut load, false, &mut surface));
            assert_eq!(surface.patch_hash(), runway_only);
        }
        assert!(load.notice().unwrap().ends_with(Missing::Late.reason()));
        // The next flight, held before its start, takes it.
        assert!(install(&mut load, true, &mut surface));
        assert_ne!(surface.patch_hash(), runway_only);
        assert!(surface.has_pavement());
        assert_eq!((load.missing(), load.notice()), (None, None));
        // Once installed, there's nothing more to install.
        let installed = surface.patch_hash().to_owned();
        assert!(!install(&mut load, true, &mut surface));
        assert_eq!(surface.patch_hash(), installed);
    }

    /// The same tiles, offered in any order, make the same layout as vfs-world's generator.
    #[test]
    fn the_layout_is_the_generators_whatever_order_the_tiles_come_in() {
        let tiles = tiles();
        let refs: Vec<&VectorTile> = tiles.iter().map(Arc::as_ref).collect();
        let expected = generate(&kjac(), &refs).unwrap().hash();
        for order in [tiles.clone(), tiles.iter().rev().cloned().collect()] {
            let mut load = PavementLoad::generating(&kjac(), true);
            for tile in &order {
                load.offer(tile);
            }
            let mut hash = None;
            assert!(load.install(true, |layout, _| {
                hash = Some(layout.hash());
                Ok(())
            }));
            assert_eq!(hash.as_deref(), Some(expected.as_str()));
        }
    }

    #[test]
    fn a_refused_layout_is_given_up() {
        let mut load = PavementLoad::generating(&kjac(), true);
        for tile in &tiles() {
            load.offer(tile);
        }
        assert!(!load.install(true, |_, _| anyhow::bail!("no")));
        assert_eq!(load.missing(), Some(Missing::NotMade));
    }

    /// Gate W4 of m8-real-windsocks.md: with an airport's real tiles, no mapped windsock stands on a
    /// runway, a taxiway or an apron, or in a building, as this measures it by itself from the mast's
    /// middle. `VFS_WINDSOCK_TILES` has the tiles, `ICAO-x-y.pbf`, and `VFS_WINDSOCK_AIRPORTS` the codes.
    #[test]
    #[ignore = "reads the airports' tiles from VFS_WINDSOCK_TILES"]
    fn no_mapped_windsock_stands_on_what_the_tiles_draw() {
        use vfs_world::airports::metres_per_radian;
        use vfs_world::pavement::PavementLayout;
        use vfs_world::windsocks::windsocks_at;
        let dir = std::env::var("VFS_WINDSOCK_TILES").unwrap();
        let (mut mapped, mut standing) = (0, 0);
        for icao in std::env::var("VFS_WINDSOCK_AIRPORTS").unwrap().split_whitespace() {
            let airport = crate::world::airport(icao).unwrap();
            let mut load = PavementLoad::generating(&airport, true);
            for k in area(&airport).unwrap() {
                let path = format!("{dir}/{icao}-{}-{}.pbf", k.x, k.y);
                let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
                load.offer(&Arc::new(decode_tile(k, "test", &bytes).unwrap()));
            }
            let State::Ready(generated) = &load.state else { panic!("{icao}: no pavement") };
            let layout = PavementLayout::generated(&airport, generated).unwrap();
            let (buildings, water) = (load.buildings(), load.water());
            let near = vfs_airport::Near { water: &water, ..vfs_airport::Near::buildings(&buildings) };
            let kit = vfs_airport::procedural_kit(&airport, Some(&layout), near, true);
            let [north, east] = metres_per_radian(airport.lat);
            let (mut stands, mut why) = (0, BTreeMap::<&str, usize>::new());
            for sock in windsocks_at(&airport) {
                let (lat, lon) = sock.position();
                let from = |p: [f64; 2]| [(p[0] - lat) * north, (p[1] - lon) * east];
                let crossings = |ring: &mut dyn Iterator<Item = [f64; 2]>| {
                    let ring: Vec<_> = ring.map(from).collect();
                    let next = ring.iter().skip(1).chain(&ring[..1]);
                    let crosses = |(a, b): &(&[f64; 2], &[f64; 2])| {
                        (a[0] > 0.0) != (b[0] > 0.0) && a[1] + (b[1] - a[1]) * a[0] / (a[0] - b[0]) > 0.0
                    };
                    ring.iter().zip(next).filter(crosses).count()
                };
                let to_line = |a: [f64; 2], b: [f64; 2]| {
                    let (a, b) = (from(a), from(b));
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let t = -(a[0] * d[0] + a[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9);
                    let t = t.clamp(0.0, 1.0);
                    (a[0] + t * d[0]).hypot(a[1] + t * d[1])
                };
                let on_runway = airport.runways.iter().any(|r| sock.from_runway(r) < 0.5 * r.width + 3.0);
                let on_taxiway = layout
                    .taxiways()
                    .iter()
                    .any(|t| t.points.windows(2).any(|w| to_line(w[0], w[1]) < 0.5 * t.width_m));
                let on_apron = layout.aprons().iter().any(|apron| {
                    apron.rings.iter().map(|r| crossings(&mut r.iter().copied())).sum::<usize>() % 2 == 1
                });
                let in_building =
                    buildings.iter().any(|b| crossings(&mut b.ring.iter().map(|p| [p.0, p.1])) % 2 == 1);
                let reasons = [
                    (on_runway, "a runway"),
                    (on_taxiway, "a taxiway"),
                    (on_apron, "an apron"),
                    (in_building, "a building"),
                ];
                let on: Vec<_> = reasons.iter().filter(|r| r.0).map(|r| r.1).collect();
                let id = format!("{}{}", vfs_airport::MAPPED_WINDSOCK, sock.node);
                if kit.structures.iter().any(|s| s.id == id) {
                    assert!(on.is_empty(), "{icao}: {id} stands on {on:?}");
                    stands += 1;
                } else {
                    // Left out with its middle clear, it's the mast's foot that reaches in.
                    *why.entry(on.first().copied().unwrap_or("an edge, by its foot")).or_default() += 1;
                }
            }
            let all = windsocks_at(&airport).len();
            println!("{icao}: {all} mapped, {stands} stand, left out on {why:?}");
            (mapped, standing) = (mapped + all, standing + stands);
        }
        println!("{mapped} mapped, {standing} stand");
    }

    /// How far `foot` is from the nearest of `rings`, metres, or 0 inside an odd number of them. Both are in
    /// metres from the same place. Worked out from points 0.5 m apart over the foot, apart from the code.
    fn off(foot: &[[f64; 2]; 4], rings: &[Vec<[f64; 2]>]) -> f64 {
        let [a, b, _, d] = foot;
        let cells = |i: usize| (0..=12).map(move |j| [i as f64 / 12.0, f64::from(j) / 12.0]);
        let point = |[s, t]: [f64; 2]| [0, 1].map(|k| a[k] + s * (b[k] - a[k]) + t * (d[k] - a[k]));
        let mut nearest = f64::INFINITY;
        for p in (0..=12).flat_map(cells).map(point) {
            let mut crossed = 0;
            for ring in rings {
                for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let along = (p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1];
                    let t = (along / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
                    nearest = nearest.min((p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1]));
                    if (a[1] <= p[1]) != (b[1] <= p[1]) && a[0] + d[0] * (p[1] - a[1]) / d[1] > p[0] {
                        crossed += 1;
                    }
                }
            }
            if crossed % 2 == 1 {
                return 0.0;
            }
        }
        nearest
    }

    /// How far a fixture's `corners` are from the water of `tiles`, from the tiles' own units.
    fn off_water(tiles: &[Arc<VectorTile>], corners: [(f64, f64); 4]) -> f64 {
        use std::f64::consts::{FRAC_PI_4, TAU};
        use vfs_world::vector::Geometry;
        let mut nearest = f64::INFINITY;
        for tile in tiles {
            let n = f64::from(1_u32 << tile.key.z);
            let metres = TAU * 6_378_137.0 * corners[0].0.cos() / n;
            // Metres east and south of the tile's corner.
            let foot = corners.map(|(lat, lon)| {
                let v = 0.5 - (FRAC_PI_4 + 0.5 * lat).tan().ln() / TAU;
                let u = lon / TAU + 0.5;
                [(u * n - f64::from(tile.key.x)) * metres, (v * n - f64::from(tile.key.y)) * metres]
            });
            for f in &tile.water {
                let w = &f.attributes;
                if w.intermittent == Some(true) || w.brunnel.as_deref() == Some("tunnel") {
                    continue;
                }
                let Geometry::Polygons(polygons) = &f.geometry else { continue };
                let scale = metres / f64::from(f.extent);
                for polygon in polygons {
                    let rings: Vec<Vec<_>> = std::iter::once(&polygon.exterior)
                        .chain(&polygon.holes)
                        .map(|r| r.iter().map(|p| [f64::from(p.x) * scale, f64::from(p.y) * scale]).collect())
                        .collect();
                    nearest = nearest.min(off(&foot, &rings));
                }
            }
        }
        nearest
    }

    /// Gates W2 to W5 of m8-fixtures-and-water.md, at every airport whose area's tiles are all in
    /// `VFS_WATER_TILES` (`x-y.pbf`, of zoom 14), LaGuardia and Bíldudalur among them.
    #[test]
    #[ignore = "reads the airports' tiles from VFS_WATER_TILES, and times in a release build"]
    fn guessed_fixtures_move_only_out_of_the_water() {
        use std::time::{Duration, Instant};
        use vfs_airport::{MAPPED_WINDSOCK, Near, PavementObstacles, procedural_kit_with_obstacles};
        use vfs_world::airports::metres_per_radian;
        use vfs_world::pavement::PavementLayout;
        let dir = std::env::var("VFS_WATER_TILES").unwrap();
        let (mut flown, mut kept) = (Vec::new(), 0);
        let (mut moved, mut gone, mut slowest) = (Vec::new(), Vec::new(), (Duration::ZERO, String::new()));
        for airport in vfs_world::catalogue::catalogue().entries().filter_map(|e| e.airport()) {
            let Ok(keys) = area(&airport) else { continue };
            let read = |k: &TileKey| std::fs::read(format!("{dir}/{}-{}.pbf", k.x, k.y)).ok();
            let Some(bytes) = keys.iter().map(read).collect::<Option<Vec<_>>>() else { continue };
            let tiles: Vec<_> =
                keys.iter().zip(&bytes).map(|(k, b)| Arc::new(decode_tile(*k, "test", b).unwrap())).collect();
            let icao = airport.icao.as_str();
            let load = |tiles: &mut dyn Iterator<Item = &Arc<VectorTile>>| {
                let mut load = PavementLoad::generating(&airport, true);
                tiles.for_each(|tile| load.offer(tile));
                load
            };
            let layout = |load: &PavementLoad| match &load.state {
                State::Ready(generated) => PavementLayout::generated(&airport, generated).ok(),
                _ => None,
            };
            let come = load(&mut tiles.iter());
            let paved = layout(&come);
            let (buildings, water) = (come.buildings(), come.water());
            let dry = Near::buildings(&buildings);
            let wet = Near { water: &water, ..dry };
            let kit = |near: Near<'_>| {
                let paved = paved.as_ref().map(PavementObstacles::from);
                procedural_kit_with_obstacles(&airport, paved, near, true)
            };
            // What the start frame did with the tiles before m8-start-frame.md: took all that's near from
            // them, and placed. In turns, so that neither has the quieter machine.
            let time = |of: &dyn Fn()| {
                let start = Instant::now();
                of();
                start.elapsed()
            };
            let [mut before_it, mut with_it] = [Duration::MAX; 2];
            for _ in 0..15 {
                before_it = before_it.min(time(&|| {
                    let buildings = come.buildings();
                    std::hint::black_box(kit(Near::buildings(&buildings)));
                }));
                with_it = with_it.min(time(&|| {
                    let (buildings, water) = (come.buildings(), come.water());
                    std::hint::black_box(kit(Near { water: &water, ..Near::buildings(&buildings) }));
                }));
            }
            let more = with_it.saturating_sub(before_it);
            if more >= slowest.0 {
                slowest = (more, icao.to_owned());
            }
            let (before, after) = (kit(dry), kit(wet));
            let other = load(&mut tiles.iter().rev());
            let (buildings_b, water_b, paved_b) = (other.buildings(), other.water(), layout(&other));
            let near = Near { water: &water_b, ..Near::buildings(&buildings_b) };
            let other = vfs_airport::procedural_kit(&airport, paved_b.as_ref(), near, true);
            assert!(after.same_as(&other), "{icao}: the tiles' order");

            let feet = |layout: &vfs_airport::Layout| layout.structure_footprints(&airport, 0.0).unwrap();
            let guessed = |id: &str| !id.starts_with(MAPPED_WINDSOCK);
            for foot in feet(&before) {
                let off = off_water(&tiles, foot.corners);
                let now = feet(&after).into_iter().find(|f| f.id == foot.id);
                let same = now.as_ref().is_some_and(|f| f.corners == foot.corners);
                let name = format!("{icao} {}", foot.id);
                if same {
                    assert!(!guessed(&foot.id) || off > 9.9, "{name} stands {off:.1} m from water");
                    kept += 1;
                    continue;
                }
                assert!(guessed(&foot.id) && off < 10.1, "{name} moved, {off:.1} m from water");
                match now {
                    Some(f) => {
                        let now = off_water(&tiles, f.corners);
                        let [lat, lon] = [f.corners[0].0, f.corners[0].1].map(f64::to_degrees);
                        moved.push(format!("{name}: {off:.1} m, now {now:.1} at {lat:.5},{lon:.5}"));
                    }
                    None => gone.push(format!("{name}: {off:.1} m")),
                }
            }
            let after = feet(&after);
            for foot in after.iter().filter(|f| guessed(&f.id)) {
                let name = format!("{icao} {}", foot.id);
                let away = off_water(&tiles, foot.corners);
                assert!(away > 9.9, "{name} stands {away:.1} m from water");
                // The older clearances, with a half percent for how the metres are worked out.
                let (lat, lon) = foot.corners[0];
                let [north, east] = metres_per_radian(lat);
                let at = |(la, lo): (f64, f64)| [(la - lat) * north, (lo - lon) * east];
                let corners = foot.corners.map(at);
                let clear = |what: &str, least: f64, rings: &[Vec<[f64; 2]>]| {
                    let away = off(&corners, rings);
                    assert!(away > 0.995 * least, "{name} is {away:.1} m from {what}, not {least}");
                };
                let tower = foot.id == "procedural_beacon_tower";
                let to_pavement = if tower { 25.0 } else { 20.0 };
                for runway in &airport.runways {
                    // There and back, a line is a ring with nothing in it.
                    let line = [at((runway.lat, runway.lon)), at((runway.end_lat, runway.end_lon))].to_vec();
                    let edge = 0.5 * runway.width + 3.0 + 20.0;
                    clear("a runway's middle", if tower { edge.max(150.0) } else { edge }, &[line]);
                }
                for taxiway in paved.iter().flat_map(|p| p.taxiways()) {
                    for leg in taxiway.points.windows(2) {
                        let line = leg.iter().map(|p| at((p[0], p[1]))).collect();
                        clear("a taxiway's middle", to_pavement + 0.5 * taxiway.width_m, &[line]);
                    }
                }
                for apron in paved.iter().flat_map(|p| p.aprons()) {
                    let ring = |r: &Vec<[f64; 2]>| r.iter().map(|p| at((p[0], p[1]))).collect();
                    clear("an apron", to_pavement, &apron.rings.iter().map(ring).collect::<Vec<_>>());
                }
                for building in &buildings {
                    clear("a building", 10.0, &[building.ring.iter().copied().map(at).collect()]);
                }
                for other in after.iter().filter(|f| tower && f.id != foot.id) {
                    clear("a windsock", 20.0, &[other.corners.map(at).to_vec()]);
                }
            }
            flown.push(airport.icao.clone());
        }
        println!("{} airports, {kept} fixtures as they were: {}", flown.len(), flown.join(" "));
        println!("{} moved: {moved:#?}", moved.len());
        println!("{} without: {gone:#?}", gone.len());
        println!("at most {:?} more, at {}", slowest.0, slowest.1);
        for icao in ["KLGA", "BIBD"] {
            assert!(flown.iter().any(|f| f == icao), "{icao}'s tiles aren't all there");
        }
        assert!(slowest.0 <= Duration::from_millis(2), "W4");
    }

    /// Gates SF1 to SF3 of m8-start-frame.md, at every airport whose area's tiles are all in
    /// `VFS_WATER_TILES` (`x-y.pbf`, of zoom 14): the fixtures placed by the tiles near them are to the bit
    /// the ones placed by every outline together, whatever order the tiles come in, and in under 4 ms.
    #[test]
    #[ignore = "reads the airports' tiles from VFS_WATER_TILES, and times in a release build"]
    fn the_start_frame_places_the_same_fixtures_by_the_tiles_near_them() {
        use std::time::{Duration, Instant};
        use vfs_airport::{Near, procedural_kit};
        let dir = std::env::var("VFS_WATER_TILES").unwrap();
        let (mut times, mut structures) = (Vec::new(), 0);
        for airport in vfs_world::catalogue::catalogue().entries().filter_map(|e| e.airport()) {
            let Ok(keys) = area(&airport) else { continue };
            let read = |k: &TileKey| std::fs::read(format!("{dir}/{}-{}.pbf", k.x, k.y)).ok();
            let Some(bytes) = keys.iter().map(read).collect::<Option<Vec<_>>>() else { continue };
            let mut tiles: Vec<_> =
                keys.iter().zip(&bytes).map(|(k, b)| Arc::new(decode_tile(*k, "test", b).unwrap())).collect();
            // The numbers as they're printed are exact.
            let exactly = |near: Near<'_>, paved: Option<&PavementLayout>| {
                format!("{:?}", procedural_kit(&airport, paved, near, true).structures)
            };
            for _ in 0..2 {
                let mut load = PavementLoad::generating(&airport, true);
                tiles.iter().for_each(|tile| load.offer(tile));
                load.install(true, |_, _| Ok(()));
                let paved = load.drawn();
                let mut near = load.near();
                let placed = exactly(Near::tiles(&near), paved);
                near.reverse();
                assert_eq!(exactly(Near::tiles(&near), paved), placed, "{}", airport.icao);
                let (buildings, water) = (load.buildings(), load.water());
                let all = Near { water: &water, ..Near::buildings(&buildings) };
                assert_eq!(exactly(all, paved), placed, "{}", airport.icao);
                structures += placed.matches("StructureSpec").count();

                let mut least = Duration::MAX;
                for _ in 0..25 {
                    let start = Instant::now();
                    std::hint::black_box(procedural_kit(&airport, paved, Near::tiles(&load.near()), true));
                    least = least.min(start.elapsed());
                }
                times.push((least, airport.icao.clone(), buildings.len()));
                tiles.reverse();
            }
        }
        times.sort();
        for (least, icao, buildings) in times.iter().rev().take(10) {
            println!("{icao}: {least:?}, {buildings} buildings");
        }
        println!("{} airports, {} fixtures", times.len() / 2, structures / 2);
        assert!(times.iter().any(|(_, icao, _)| icao == "EHAM"), "Amsterdam's tiles aren't there");
        assert!(times.last().unwrap().0 < Duration::from_millis(4), "the slowest: {:?}", times.last());
    }

    #[test]
    fn building_footprints_are_geodetic_rings_without_hidden_buildings_or_outliers() {
        use vfs_world::vector::{Building, Geometry, Point, Polygon, VectorFeature};

        let mut load = PavementLoad::generating(&kjac(), true);
        let tile_list = tiles();
        assert!(load.buildings().is_empty());
        for tile in &tile_list {
            load.offer(tile);
        }
        assert!(!load.buildings().is_empty(), "expected KJAC fixture tiles to contain building footprints");
        for fp in load.buildings() {
            assert!(fp.ring.len() >= 3);
            for &(lat, lon) in &fp.ring {
                assert!(lat.is_finite() && lat.abs() < std::f64::consts::FRAC_PI_2);
                assert!(lon.is_finite() && lon.abs() <= std::f64::consts::PI);
            }
        }

        // Direct filtering checks for hide_3d and out-of-range coordinates.
        let key = tile_list[0].key;
        let extent = 4096_u32;
        let features = vec![
            VectorFeature {
                id: Some(1),
                ordinal: 0,
                extent,
                geometry: Geometry::Polygons(vec![Polygon {
                    exterior: vec![
                        Point { x: 100, y: 100 },
                        Point { x: 200, y: 100 },
                        Point { x: 200, y: 200 },
                    ],
                    holes: Vec::new(),
                }]),
                attributes: Building::default(),
            },
            VectorFeature {
                id: Some(2),
                ordinal: 1,
                extent,
                geometry: Geometry::Polygons(vec![Polygon {
                    exterior: vec![
                        Point { x: 100, y: 100 },
                        Point { x: 200, y: 100 },
                        Point { x: 200, y: 200 },
                    ],
                    holes: Vec::new(),
                }]),
                attributes: Building { hide_3d: Some(true), ..Building::default() },
            },
            VectorFeature {
                id: Some(3),
                ordinal: 2,
                extent,
                geometry: Geometry::Polygons(vec![Polygon {
                    exterior: vec![
                        Point { x: 100, y: 100 },
                        Point { x: (extent * 17) as i32, y: 100 },
                        Point { x: 200, y: 200 },
                    ],
                    holes: Vec::new(),
                }]),
                attributes: Building::default(),
            },
        ];
        assert_eq!(footprints(key, &features).len(), 1, "must keep only visible in-bounds polygon");
    }

    /// The water that's kept is the water that's seen, with the land in it, and comes and goes with the
    /// buildings (m8-fixtures-and-water.md).
    #[test]
    fn water_is_kept_with_the_land_in_it_and_without_what_isn_t_seen() {
        use vfs_world::vector::{Geometry, Point, Polygon, VectorFeature, Water};
        let tiles = tiles();
        let square = |from: i32, to: i32| {
            [(from, from), (to, from), (to, to), (from, to)].map(|(x, y)| Point { x, y }).to_vec()
        };
        let feature = |attributes: Water, polygon: Polygon| VectorFeature {
            id: None,
            ordinal: 0,
            extent: 4_096,
            geometry: Geometry::Polygons(vec![polygon]),
            attributes,
        };
        let sea = || Polygon { exterior: square(-64, 4_160), holes: vec![square(1_000, 2_000)] };
        let kept = |features: &[VectorFeature<Water>]| outlines(tiles[0].key, features);
        let all = kept(&[feature(Water::default(), sea())]);
        assert_eq!(all.iter().map(|w| w.rings.len()).collect::<Vec<_>>(), [2]);
        // The island's corner, a thousand of the tile's 4,096 units in from the west and the north.
        let (lat, lon) = all[0].rings[1][0];
        let n = f64::from(1_u32 << tiles[0].key.z);
        let unit = |tile: u32| (f64::from(tile) + 1_000.0 / 4_096.0) / n;
        assert!((lon - (unit(tiles[0].key.x) - 0.5) * std::f64::consts::TAU).abs() < 1e-12);
        assert!((vfs_world::tiles::mercator_v(lat) - unit(tiles[0].key.y)).abs() < 1e-12);
        let unseen = [
            Water { intermittent: Some(true), ..Water::default() },
            Water { brunnel: Some("tunnel".into()), ..Water::default() },
        ];
        for attributes in unseen {
            assert_eq!(kept(&[feature(attributes, sea())]), []);
        }
        let seen = Water { intermittent: Some(false), brunnel: Some("bridge".into()), ..Water::default() };
        assert_eq!(kept(&[feature(seen, sea())]), all);
        // One with a ring far out of its tile isn't taken.
        let mut stray = sea();
        stray.holes[0][0].x = 17 * 4_096;
        assert_eq!(kept(&[feature(Water::default(), stray)]), []);

        let of = |tiles: &[Arc<VectorTile>]| -> Vec<_> {
            tiles.iter().flat_map(|t| outlines(t.key, &t.water)).collect()
        };
        let mut load = PavementLoad::generating(&kjac(), true);
        tiles[1..].iter().rev().for_each(|tile| load.offer(tile));
        assert!(!load.water().is_empty(), "the Snake River");
        assert!(load.water().into_iter().eq(&of(&tiles[1..])));
        load.restart();
        assert!(load.water().is_empty());
        tiles.iter().rev().for_each(|tile| load.offer(tile));
        load.restart();
        assert!(load.water().into_iter().eq(&of(&tiles)), "a made layout's stays");
    }

    /// The review of 503fe530, item 2: a tile that doesn't come takes only its own buildings with it.
    #[test]
    fn the_buildings_of_the_tiles_that_came_are_kept_whatever_becomes_of_the_layout() {
        let tiles = tiles();
        let of = |tiles: &[Arc<VectorTile>]| -> Vec<vfs_airport::BuildingFootprint> {
            tiles.iter().flat_map(|t| footprints(t.key, &t.buildings)).collect()
        };
        let all = of(&tiles);
        assert!(all.len() > 500, "{}", all.len());
        let unreached = VectorError::Unreached("offline".into());
        let refused = VectorError::Http("connection reset".into());
        for lost in 0..tiles.len() {
            let others: Vec<_> = tiles.iter().filter(|t| t.key != tiles[lost].key).cloned().collect();
            assert!(of(&others).len() > 300, "{lost}");
            for error in [&unreached, &refused] {
                // The tile fails last, first, and between the others.
                for at in [others.len(), 0, 5] {
                    let mut load = PavementLoad::generating(&kjac(), true);
                    for tile in &others[..at] {
                        load.offer(tile);
                    }
                    load.failed(tiles[lost].key, error);
                    // As the stream offers those already resident (`Scenery::update`).
                    for key in load.untaken() {
                        if let Some(tile) = others.iter().find(|t| t.key == key) {
                            load.offer(tile);
                        }
                    }
                    assert_eq!(load.buildings(), of(&others), "{lost} {error} at {at}");
                    assert_eq!(load.untaken(), [tiles[lost].key]);
                    // It comes after all.
                    load.offer(&tiles[lost]);
                    assert_eq!(load.buildings(), all);
                    assert!(load.untaken().is_empty());
                }
            }
        }
    }

    /// A newer planet's tiles are taken afresh, but for a layout already made of the old one's.
    #[test]
    fn a_newer_planet_clears_the_buildings_but_a_made_layouts() {
        let tiles = tiles();
        let refused = VectorError::Http("connection reset".into());
        for error in [None, Some(&refused)] {
            let mut load = PavementLoad::generating(&kjac(), true);
            load.offer(&tiles[0]);
            if let Some(error) = error {
                load.failed(tiles[1].key, error);
            }
            assert_eq!(load.untaken().len(), tiles.len() - 1);
            load.restart();
            assert!(load.buildings().is_empty() && load.untaken().len() == tiles.len(), "{error:?}");
        }
        let mut load = PavementLoad::generating(&kjac(), true);
        tiles.iter().rev().for_each(|tile| load.offer(tile));
        let made = load.buildings();
        load.restart();
        assert_eq!(load.buildings(), made);
        assert!(install(&mut load, true, &mut surface()));
        load.restart();
        assert_eq!(load.buildings(), made);
    }
}
