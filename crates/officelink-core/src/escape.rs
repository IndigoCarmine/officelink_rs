//! Escaping helpers for the markup generators.
//!
//! Correctness here is the gate for non-ASCII (e.g. Japanese) labels: RTF
//! carries text outside ASCII as signed 16-bit `\uN?` escapes, HTML needs
//! attribute escaping. Object ids and URLs are ASCII-only by construction
//! ([`crate::ObjectId`]), so they never need escaping.

/// Escapes text for inclusion in an RTF document.
///
/// - `\`, `{`, `}` get a backslash prefix.
/// - Characters outside printable ASCII are emitted as `\uN?` where `N` is
///   the UTF-16 code unit reinterpreted as a *signed* 16-bit integer (RTF
///   spec requirement — code units above 0x7FFF go negative). Characters
///   outside the BMP produce two escapes (the surrogate pair). The `?` is
///   the fallback for readers without Unicode support.
pub fn rtf_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            ' '..='~' => out.push(c),
            _ => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{}?", *unit as i16));
                }
            }
        }
    }
    out
}

/// Escapes text for an HTML attribute value (double-quoted).
pub fn html_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtf_passes_ascii_through() {
        assert_eq!(rtf_escape("Chart 1 (v2)"), "Chart 1 (v2)");
    }

    #[test]
    fn rtf_escapes_control_characters() {
        assert_eq!(rtf_escape("a\\b{c}d"), "a\\\\b\\{c\\}d");
    }

    #[test]
    fn rtf_escapes_japanese_as_signed_u16() {
        // 山 = U+5C71 = 23665, 田 = U+7530 = 30000 (both positive as i16)
        assert_eq!(rtf_escape("山田"), "\\u23665?\\u30000?");
    }

    #[test]
    fn rtf_escapes_high_bmp_as_negative() {
        // ％ U+FF05 = 65285 unsigned → -251 as i16
        assert_eq!(rtf_escape("％"), "\\u-251?");
    }

    #[test]
    fn rtf_escapes_non_bmp_as_surrogate_pair() {
        // 😀 U+1F600 → D83D DE00 → -10179, -8704
        assert_eq!(rtf_escape("😀"), "\\u-10179?\\u-8704?");
    }

    #[test]
    fn html_escapes_attribute_metacharacters() {
        assert_eq!(
            html_escape(r#"a<b> & "c" 図"#),
            "a&lt;b&gt; &amp; &quot;c&quot; 図"
        );
    }
}
