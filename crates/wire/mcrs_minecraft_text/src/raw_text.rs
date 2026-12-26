use std::borrow::Cow;
use std::io::Write;

use mcrs_minecraft_nbt::{COMPOUND_ID, LIST_ID, STRING_ID, split_wire};
use mcrs_minecraft_nbt_serde::encode_wire_bytes;
use mcrs_minecraft_wire::{Decode, Encode, Error, Result};

use crate::{ItemHover, Text, TextSerde};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawText<'a>(Cow<'a, [u8]>);

impl RawText<'static> {
    pub fn from_text<I: TextSerde>(text: &Text<I>) -> Result<RawText<'static>> {
        let mut bytes = Vec::new();
        encode_wire_bytes(text, &mut bytes).map_err(Error::other)?;
        Ok(RawText(Cow::Owned(bytes)))
    }
}

impl RawText<'_> {
    pub fn to_text(&self) -> Result<Text<ItemHover>> {
        let mut r = self.as_bytes();
        let text = Text::decode(&mut r)?;
        if !r.is_empty() {
            return Err(Error::invalid("a raw text holds bytes past its tag"));
        }
        Ok(text)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn copy_from(&mut self, other: &RawText<'_>) {
        let bytes = self.0.to_mut();
        bytes.clear();
        bytes.extend_from_slice(other.as_bytes());
    }

    #[must_use]
    pub fn reborrow(&self) -> RawText<'_> {
        RawText(Cow::Borrowed(&self.0))
    }

    pub fn into_owned(self) -> RawText<'static> {
        RawText(Cow::Owned(self.0.into_owned()))
    }
}

impl Encode for RawText<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        w.write_all(&self.0)?;
        Ok(())
    }
}

impl<'a> Decode<'a> for RawText<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        if !matches!(r.first(), Some(&(STRING_ID | COMPOUND_ID | LIST_ID)) | None) {
            return Err(Error::invalid(
                "a text is a string, a compound or a list tag",
            ));
        }
        Ok(RawText(Cow::Borrowed(split_wire(r)?)))
    }
}
