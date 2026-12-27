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
use vfs_airport::TaxiwayPlan;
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

/// What the airport pass draws for `layout`, installed at `airport`.
pub fn plan(airport: &Airport, layout: &GeneratedPavement, paint_and_lights: bool) -> Result<TaxiwayPlan> {
    let drawn = PavementLayout::generated(airport, layout)?;
    Ok(TaxiwayPlan::generated(airport, &drawn, paint_and_lights))
}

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
    /// Installed in the world's surface.
    Installed(GeneratedPavement),
    GaveUp(Missing),
}

/// One airport's generated pavement, from its tiles to the world's surface.
pub struct PavementLoad {
    airport: Airport,
    area: Vec<TileKey>,
    state: State,
    /// The area's tiles that got no answer and haven't come since: still to come, asked for again.
    unanswered: BTreeSet<TileKey>,
    /// The building footprints of each of the area's tiles that has come, whatever became of the
    /// layout: what an airport's Tier 2 fixtures keep clear of.
    buildings: BTreeMap<TileKey, Vec<vfs_airport::BuildingFootprint>>,
}

/// The footprints of a tile's buildings that are drawn.
fn footprints(
    key: TileKey,
    buildings: &[vfs_world::vector::VectorFeature<vfs_world::vector::Building>],
) -> Vec<vfs_airport::BuildingFootprint> {
    let mut out = Vec::new();
    let n = f64::from(1_u32 << key.z);
    for feature in buildings {
        if feature.attributes.hide_3d == Some(true) || feature.extent == 0 || feature.extent > 1 << 20 {
            continue;
        }
        let vfs_world::vector::Geometry::Polygons(polygons) = &feature.geometry else { continue };
        let bound = i64::from(feature.extent) * 16;
        let extent = f64::from(feature.extent);
        for polygon in polygons {
            if polygon.exterior.len() < 3
                || polygon
                    .exterior
                    .iter()
                    .any(|p| i64::from(p.x).abs() > bound || i64::from(p.y).abs() > bound)
            {
                continue;
            }
            let ring = polygon
                .exterior
                .iter()
                .map(|p| {
                    let u = (f64::from(key.x) + f64::from(p.x) / extent) / n;
                    let v = (f64::from(key.y) + f64::from(p.y) / extent) / n;
                    let lat = vfs_world::tiles::inverse_mercator_v(v);
                    let lon = u * std::f64::consts::TAU - std::f64::consts::PI;
                    (lat, lon)
                })
                .collect();
            out.push(vfs_airport::BuildingFootprint { ring });
        }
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
        Self {
            airport: airport.clone(),
            area,
            state,
            unanswered: BTreeSet::new(),
            buildings: BTreeMap::new(),
        }
    }

    /// The tiles still to come, to ask the stream for: the area's while collecting, else none.
    pub fn wanted(&self) -> &[TileKey] {
        if matches!(self.state, State::Waiting(_)) { &self.area } else { &[] }
    }

    /// The area's tiles that haven't been taken, to offer where they're resident. Unlike `wanted`,
    /// they're not none once the layout is given up: their buildings are still drawn.
    pub fn untaken(&self) -> Vec<TileKey> {
        self.area.iter().copied().filter(|key| !self.buildings.contains_key(key)).collect()
    }

    /// Takes a tile that has arrived or is resident. Tiles outside the area are ignored. Its
    /// buildings are kept; once the area is complete, generates the layout.
    pub fn offer(&mut self, tile: &Arc<VectorTile>) {
        if self.area.binary_search(&tile.key).is_err() {
            return;
        }
        self.buildings.entry(tile.key).or_insert_with(|| footprints(tile.key, &tile.buildings));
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
    /// A layout already made stays, and so do the buildings of its tiles.
    pub fn restart(&mut self) {
        match &mut self.state {
            State::Waiting(tiles) => {
                tiles.clear();
                self.unanswered.clear();
                self.buildings.clear();
            }
            State::GaveUp(_) => self.buildings.clear(),
            State::Ready(_) | State::Installed(_) => {}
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
    /// (`before_start`). Returns whether it installed one. A layout `install` refuses is given up.
    pub fn install(
        &mut self,
        before_start: bool,
        install: impl FnOnce(&GeneratedPavement) -> Result<()>,
    ) -> bool {
        let State::Ready(layout) = &self.state else { return false };
        if !before_start {
            return false;
        }
        let installed = match install(layout) {
            Ok(()) => true,
            Err(error) => {
                log::warn!("pavement: layout at {} refused: {error:#}", self.airport.icao);
                false
            }
        };
        let state = std::mem::replace(&mut self.state, State::GaveUp(Missing::NotMade));
        if let (true, State::Ready(layout)) = (installed, state) {
            self.state = State::Installed(layout);
        }
        installed
    }

    /// The layout installed, to put back if the world goes back to this airport.
    pub fn installed(&self) -> Option<&GeneratedPavement> {
        match &self.state {
            State::Installed(layout) => Some(layout),
            _ => None,
        }
    }

    /// The footprints of the buildings in the area's tiles that have come, the same in whatever
    /// order they came.
    pub fn buildings(&self) -> Vec<vfs_airport::BuildingFootprint> {
        self.buildings.values().flatten().cloned().collect()
    }

    /// Why a flight started now flies without the layout, or `None` with it installed.
    pub fn missing(&self) -> Option<Missing> {
        match self.state {
            State::Installed(_) => None,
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
        load.install(before_start, |layout| Ok(surface.set_airport_generated(&airport, layout)?))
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
            assert!(load.install(true, |layout| {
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
        assert!(!load.install(true, |_| anyhow::bail!("no")));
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
            let buildings = load.buildings();
            let kit = vfs_airport::procedural_kit(&airport, Some(&layout), &buildings, true);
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
