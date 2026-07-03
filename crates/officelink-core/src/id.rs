use crate::Error;

/// Identifier for a linked object. Restricted to `[A-Za-z0-9_-]{1,64}` so it
/// can be embedded verbatim in URLs, file names, alt text and registry keys
/// without any escaping.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId(String);

impl ObjectId {
    /// Generates a fresh random id (UUID v4, hyphen-less).
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        ObjectId(uuid::Uuid::new_v4().simple().to_string())
    }

    /// Validates and wraps an externally supplied id.
    pub fn parse(s: &str) -> Result<Self, Error> {
        if s.is_empty() || s.len() > 64 {
            return Err(Error::InvalidId(s.to_string()));
        }
        if !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(Error::InvalidId(s.to_string()));
        }
        Ok(ObjectId(s.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ObjectId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_ids_are_valid_and_unique() {
        let a = ObjectId::new();
        let b = ObjectId::new();
        assert_ne!(a, b);
        assert!(ObjectId::parse(a.as_str()).is_ok());
    }

    #[test]
    fn parse_accepts_allowed_charset() {
        for ok in ["a", "A-b_C9", "0", &"x".repeat(64)] {
            assert!(ObjectId::parse(ok).is_ok(), "{ok:?} should parse");
        }
    }

    #[test]
    fn parse_rejects_bad_ids() {
        for bad in ["", " ", "a b", "a/b", "a.png", "日本語", &"x".repeat(65)] {
            assert!(ObjectId::parse(bad).is_err(), "{bad:?} should fail");
        }
    }
}
