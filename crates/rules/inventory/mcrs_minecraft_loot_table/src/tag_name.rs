use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct TagName(pub ResourceLocationBuf);

impl TryFrom<String> for TagName {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let Some(name) = text.strip_prefix('#') else {
            return Err(format!("{text} is not a tag"));
        };
        ResourceLocationBuf::read(name)
            .map(TagName)
            .map_err(|error| error.to_string())
    }
}
