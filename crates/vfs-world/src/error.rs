use thiserror::Error;
#[derive(Debug, Error)]
pub enum WorldError {
    #[error("invalid geoid grid: {0}")]
    Geoid(&'static str),
    #[error("invalid terrain tile: {0}")]
    Tile(&'static str),
    /// A tile that decodes, and holds no height that any ground has.
    #[error("invalid terrain tile: no ground in the tile")]
    NoGround,
    #[error("invalid runway: {0}")]
    Runway(&'static str),
    #[error("invalid database: {0}")]
    Database(&'static str),
    #[error("invalid pavement: {0}")]
    Pavement(&'static str),
    #[error("invalid snow map: {0}")]
    SnowMap(&'static str),
    #[error("invalid forecast: {0}")]
    Forecast(&'static str),
    #[error(transparent)]
    Grib(#[from] crate::clouds::grib::GribError),
    #[error("tile fetch failed: {0}")]
    Fetch(String),
    /// The server answered that there's no such tile (404).
    #[error("the server has no such tile")]
    NoSuchTile,
    #[error(transparent)]
    Png(#[from] png::DecodingError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
