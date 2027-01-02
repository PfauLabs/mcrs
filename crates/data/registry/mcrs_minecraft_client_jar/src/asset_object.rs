use serde::{Deserialize, Serialize};

use crate::sha1_hex;

pub const OBJECTS: &str = "https://resources.download.minecraft.net";
pub(crate) const BEDROCK: &str = "bedrock/";

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetObject<'a> {
    pub path: &'a str,
    pub sha1: &'a str,
    pub size: u64,
}

pub(crate) const INDEX_OBJECTS: &[AssetObject<'static>] =
    &include!(concat!(env!("OUT_DIR"), "/index_objects.rs"));

pub(crate) const BEDROCK_OBJECTS: &[AssetObject<'static>] =
    &include!(concat!(env!("OUT_DIR"), "/bedrock_objects.rs"));

impl AssetObject<'_> {
    pub(crate) fn directory(&self) -> &str {
        self.sha1.get(..2).unwrap_or_default()
    }

    pub(crate) fn holds(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.size && sha1_hex(bytes) == self.sha1
    }
}
