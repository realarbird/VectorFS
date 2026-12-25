use thiserror::Error;
#[derive(Debug, Error)]
pub enum WorldError {
    #[error("invalid geoid grid: {0}")]
    Geoid(&'static str),
    #[error("invalid terrain tile: {0}")]
    Tile(&'static str),
    #[error("invalid runway: {0}")]
    Runway(&'static str),
    #[error("invalid airport database: {0}")]
    Airports(&'static str),
    #[error("invalid pavement: {0}")]
    Pavement(&'static str),
    #[error("invalid snow map: {0}")]
    SnowMap(&'static str),
    #[error("tile fetch failed: {0}")]
    Fetch(String),
    #[error(transparent)]
    Png(#[from] png::DecodingError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
