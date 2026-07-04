/// Errors produced by `officelink-server`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ServerError {
    /// The configured port could not be bound. The port is baked into every
    /// document link, so there is deliberately no automatic fallback —
    /// surface this to the user instead.
    #[error("cannot bind 127.0.0.1:{port}: {message}")]
    Bind { port: u16, message: String },

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Core(#[from] officelink_core::Error),

    /// No UNO listener is reachable (LibreOffice not running with
    /// `--accept=socket,...`).
    #[error("no UNO listener at {host}:{port}")]
    NoListener { host: String, port: u16 },

    /// No Python interpreter with the `uno` module could be located.
    #[error(
        "no LibreOffice Python (uno module) found; install LibreOffice or set an explicit path"
    )]
    PythonNotFound,

    #[error("refresh failed: {0}")]
    Refresh(String),

    #[error("websocket error: {0}")]
    WebSocket(String),

    /// The TLS certificate/key for the wss:// push channel could not be loaded
    /// or was invalid.
    #[error("tls error: {0}")]
    Tls(String),
}
