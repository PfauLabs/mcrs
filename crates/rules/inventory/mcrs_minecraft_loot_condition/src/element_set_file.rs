use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum ElementSetFile<P> {
    Tag(ElementTag),
    Many(Vec<P>),
    One(P),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct ElementTag(pub(crate) ResourceLocationBuf);

impl TryFrom<String> for ElementTag {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let tag = text.strip_prefix('#').ok_or("not a #tag")?;
        ResourceLocationBuf::read(tag)
            .map(ElementTag)
            .map_err(|error| error.to_string())
    }
}
