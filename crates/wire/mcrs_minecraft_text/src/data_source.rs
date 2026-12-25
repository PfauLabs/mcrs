use std::borrow::Cow;

use mcrs_minecraft_data_value::DataValueRef;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::{Deserialize, Serialize, de};

use crate::field_name;
use crate::held_fields::{read, required};

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(untagged)]
pub enum DataSource {
    Entity { entity: Cow<'static, str> },
    Block { block: Cow<'static, str> },
    Storage { storage: ResourceLocationBuf },
}

impl DataSource {
    pub(crate) fn from_held<E: de::Error>(fields: DataValueRef<'_>) -> Result<Self, E> {
        let entity = || {
            let entity = required(fields, field_name::ENTITY)?;
            Ok(Self::Entity { entity })
        };
        let block = || {
            let block = required(fields, field_name::BLOCK)?;
            Ok(Self::Block { block })
        };
        let storage = || {
            let storage = required(fields, field_name::STORAGE)?;
            Ok(Self::Storage { storage })
        };
        match read::<String, E>(fields, field_name::SOURCE)?.as_deref() {
            None => entity().or_else(|_: E| block()).or_else(|_: E| storage()),
            Some(field_name::ENTITY) => entity(),
            Some(field_name::BLOCK) => block(),
            Some(field_name::STORAGE) => storage(),
            Some(other) => Err(E::custom(format_args!("Unknown element id: {other}"))),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ScoreboardValueContent {
    pub name: Cow<'static, str>,
    pub objective: Cow<'static, str>,
}
