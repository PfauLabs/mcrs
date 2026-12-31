use mcrs_minecraft_nbt::{Tag, TagRef};

#[derive(Clone, Debug, PartialEq)]
pub enum SelectedTag<'t> {
    Tag(TagRef<'t>),
    Element(Tag),
}

impl SelectedTag<'_> {
    #[must_use]
    pub fn into_owned(self) -> Tag {
        match self {
            SelectedTag::Tag(tag) => tag.to_tag(),
            SelectedTag::Element(element) => element,
        }
    }
}
