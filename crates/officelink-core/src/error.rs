/// Errors produced by `officelink-core`.
///
/// Kept as one flat, non-generic enum so a future C ABI can map variants to
/// error codes directly.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("invalid object id: {0:?} (allowed: [A-Za-z0-9_-]{{1,64}})")]
    InvalidId(String),

    #[error("object not found: {0}")]
    NotFound(String),

    #[error("payload is not a valid PNG")]
    NotPng,

    #[error("invalid link config: {0}")]
    InvalidConfig(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error("registry error: {0}")]
    Registry(String),

    #[error("clipboard error: {0}")]
    Clipboard(String),

    #[error("unsupported on this platform: {0}")]
    UnsupportedPlatform(&'static str),
}
