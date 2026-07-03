//! Generation of the document-facing link markup.
//!
//! Three flavors are produced together from one object:
//! - **RTF** — an `INCLUDEPICTURE` field (optionally nested in a `HYPERLINK`
//!   field) with an embedded `\pict` preview; the Word paste path.
//! - **HTML** — `<a href="scheme://edit/id"><img src="http://127.0.0.1:…">`;
//!   the LibreOffice paste path (LO's RTF field import is unreliable).
//! - **field code** — the raw `INCLUDEPICTURE …` instruction text for manual
//!   insertion via Ctrl+F9 in Word.

mod field;
mod html;
mod rtf;

use crate::ObjectId;

/// How large the image should appear in the document.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DisplaySize {
    /// Natural size: pixels converted to points at the object's DPI.
    Auto,
    /// Explicit size in typographic points (1/72 inch).
    Points { width: f32, height: f32 },
    /// Natural size multiplied by a factor.
    Scale(f32),
}

/// Which clipboard flavors to publish. Word and LibreOffice pick different
/// formats on paste, so hosts can offer per-target copy actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardFlavors {
    /// RTF + HTML together (Word will prefer RTF).
    Both,
    /// RTF only (Word).
    RtfOnly,
    /// HTML only (LibreOffice).
    HtmlOnly,
}

/// Options controlling markup generation.
#[derive(Debug, Clone)]
pub struct MarkupOptions {
    pub display_size: DisplaySize,
    /// Emit the `\d` switch on INCLUDEPICTURE: the document stores only the
    /// link, never a stale copy of the image data. Default `true`.
    pub link_only: bool,
    /// Embed the current PNG as the field's initial result so the image is
    /// visible immediately after paste and on PCs where the app is not
    /// running. Default `true`.
    pub embed_preview: bool,
    pub flavors: ClipboardFlavors,
    /// Wrap the image in a `<scheme>://edit/<id>` hyperlink (click-to-edit).
    /// Ignored when the workspace has no scheme configured. Default `true`.
    pub hyperlink: bool,
}

impl Default for MarkupOptions {
    fn default() -> Self {
        MarkupOptions {
            display_size: DisplaySize::Auto,
            link_only: true,
            embed_preview: true,
            flavors: ClipboardFlavors::Both,
            hyperlink: true,
        }
    }
}

/// The generated markup for one object.
#[derive(Debug, Clone)]
pub struct LinkMarkup {
    /// Complete `{\rtf1 …}` fragment (paste into Word).
    pub rtf: String,
    /// Bare HTML fragment (paste into LibreOffice; also used for CF_HTML).
    pub html: String,
    /// Raw field instruction for manual Ctrl+F9 insertion in Word.
    pub field_code: String,
    /// The click-to-edit URL, when a scheme is configured.
    pub edit_url: Option<String>,
}

/// Everything the generators need, assembled by `Workspace::markup`.
pub(crate) struct MarkupInput<'a> {
    pub id: &'a ObjectId,
    pub label: Option<&'a str>,
    pub image_url: &'a str,
    pub edit_url: Option<&'a str>,
    pub width_px: u32,
    pub height_px: u32,
    pub dpi: u32,
    /// Current PNG bytes; empty when `embed_preview` is off.
    pub png: &'a [u8],
}

impl MarkupInput<'_> {
    /// Alt text carrying the machine tag (`OFFICELINK:<id>`) that the Word
    /// add-in matches on, followed by the human label.
    pub(crate) fn alt_text(&self) -> String {
        match self.label {
            Some(l) => format!("OFFICELINK:{} {l}", self.id),
            None => format!("OFFICELINK:{}", self.id),
        }
    }

    /// Display size in points for the chosen option.
    pub(crate) fn display_points(&self, size: DisplaySize) -> (f64, f64) {
        let w = self.width_px as f64 * 72.0 / self.dpi as f64;
        let h = self.height_px as f64 * 72.0 / self.dpi as f64;
        match size {
            DisplaySize::Auto => (w, h),
            DisplaySize::Scale(s) => (w * s as f64, h * s as f64),
            DisplaySize::Points { width, height } => (width as f64, height as f64),
        }
    }
}

pub(crate) fn build(input: &MarkupInput<'_>, opts: &MarkupOptions) -> LinkMarkup {
    LinkMarkup {
        rtf: rtf::generate(input, opts),
        html: html::generate(input, opts),
        field_code: field::generate(input, opts),
        edit_url: input.edit_url.map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::png_meta::test_png;

    fn input<'a>(png: &'a [u8], edit_url: Option<&'a str>, id: &'a ObjectId) -> MarkupInput<'a> {
        MarkupInput {
            id,
            label: Some("グラフ 1"),
            image_url: "http://127.0.0.1:17817/o/obj1.png",
            edit_url,
            width_px: 192,
            height_px: 96,
            dpi: 96,
            png,
        }
    }

    #[test]
    fn snapshot_default_markup() {
        let id = ObjectId::parse("obj1").unwrap();
        let png = test_png(192, 96);
        let m = build(
            &input(&png, Some("labtool://edit/obj1"), &id),
            &MarkupOptions::default(),
        );
        insta::assert_snapshot!("rtf_default", m.rtf);
        insta::assert_snapshot!("html_default", m.html);
        insta::assert_snapshot!("field_code_default", m.field_code);
        assert_eq!(m.edit_url.as_deref(), Some("labtool://edit/obj1"));
    }

    #[test]
    fn snapshot_no_hyperlink_no_preview() {
        let id = ObjectId::parse("obj1").unwrap();
        let m = build(
            &input(&[], None, &id),
            &MarkupOptions {
                embed_preview: false,
                ..Default::default()
            },
        );
        insta::assert_snapshot!("rtf_bare", m.rtf);
        insta::assert_snapshot!("html_bare", m.html);
        assert_eq!(m.edit_url, None);
    }

    #[test]
    fn snapshot_cached_copy_scaled() {
        let id = ObjectId::parse("obj1").unwrap();
        let png = test_png(192, 96);
        let m = build(
            &input(&png, Some("labtool://edit/obj1"), &id),
            &MarkupOptions {
                link_only: false,
                display_size: DisplaySize::Scale(2.0),
                ..Default::default()
            },
        );
        insta::assert_snapshot!("rtf_cached_scaled", m.rtf);
        insta::assert_snapshot!("field_code_cached", m.field_code);
    }

    #[test]
    fn explicit_points_control_html_pixel_size() {
        let id = ObjectId::parse("obj1").unwrap();
        let m = build(
            &input(&[], None, &id),
            &MarkupOptions {
                embed_preview: false,
                display_size: DisplaySize::Points {
                    width: 144.0,
                    height: 72.0,
                },
                ..Default::default()
            },
        );
        // 144pt × 96/72 = 192 css px, 72pt → 96 css px
        assert!(m.html.contains(r#"width="192""#), "{}", m.html);
        assert!(m.html.contains(r#"height="96""#), "{}", m.html);
    }
}
