//! A fingerprint of a file's contents, so equal contents are recognised whatever the name or time.

use std::fmt;
use std::str::FromStr;

/// A 32 byte hash of a file's contents, computed by the adapter that reads the bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContentHash([u8; 32]);

/// Reasons a text is not a content hash.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a content hash")]
pub struct InvalidContentHash(pub String);

impl ContentHash {
    /// Wraps the bytes of a hash.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

impl fmt::Display for ContentHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

impl FromStr for ContentHash {
    type Err = InvalidContentHash;

    /// Reads the 64 hex digits [`ContentHash`]'s `Display` writes.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || InvalidContentHash(text.to_string());
        if text.len() != 64 || !text.is_ascii() {
            return Err(invalid());
        }
        let mut bytes = [0; 32];
        for (byte, digits) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
            let digits = std::str::from_utf8(digits).map_err(|_| invalid())?;
            *byte = u8::from_str_radix(digits, 16).map_err(|_| invalid())?;
        }
        Ok(Self(bytes))
    }
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;

    #[test]
    fn should_read_back_the_hex_it_writes() {
        let hash = ContentHash::from_bytes(std::array::from_fn(|index| index as u8 * 8));

        let text = hash.to_string();

        assert_eq!(&text[..8], "00081018");
        assert_eq!(text.parse(), Ok(hash));
    }

    #[test_case("abc" ; "too short")]
    #[test_case(&"g".repeat(64) ; "not hex")]
    #[test_case(&"ä".repeat(32) ; "not ascii")]
    fn should_reject_text_that_is_no_hash(text: &str) {
        assert_eq!(
            text.parse::<ContentHash>(),
            Err(InvalidContentHash(text.to_string()))
        );
    }
}
