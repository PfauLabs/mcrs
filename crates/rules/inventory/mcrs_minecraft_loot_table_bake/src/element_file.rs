use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ElementFile<T> {
    Key(ResourceLocationBuf),
    Inline(Box<T>),
}
