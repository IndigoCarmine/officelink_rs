use clipboard_rs::{Clipboard, ClipboardContent, ClipboardContext};

use crate::markup::{ClipboardFlavors, LinkMarkup};
use crate::Error;

/// Places the generated markup on the OS clipboard so the user can paste
/// straight into Word / LibreOffice.
///
/// Flavor notes:
/// - Word prefers RTF when both are present; LibreOffice's default paste
///   also picks RTF, but its RTF field import is unreliable — hosts can
///   offer a "copy for LibreOffice" action using [`ClipboardFlavors::HtmlOnly`].
/// - On X11/Wayland the clipboard belongs to the process; the host app must
///   stay alive until the user pastes.
pub(crate) fn copy(markup: &LinkMarkup, flavors: ClipboardFlavors) -> Result<(), Error> {
    let ctx = ClipboardContext::new().map_err(|e| Error::Clipboard(e.to_string()))?;

    let mut contents: Vec<ClipboardContent> = Vec::with_capacity(2);
    if matches!(flavors, ClipboardFlavors::Both | ClipboardFlavors::RtfOnly) {
        contents.push(ClipboardContent::Rtf(markup.rtf.clone()));
    }
    if matches!(flavors, ClipboardFlavors::Both | ClipboardFlavors::HtmlOnly) {
        contents.push(ClipboardContent::Html(markup.html.clone()));
    }

    ctx.set(contents)
        .map_err(|e| Error::Clipboard(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::MarkupOptions;
    use crate::png_meta::test_png;
    use crate::{LinkConfig, RegisterOptions, Workspace};

    /// Needs a real display server / clipboard owner; run manually.
    #[test]
    #[ignore = "requires an OS clipboard (display server)"]
    fn roundtrips_rtf_and_html_flavors() {
        let dir = tempfile::tempdir().unwrap();
        let mut ws = Workspace::open(dir.path(), LinkConfig::default()).unwrap();
        let id = ws
            .register(&RegisterOptions::default(), &test_png(4, 4))
            .unwrap();
        ws.copy_to_clipboard(&id, &MarkupOptions::default())
            .unwrap();

        let ctx = ClipboardContext::new().unwrap();
        let rtf = clipboard_rs::Clipboard::get_rich_text(&ctx).unwrap();
        let html = clipboard_rs::Clipboard::get_html(&ctx).unwrap();
        assert!(rtf.contains("INCLUDEPICTURE"));
        assert!(html.contains("/o/"));
    }
}
