//! Core primitives for OLE-like linked objects in Word / LibreOffice Writer.
//!
//! The host app renders objects as PNG files into a [`Workspace`]; documents
//! reference them through machine-independent URLs
//! (`http://127.0.0.1:<port>/o/<id>.png`, served by `officelink-server`) so
//! they keep working when moved to another PC running the same app. Images
//! are wrapped in a custom-scheme hyperlink (`<scheme>://edit/<id>`) for
//! click-to-edit.
//!
//! This crate is synchronous, dependency-light and FFI-friendly: no generics
//! or lifetimes in the public API, one flat error enum.

mod atomic;
#[cfg(feature = "clipboard")]
mod clipboard;
mod error;
mod escape;
mod id;
mod markup;
mod png_meta;
#[cfg(feature = "url-scheme")]
mod scheme;
mod workspace;

pub use atomic::write_atomic;
pub use error::Error;
pub use id::ObjectId;
pub use markup::{ClipboardFlavors, DisplaySize, LinkMarkup, MarkupOptions};
pub use png_meta::{png_size, PngSize};
#[cfg(feature = "url-scheme")]
pub use scheme::{register_url_scheme, unregister_url_scheme};
pub use workspace::{LinkConfig, ObjectInfo, RegisterOptions, Workspace, DEFAULT_HTTP_PORT};
