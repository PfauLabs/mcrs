use core::fmt;
use core::str;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const LANGUAGE_CODE_MAX_LEN: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LanguageCode {
    bytes: [u8; LANGUAGE_CODE_MAX_LEN],
    len: u8,
}

impl LanguageCode {
    pub const EN_US: Self = Self {
        bytes: *b"en_us\0\0\0\0\0\0\0\0\0\0\0",
        len: 5,
    };

    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        let parsed = Self::from_raw_str(code)?;
        parsed.is_valid().then_some(parsed)
    }

    fn from_raw_str(code: &str) -> Option<Self> {
        let raw = code.as_bytes();
        let len = u8::try_from(raw.len()).ok()?;
        if usize::from(len) > LANGUAGE_CODE_MAX_LEN {
            return None;
        }
        let mut bytes = [0u8; LANGUAGE_CODE_MAX_LEN];
        if let Some(target) = bytes.get_mut(..raw.len()) {
            target.copy_from_slice(raw);
        }
        Some(Self { bytes, len })
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        let len = usize::from(self.len).min(LANGUAGE_CODE_MAX_LEN);
        self.bytes
            .get(..len)
            .and_then(|slice| str::from_utf8(slice).ok())
            .unwrap_or("")
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        let len = usize::from(self.len);
        if len == 0 || len > LANGUAGE_CODE_MAX_LEN {
            return false;
        }
        let Some(slice) = self.bytes.get(..len) else {
            return false;
        };
        slice
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_')
    }
}

impl Default for LanguageCode {
    fn default() -> Self {
        Self::EN_US
    }
}

impl fmt::Debug for LanguageCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("LanguageCode").field(&self.as_str()).finish()
    }
}

impl fmt::Display for LanguageCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for LanguageCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

struct LanguageCodeVisitor;

impl Visitor<'_> for LanguageCodeVisitor {
    type Value = LanguageCode;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "a language code string of at most {LANGUAGE_CODE_MAX_LEN} bytes"
        )
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        LanguageCode::from_raw_str(value)
            .ok_or_else(|| E::invalid_length(value.len(), &"at most 16 bytes"))
    }
}

impl<'de> Deserialize<'de> for LanguageCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(LanguageCodeVisitor)
    }
}
