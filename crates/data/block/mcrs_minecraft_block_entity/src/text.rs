use std::borrow::Cow;

use mcrs_minecraft_nbt::Tag;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Text {
    Plain(String),
    Rich(Tag),
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <Tag as Deserialize>::deserialize(deserializer).map(Text::from)
    }
}

impl From<Tag> for Text {
    fn from(tag: Tag) -> Self {
        match tag {
            Tag::String(text) => Text::Plain(text.into()),
            Tag::Compound(compound) => match compound
                .get_str("text")
                .filter(|_| compound.len() == 1)
                .map(Cow::into_owned)
            {
                Some(text) => Text::Plain(text),
                None => Text::Rich(Tag::Compound(compound)),
            },
            tag => Text::Rich(tag),
        }
    }
}
