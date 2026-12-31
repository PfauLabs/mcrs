use mcrs_minecraft_nbt::{NbtTag, TagRef};

#[derive(Clone, Debug, PartialEq)]
pub enum SelectedTag<'t> {
    Tag(TagRef<'t>),
    Element(NbtTag),
}

impl SelectedTag<'_> {
    #[must_use]
    pub fn into_owned(self) -> NbtTag {
        match self {
            SelectedTag::Tag(tag) => tag.to_tag(),
            SelectedTag::Element(element) => element,
        }
    }
}
