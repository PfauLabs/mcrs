use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::ReportError;

#[expect(
    dead_code,
    reason = "the datapack listing is read with deny_unknown_fields, so its other registries key is declared and never read"
)]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Datapack {
    others: IgnoredAny,
    pub registries: BTreeMap<String, Flags>,
}

#[expect(
    dead_code,
    reason = "the flags are read with deny_unknown_fields, so the stable and tags keys are declared and never read"
)]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flags {
    pub elements: bool,
    stable: bool,
    tags: bool,
}

impl Datapack {
    pub fn read(stored: &Path) -> Result<Self, ReportError> {
        let path = stored.join("datapack.json");
        let text = fs::read_to_string(&path).map_err(|source| ReportError::Read {
            path: path.clone(),
            source,
        })?;
        serde_json::from_str(&text).map_err(|source| ReportError::Parse { path, source })
    }
}
