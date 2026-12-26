//! Worker-built, terrain-anchored MVT buildings, water, streetlamps and trees. No simulation surfaces or
//! collision are changed.
mod airside;
mod exclusion;
mod indices;
mod lamps;
mod mesh;
mod pass;
mod residency;
mod roads;
mod trees;
mod worker;
pub use exclusion::{ExclusionPolygon, MAX_EXCLUSIONS};
pub use indices::BuildingIndices;
pub use lamps::{LampStats, MAX_TILE_LAMPS, StreetLamp};
pub use mesh::{
    BUILDING, BuildingMesh, BuildingPart, BuildingVertex, Detail, MeshStats, SURF, SurfaceStamp, WATER,
    build_buildings, build_buildings_with_exclusions, build_far_sea, build_scenery, build_scenery_at,
};
pub use pass::Buildings;
pub use roads::{ROAD_BOX_M, ROAD_STEP_M, RoadSegment, RoadStats};
pub use trees::{
    BARE_DENSITY, BARE_TWIG, CONIFERS, MAX_TILE_TREES, SPECIES, SUMMER_DAY_OF_YEAR, Species, Tree,
    TreeShapes, TreeStats, TreeVertex, broadleaves_can_thin, seasonal_foliage, tree_shapes,
};
pub use worker::{SceneryLink, SceneryStatus};

#[derive(Debug, thiserror::Error)]
pub enum SceneryError {
    #[error("invalid building geometry: {0}")]
    Invalid(&'static str),
    #[error("building resource limit: {0}")]
    Limit(&'static str),
    #[error("building worker: {0}")]
    Io(#[from] std::io::Error),
}
pub type Result<T> = std::result::Result<T, SceneryError>;
pub const MAX_TILES: usize = 128;
pub const MAX_RESIDENT_BYTES: usize = 96 * 1024 * 1024;
pub const MAX_TILE_TRIANGLES: usize = 131_072;
pub const MAX_POLYGON_VERTICES: usize = 2048;
pub const MAX_TILE_FOOTPRINT_VERTICES: usize = 65_536;
pub const MAX_TOPOLOGY_TESTS: usize = 8_000_000;
/// A far-sea tile's limits (`build_far_sea`): its coast is one polygon round a whole bay.
pub const FAR_SEA_POLYGON_VERTICES: usize = 8192;
pub const FAR_SEA_TOPOLOGY_TESTS: usize = 160_000_000;
#[cfg(test)]
mod tests;
