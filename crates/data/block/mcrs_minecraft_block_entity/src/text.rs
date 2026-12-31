use mcrs_minecraft_nbt::NbtTag;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Text {
    Plain(String),
    Rich(NbtTag),
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <NbtTag as Deserialize>::deserialize(deserializer).map(Text::from)
    }
}

impl From<NbtTag> for Text {
    fn from(tag: NbtTag) -> Self {
        match tag {
            NbtTag::String(text) => Text::Plain(text.into()),
            NbtTag::Compound(compound) => match compound.child_tags.as_slice() {
                [(key, NbtTag::String(text))] if key == "text" => Text::Plain(text.to_string()),
                _ => Text::Rich(NbtTag::Compound(compound)),
            },
            tag => Text::Rich(tag),
        }
    }
}
