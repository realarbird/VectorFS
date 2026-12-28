//! Tile fetch and cache, elevation, geoid, runway and pavement patches, airports, vector data, land
//! cover, the day's snow map, and the scenery's water floors for the terrain.

mod airport_data;
pub mod airports;
mod arctic;
pub mod cache;
pub mod catalogue;
pub mod clouds;
mod columns;
pub mod dress;
pub mod dry_ground;
pub mod error;
pub mod geoid;
pub mod landcover;
pub mod magnetic;
pub mod pavement;
pub mod radio;
pub mod residency;
pub mod seed;
pub mod stations;
pub mod tiles;

pub mod stream;
pub mod surface;
pub use stream::{ElevationStream, Fetcher, TileSource};
pub use surface::{SurfaceHeight, SurfaceSnapshot, WorldTerrain};
/// For `xtask`'s airport recipe, which has the platform-independent math from here.
pub use vfs_core;

pub mod metar;

pub mod snow;

pub mod vector;
pub mod windsocks;

pub mod water_floors;
pub use water_floors::WaterFloors;

/// Use the operating system's trusted certificate authorities for world data requests.
fn tls_config() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build()
}
