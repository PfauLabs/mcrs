use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_resource::{InvalidResourceLocation, ResourceLocationBuf};
use mcrs_voxel::BlockStateId;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Hash, PartialEq, Eq, Debug, Clone)]
pub struct BlockState {
    pub name: ResourceLocationBuf,
    pub properties: Option<BTreeMap<String, String>>,
}

impl From<Block> for BlockState {
    fn from(block: Block) -> Self {
        Self::bare(block.location().to_buf())
    }
}

impl BlockState {
    pub fn bare(name: ResourceLocationBuf) -> Self {
        BlockState {
            name,
            properties: None,
        }
    }

    pub fn minecraft(name: &str) -> Result<Self, InvalidResourceLocation> {
        Ok(Self::bare(ResourceLocationBuf::minecraft(name)?))
    }

    pub fn with(mut self, property: &str, value: &str) -> Self {
        self.properties
            .get_or_insert_default()
            .insert(property.to_string(), value.to_string());
        self
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct StatedBlockState {
    id: ResourceLocationBuf,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_properties"
    )]
    properties: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum PropertyText {
    Text(String),
    Invalid(IgnoredAny),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StatedProperties {
    Map(BTreeMap<String, PropertyText>),
    Invalid(IgnoredAny),
}

fn lenient_properties<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, String>>, D::Error> {
    Ok(match StatedProperties::deserialize(deserializer)? {
        StatedProperties::Map(properties) => Some(
            properties
                .into_iter()
                .filter_map(|(property, value)| match value {
                    PropertyText::Text(text) => Some((property, text)),
                    PropertyText::Invalid(_) => None,
                })
                .collect(),
        ),
        StatedProperties::Invalid(_) => None,
    })
}

impl From<StatedBlockState> for BlockState {
    fn from(state: StatedBlockState) -> Self {
        BlockState {
            name: state.id,
            properties: state.properties,
        }
    }
}

impl<'de> Deserialize<'de> for BlockState {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Form::deserialize(deserializer)? {
            Form::Bare(name) => Ok(BlockState::bare(name)),
            Form::Stated(state) => Ok(state.into()),
        }
    }
}

impl Serialize for BlockState {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.properties {
            None => self.name.serialize(serializer),
            Some(_) => serialize_stated(self, serializer),
        }
    }
}

pub(crate) fn serialize_stated<S: serde::Serializer>(
    state: &BlockState,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    StatedBlockState {
        id: state.name.clone(),
        properties: state.properties.clone(),
    }
    .serialize(serializer)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Form {
    Bare(ResourceLocationBuf),
    Stated(StatedBlockState),
}

pub fn try_resolve_state(blocks: &BlockDefinitions, state: &BlockState) -> Option<BlockStateId> {
    let block = blocks.block(state.name.as_str())?;
    let mut id = block.default_state_id;
    for (property, value) in state.properties.iter().flatten() {
        id = block.with_text(id, property, value).unwrap_or(id);
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_block_id_round_trips_without_a_property_map() {
        let state: BlockState = serde_json::from_str(r#""minecraft:stone""#).unwrap();
        assert_eq!(state.name.as_str(), "minecraft:stone");
        assert!(state.properties.is_none());
        assert_eq!(
            serde_json::to_string(&state).unwrap(),
            r#""minecraft:stone""#
        );
    }

    #[test]
    fn a_stated_block_keeps_its_properties() {
        let state: BlockState =
            serde_json::from_str(r#"{"id":"minecraft:water","properties":{"level":"0"}}"#).unwrap();
        assert_eq!(state.properties.as_ref().unwrap()["level"], "0");
        assert_eq!(
            serde_json::to_string(&state).unwrap(),
            r#"{"id":"minecraft:water","properties":{"level":"0"}}"#
        );
    }

    #[test]
    fn a_provider_reads_the_one_form_that_is_valid() {
        type Provider = crate::provider::BlockStateProvider<mcrs_minecraft_registries::Named>;
        let read = |json: &str| {
            serde_json::from_str::<Provider>(json)
                .map(|provider| serde_json::to_string(&provider).unwrap())
                .map_err(|error| error.to_string())
        };
        let typed = r#"{"type":"minecraft:simple","state":"minecraft:dirt"}"#;
        assert_eq!(read(typed).as_deref(), Ok(typed));
        assert_eq!(
            read(r#"{"type":"minecraft:simple","state":"minecraft:dirt","id":"my:note"}"#)
                .as_deref(),
            Ok(typed)
        );
        assert_eq!(
            read(r#"{"type":"minecraft:simple","id":"minecraft:stone"}"#).as_deref(),
            Ok(r#"{"id":"minecraft:stone"}"#)
        );
        read(r#"{"type":"minecraft:simple","state":"minecraft:dirt","id":"minecraft:stone"}"#)
            .unwrap_err();
        read("{}").unwrap_err();
    }

    #[test]
    fn a_provider_state_named_alone_keeps_its_object_form() {
        let json = r#"{"id":"minecraft:stone"}"#;
        let provider: crate::provider::BlockStateProvider<mcrs_minecraft_registries::Named> =
            serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_string(&provider).unwrap(), json);
    }
}
