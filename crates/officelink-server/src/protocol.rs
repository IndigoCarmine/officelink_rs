use serde::{Deserialize, Serialize};

/// Version announced in the `hello` message; bump on breaking changes.
pub const PROTOCOL_VERSION: u32 = 1;

/// Messages pushed from the app to connected Word add-in taskpanes.
///
/// Wire format is JSON with a `type` tag, mirrored by the TypeScript
/// definitions in `addin/word/src/taskpane.ts` — keep the two in sync.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Sent once when a client connects.
    Hello { server: String, version: u32 },
    /// An object's render changed; the add-in replaces matching pictures.
    ///
    /// `base64` carries the full PNG because the taskpane webview cannot
    /// reliably fetch from `http://127.0.0.1` (mixed-content rules); the
    /// pushed bytes are what `insertInlinePictureFromBase64` consumes.
    Updated {
        object_id: String,
        seq: u64,
        url: String,
        width_px: u32,
        height_px: u32,
        base64: String,
    },
}
