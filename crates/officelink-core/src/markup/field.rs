use super::{MarkupInput, MarkupOptions};

/// Raw INCLUDEPICTURE field instruction, for manual insertion in Word:
/// Ctrl+F9 to create an empty field, type this text, F9 to resolve.
pub(super) fn generate(input: &MarkupInput<'_>, opts: &MarkupOptions) -> String {
    let mut s = format!("INCLUDEPICTURE \"{}\"", input.image_url);
    if opts.link_only {
        s.push_str(" \\d");
    }
    s.push_str(" \\* MERGEFORMAT");
    s
}
