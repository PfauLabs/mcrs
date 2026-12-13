use std::fmt;
use std::io::Write;

use mcrs_minecraft_wire::{Bounded, Decode, Encode, Result};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default, Serialize)]
#[serde(transparent)]
pub struct BoundedString<const MAX_CHARS: usize>(pub String);

impl<const MAX_CHARS: usize> BoundedString<MAX_CHARS> {
    pub fn new(text: impl Into<String>) -> Result<Self, OwnedStringTooLong> {
        let text = text.into();
        match Self::check(&text) {
            Ok(()) => Ok(BoundedString(text)),
            Err(StringTooLong { length, max, .. }) => Err(OwnedStringTooLong { text, length, max }),
        }
    }

    pub fn check(text: &str) -> Result<(), StringTooLong<'_>> {
        let length = text.encode_utf16().count();
        if length > MAX_CHARS {
            return Err(StringTooLong {
                text,
                length,
                max: MAX_CHARS,
            });
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringTooLong<'a> {
    pub text: &'a str,
    pub length: usize,
    pub max: usize,
}

impl fmt::Display for StringTooLong<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { text, length, max } = self;
        write!(
            f,
            "String \"{text}\" is too long: {length}, expected range [0-{max}]"
        )
    }
}

impl std::error::Error for StringTooLong<'_> {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedStringTooLong {
    pub text: String,
    pub length: usize,
    pub max: usize,
}

impl fmt::Display for OwnedStringTooLong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        StringTooLong {
            text: &self.text,
            length: self.length,
            max: self.max,
        }
        .fmt(f)
    }
}

impl std::error::Error for OwnedStringTooLong {}

impl<'de, const MAX_CHARS: usize> Deserialize<'de> for BoundedString<MAX_CHARS> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        BoundedString::new(String::deserialize(d)?).map_err(D::Error::custom)
    }
}

impl<const MAX_CHARS: usize> Encode for BoundedString<MAX_CHARS> {
    fn encode(&self, w: impl Write) -> Result<()> {
        Bounded::<&str, MAX_CHARS>(&self.0).encode(w)
    }
}

impl<const MAX_CHARS: usize> Decode<'_> for BoundedString<MAX_CHARS> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(BoundedString(
            Bounded::<&str, MAX_CHARS>::decode(r)?.0.into(),
        ))
    }
}
