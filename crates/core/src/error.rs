use thiserror::Error;

/// Errors produced by the ArcWeave core geometry, physics, and validation pipeline.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("invalid project specification: {0}")]
    InvalidSpec(String),

    #[error("unknown generator '{0}'")]
    UnknownGenerator(String),

    #[error("tool_id {0} is not present in machine profile")]
    UnknownTool(u8),

    #[error("material profile '{0}' was not provided")]
    MissingMaterial(String),

    #[error("invalid parameter '{field}': {reason}")]
    InvalidParameter { field: String, reason: String },

    #[error("safety preflight failed: {0}")]
    ValidationFailed(String),
}
