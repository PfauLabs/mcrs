use std::borrow::Cow;

use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::{Deserialize, Serialize};

use crate::discriminator::{source_block, source_entity, source_storage};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DataSource {
    Entity {
        #[serde(
            rename = "source",
            default,
            deserialize_with = "source_entity",
            skip_serializing
        )]
        typed: (),
        entity: Cow<'static, str>,
    },
    Block {
        #[serde(
            rename = "source",
            default,
            deserialize_with = "source_block",
            skip_serializing
        )]
        typed: (),
        block: Cow<'static, str>,
    },
    Storage {
        #[serde(
            rename = "source",
            default,
            deserialize_with = "source_storage",
            skip_serializing
        )]
        typed: (),
        storage: ResourceLocationBuf,
    },
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ScoreboardValueContent {
    pub name: Cow<'static, str>,
    pub objective: Cow<'static, str>,
}
