//! Tile fetch and cache, elevation, geoid, runway and pavement patches, airports, vector data and land cover.

mod airport_data;
pub mod airports;
pub mod error;
pub mod geoid;
pub mod landcover;
pub mod pavement;
pub mod tiles;

pub mod stream;
pub mod surface;
pub use stream::{ElevationStream, Fetcher, TileSource};
pub use surface::{SurfaceHeight, SurfaceSnapshot, WorldTerrain};

pub mod metar;

pub mod vector;

/// Use the operating system's trusted certificate authorities for world data requests.
fn tls_config() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build()
}
