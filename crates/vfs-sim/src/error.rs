use thiserror::Error;
use vfs_core::math::MathError;
#[derive(Debug, Error)]
pub enum SimError {
    #[error(transparent)]
    Math(#[from] MathError),
    #[error("invalid input: {0}")]
    InvalidInput(&'static str),
    #[error("non-finite model output: {0}")]
    NonFinite(&'static str),
    #[error("physics timestep must be in (0, 1/120] seconds")]
    InvalidTimestep,
    #[error("trim failed with residual {residual}")]
    TrimFailed { residual: f64 },
    #[error(
        "recording is not replayable: systems model {recorded} was replaced by {supported} (EGT thermal model changed)"
    )]
    RecordingSystemsModelChanged { recorded: String, supported: &'static str },
    #[error("incompatible or malformed recording: {0}")]
    InvalidRecording(&'static str),
    #[error("recording is not replayable: terrain {tile_key} was unavailable at tick {tick}")]
    RecordingTerrainUnavailable { tick: u32, tile_key: String },
    #[error(
        "recording is not replayable: terrain {tile_key} had no complete content identity at tick {tick}"
    )]
    RecordingTerrainUnidentified { tick: u32, tile_key: String },
    #[error("recording is not replayable: terrain {tile_key} changed content at tick {tick}")]
    RecordingTerrainChanged { tick: u32, tile_key: String },
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// An M7 contact substep's solve failed; the tick committed nothing.
    #[error("ground contact solve failed in substep {substep}: {reason}")]
    GroundSolve { substep: usize, reason: GroundSolveFailure },
}

/// Why an M7 contact substep's solve failed.
#[derive(Debug, Clone, Copy, PartialEq, Error)]
pub enum GroundSolveFailure {
    #[error("not converged, residual {residual_mps} m/s")]
    NotConverged { residual_mps: f64 },
    #[error("its impulses would add {work_j} J")]
    PositiveWork { work_j: f64 },
    #[error("a singular block")]
    SingularBlock,
    #[error("invalid contact input")]
    InvalidInput,
}
