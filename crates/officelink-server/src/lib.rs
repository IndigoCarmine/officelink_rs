//! Resident services for officelink: HTTP image serving, WebSocket update
//! push for the Word add-in, and LibreOffice UNO link refresh.

mod error;
pub use error::ServerError;

#[cfg(feature = "http")]
mod http_server;
#[cfg(feature = "http")]
pub use http_server::LinkServer;

// word-ws (NotifyServer) and libreoffice (LoRefresher) modules land in the
// next milestones.
