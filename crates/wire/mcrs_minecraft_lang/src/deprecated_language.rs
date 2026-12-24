use std::collections::BTreeMap;

use serde::Deserialize;

pub const DEPRECATED_LANGUAGE: &str = "minecraft/lang/deprecated.json";

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct DeprecatedKeys {
    pub(crate) removed: Vec<String>,
    pub(crate) renamed: BTreeMap<String, String>,
}

impl DeprecatedKeys {
    pub fn from_json(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes)
    }
}
