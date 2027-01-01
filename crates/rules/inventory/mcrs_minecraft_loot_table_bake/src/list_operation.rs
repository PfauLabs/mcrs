use mcrs_minecraft_codec::at_most;
use mcrs_minecraft_data_value::data_value;
use serde::Deserialize;

#[data_value]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum ListOperation {
    ReplaceAll,
    ReplaceSection {
        #[serde(default)]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        offset: i32,
        #[serde(default, deserialize_with = "mcrs_minecraft_codec::strict")]
        size: Option<i32>,
    },
    Insert {
        #[serde(default)]
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        offset: i32,
    },
    Append,
}

#[data_value]
#[derive(Debug, Clone, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct StandaloneList<T, const MAX: usize = { usize::MAX }> {
    #[serde(deserialize_with = "at_most::<_, _, _, MAX>")]
    pub values: Vec<T>,
    #[serde(flatten)]
    pub operation: ListOperation,
}
