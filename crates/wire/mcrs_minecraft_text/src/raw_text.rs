use std::borrow::Cow;

use mcrs_minecraft_nbt::{Kind, NetworkTag};
use mcrs_minecraft_wire::{Decode, Encode, Error, Result, Sink};

use crate::{ItemHover, Text};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawText<'a>(Cow<'a, [u8]>);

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

    #[must_use]
    pub fn reborrow(&self) -> RawText<'_> {
        RawText(Cow::Borrowed(&self.0))
    }

    pub fn into_owned(self) -> RawText<'static> {
        RawText(Cow::Owned(self.0.into_owned()))
    }
}

impl Encode for RawText<'_> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        out.put(&self.0);
        Ok(())
    }
}

impl<'a> TryFrom<NetworkTag<'a>> for RawText<'a> {
    type Error = Error;

    fn try_from(tag: NetworkTag<'a>) -> Result<Self> {
        match tag.tag().kind() {
            Kind::String | Kind::Compound | Kind::List => {
                Ok(RawText(Cow::Borrowed(tag.as_bytes())))
            }
            _ => Err(Error::invalid(
                "a text is a string, a compound or a list tag",
            )),
        }
    }
}

impl<'a> Decode<'a> for RawText<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        NetworkTag::decode(r)?.try_into()
    }
}
