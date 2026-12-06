use serde::Deserialize;

use crate::tag_name::TagName;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum SetFile<T> {
    Tag(TagName),
    Many(Vec<T>),
    One(T),
}
