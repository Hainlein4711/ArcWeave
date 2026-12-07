use thiserror::Error;

/// Errors produced by ArcWeave format importers, dialect writers, containers, and mesh exporters.
#[derive(Debug, Error)]
pub enum FormatError {
    #[error("invalid archive or container: {0}")]
    InvalidContainer(String),

    #[error("unable to import profile: {0}")]
    ImportFailed(String),

    #[error("unresolved template placeholder '{0}' in lifecycle G-code")]
    UnresolvedPlaceholder(String),

    #[error("preflight validation failed before writing output")]
    PreflightFailed,

    #[error("serialization error: {0}")]
    Serialization(String),
}
