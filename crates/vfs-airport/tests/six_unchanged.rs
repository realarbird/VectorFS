//! Gate 2 of docs/design/m8-every-airport.md: the six typed-in airports serialize, draw, light and
//! identify their surface as they did at main 3dbe8367, whose values these are.

use std::sync::Arc;

use vfs_airport::Geometry;
use vfs_core::types::TerrainSampler;
use vfs_world::airports::{Airport, airports};
use vfs_world::geoid::Geoid;
use vfs_world::surface::SurfaceSnapshot;
use vfs_world::tiles::{CONTACT_ZOOM, TILE_SIZE, TerrainTile, TileKey};

/// 64-bit FNV-1a: enough to tell a change, and no new dependency.
struct Hash(u64);

impl Hash {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    fn update(&mut self, bytes: impl AsRef<[u8]>) {
        for &b in bytes.as_ref() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    }
    fn hex(&self) -> String {
        format!("{:016x}", self.0)
    }
}

/// Level ground at the airport's elevation, with every tile its replay identity reads.
fn ground(airport: &Airport) -> SurfaceSnapshot {
    let geoid = Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).unwrap();
    let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
    let first = &airport.runways[0];
    let middle = TileKey::at(first.lat, first.lon, CONTACT_ZOOM).unwrap();
    for (dx, dy) in (0..9).map(|i| (i % 3, i / 3)) {
        let key = TileKey::new(CONTACT_ZOOM, middle.x + dx - 1, middle.y + dy - 1).unwrap();
        let heights = vec![airport.elevation as f32; TILE_SIZE * TILE_SIZE];
        surface.insert_tile(Arc::new(TerrainTile::from_heights(key, heights).unwrap())).unwrap();
    }
    surface.set_airport(airport).unwrap();
    surface
}

/// Vertices, indices, lights and floodlights, with no approach end and then with each.
fn drawn(airport: &Airport, surface: &SurfaceSnapshot) -> String {
    let mut digest = Hash::new();
    let ends = airport.runways.iter().map(|r| Some(r.id.as_str()));
    for approach in std::iter::once(None).chain(ends) {
        let g = Geometry::build(airport, approach, surface);
        for v in g.anchor.to_array() {
            digest.update(v.to_bits().to_le_bytes());
        }
        for v in &g.vertices {
            for f in v.position.iter().chain(&v.normal).chain(&[v.paint, v.touchdown, v.across]) {
                digest.update(f.to_bits().to_le_bytes());
            }
        }
        for i in &g.indices {
            digest.update(i.to_le_bytes());
        }
        digest.update(format!("{:?}{:?}", g.lights, g.floods));
    }
    digest.hex()
}

/// Each airport's serialized bytes, patch hash, replay identity and what's drawn.
const FROZEN: [[&str; 5]; 6] = [
    ["KBOS", "ebe5a82dae93357d", "5c74fa45", "8ec3bf72e9fe0581", "2eaadf919d44b533"],
    ["KJFK", "20c0e88c596a028d", "96c503fa", "33115b1dd073b019", "86b9e156954239ce"],
    ["KLAX", "ed87f2d3e4720fea", "0b300eb4", "47d41e8055c2c4ab", "e76c772e15e1ecfb"],
    ["EGLL", "3925a6919fd477e5", "feba692f", "c0cbea0ac613025f", "16202bc19edbab33"],
    ["RJTT", "a1b07bfd1ae70215", "972066b8", "45f82b094e718962", "79bc6d6127271898"],
    ["KJAC", "cf4f46a07cb4e617", "b6d6d98c", "81ec4cca11eaa996", "905071a703949684"],
];

/// Haneda's replay identity as it ships, since the map of dry ground (docs/design/m8-below-sea-level.md, 27 December
/// 2026): its bare ground at or below the sea's level isn't water to the wheels any more, so an old recording there
/// is refused. Without the map it's the frozen one. The other five aren't on the map.
const HANEDA_WITH_THE_MAP: &str = "afa01666f89febfc";

#[test]
fn gate_2_the_six_serialize_draw_and_identify_as_before() {
    let mut now = Vec::new();
    for airport in airports() {
        let surface = ground(&airport);
        let first = &airport.runways[0];
        let identity = |surface: &SurfaceSnapshot| {
            surface.replay_identity(first.lat, first.lon).unwrap()[..16].to_owned()
        };
        let frozen = identity(&surface.without_dry_ground());
        let ships = if airport.icao == "RJTT" { HANEDA_WITH_THE_MAP } else { &frozen };
        assert_eq!(identity(&surface), ships, "{}", airport.icao);
        let mut json = Hash::new();
        json.update(serde_json::to_vec(&airport).unwrap());
        now.push([
            airport.icao.clone(),
            json.hex(),
            surface.patch_hash()[..8].to_owned(),
            frozen,
            drawn(&airport, &surface),
        ]);
    }
    // The drawing uses the system's own sines, so its bits are Linux's on x86-64.
    let bits = if cfg!(all(target_os = "linux", target_arch = "x86_64")) { 5 } else { 4 };
    for (now, was) in now.iter().zip(&FROZEN) {
        assert_eq!(now[..bits], was[..bits], "{}", now[0]);
    }
    assert_eq!(now.len(), FROZEN.len());
}
