use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::Deserialize;

#[data_value]
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ElementFile<T> {
    Key(ResourceLocationBuf),
    Inline(Box<T>),
}
