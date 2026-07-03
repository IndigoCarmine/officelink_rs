use super::{MarkupInput, MarkupOptions};
use crate::escape::html_escape;

/// HTML fragment: the LibreOffice paste path (and CF_HTML clipboard flavor).
///
/// LibreOffice imports `<img src="http://…">` as a linked graphic listed in
/// *Edit ▸ Links to External Files*, which is exactly what we want; its RTF
/// INCLUDEPICTURE import is unreliable.
pub(super) fn generate(input: &MarkupInput<'_>, opts: &MarkupOptions) -> String {
    let (w_pt, h_pt) = input.display_points(opts.display_size);
    // CSS pixels are defined as 1/96 inch.
    let w = (w_pt * 96.0 / 72.0).round() as u32;
    let h = (h_pt * 96.0 / 72.0).round() as u32;

    let img = format!(
        r#"<img src="{}" alt="{}" width="{w}" height="{h}">"#,
        html_escape(input.image_url),
        html_escape(&input.alt_text()),
    );

    match input.edit_url.filter(|_| opts.hyperlink) {
        Some(edit) => format!(r#"<a href="{}">{img}</a>"#, html_escape(edit)),
        None => img,
    }
}
