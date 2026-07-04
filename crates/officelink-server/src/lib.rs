//! Resident services for officelink: HTTP image serving, WebSocket update
//! push for the Word add-in, and LibreOffice UNO link refresh.

mod error;
pub use error::ServerError;

#[cfg(feature = "http")]
mod http_server;
#[cfg(feature = "http")]
pub use http_server::LinkServer;

#[cfg(feature = "word-ws")]
mod protocol;
#[cfg(feature = "word-ws")]
mod ws_server;
#[cfg(feature = "word-ws")]
pub use protocol::{ServerMessage, PROTOCOL_VERSION};
#[cfg(feature = "word-ws")]
pub use ws_server::{NotifyHandle, NotifyServer, DEFAULT_WS_PORT};
#[cfg(feature = "word-ws-tls")]
pub use ws_server::TlsConfig;

#[cfg(feature = "libreoffice")]
mod lo_uno;
#[cfg(feature = "libreoffice")]
pub use lo_uno::{ListenerStatus, LoRefresher, DEFAULT_UNO_PORT};
