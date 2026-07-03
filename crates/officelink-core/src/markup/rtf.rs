use super::{MarkupInput, MarkupOptions};
use crate::escape::rtf_escape;

/// RTF fragment: the Word paste path.
///
/// Structure (with default options):
///
/// ```text
/// {\rtf1\ansi\deff0
///   {\field{\*\fldinst{ HYPERLINK "labtool://edit/<id>" }}{\fldrslt{
///     {\field{\*\fldinst{ INCLUDEPICTURE "http://127.0.0.1:…/o/<id>.png" \\d \\* MERGEFORMAT }}
///      {\fldrslt{ {\pict …preview…} }}}
///   }}}
/// }
/// ```
///
/// - `\\d` (a literal `\d` after RTF unescaping) makes Word store only the
///   link, not the image data ("true link" mode).
/// - The `\pict` preview inside `\fldrslt` is what the user sees right after
///   paste and on PCs where the app is not running; Word replaces it on
///   every field update.
/// - The alt text (`wzDescription`) rides in `{\*\picprop …}` so the Word
///   add-in can locate the picture by its `OFFICELINK:<id>` tag.
pub(super) fn generate(input: &MarkupInput<'_>, opts: &MarkupOptions) -> String {
    let mut fldinst = format!("INCLUDEPICTURE \"{}\"", input.image_url);
    if opts.link_only {
        fldinst.push_str(" \\\\d");
    }
    fldinst.push_str(" \\\\* MERGEFORMAT");

    let result = if opts.embed_preview && !input.png.is_empty() {
        pict(input, opts)
    } else {
        String::new()
    };

    let include_field =
        format!("{{\\field{{\\*\\fldinst{{ {fldinst} }}}}{{\\fldrslt{{{result}}}}}}}");

    let body = match input.edit_url.filter(|_| opts.hyperlink) {
        Some(edit) => format!(
            "{{\\field{{\\*\\fldinst{{ HYPERLINK \"{edit}\" }}}}{{\\fldrslt{{{include_field}}}}}}}"
        ),
        None => include_field,
    };

    format!("{{\\rtf1\\ansi\\deff0\n{body}\n}}")
}

fn pict(input: &MarkupInput<'_>, opts: &MarkupOptions) -> String {
    let (w_pt, h_pt) = input.display_points(opts.display_size);
    // \picw/\pich: natural size in 0.01 mm (1 inch = 2540 units).
    let picw = (input.width_px as f64 * 2540.0 / input.dpi as f64).round() as i64;
    let pich = (input.height_px as f64 * 2540.0 / input.dpi as f64).round() as i64;
    // \picwgoal/\pichgoal: display size in twips (1 pt = 20 twips).
    let wgoal = (w_pt * 20.0).round() as i64;
    let hgoal = (h_pt * 20.0).round() as i64;

    let alt = rtf_escape(&input.alt_text());
    let hex = hex_wrapped(input.png);

    format!(
        "{{\\pict{{\\*\\picprop{{\\sp{{\\sn wzDescription}}{{\\sv {alt}}}}}}}\
\\pngblip\\picw{picw}\\pich{pich}\\picwgoal{wgoal}\\pichgoal{hgoal}\n{hex}}}"
    )
}

fn hex_wrapped(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2 + bytes.len() / 64 + 1);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && i % 64 == 0 {
            out.push('\n');
        }
        out.push_str(&format!("{b:02x}"));
    }
    out
}
