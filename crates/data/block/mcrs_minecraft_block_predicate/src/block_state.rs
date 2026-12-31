use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_codec::text_entries;
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_nbt::{CompoundRef, NbtCompound, NbtTag, TagRef};
use mcrs_minecraft_resource::{InvalidResourceLocation, ResourceLocationBuf};
use mcrs_voxel::BlockStateId;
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
        deserialize_with = "text_entries"
    )]
    properties: Option<BTreeMap<String, String>>,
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
        of_a_known_block(match Form::deserialize(deserializer)? {
            Form::Bare(name) => BlockState::bare(name),
            Form::Stated(state) => state.into(),
        })
    }
}

pub(crate) fn of_a_known_block<E: serde::de::Error>(state: BlockState) -> Result<BlockState, E> {
    match Block::get(state.name.as_location()) {
        Some(_) => Ok(state),
        None => Err(E::custom(format_args!("unknown block: {}", state.name))),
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

#[data_value]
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

#[derive(Clone, Debug, PartialEq)]
pub struct ClientBlockState {
    pub tag: NbtTag,
    pub unread: bool,
}

pub fn client_block_state(saved: Option<&NbtTag>, blocks: &BlockDefinitions) -> ClientBlockState {
    let mut unread = false;
    let (name, properties) = match saved.map(NbtTag::view) {
        Some(TagRef::String(name)) => (Some(name.as_str()), None),
        Some(TagRef::Compound(state)) => {
            let properties = state.get("properties");
            unread = properties.is_some_and(|held| !matches!(held, TagRef::Compound(_)));
            (state.get_str("id"), state.get_compound("properties"))
        }
        _ => (None, None),
    };
    let Some(block) = name.and_then(|name| blocks.block(&name)) else {
        return ClientBlockState {
            tag: NbtTag::from(Block::Air.as_static_str()),
            unread: saved.is_some(),
        };
    };
    let mut state = block.default_state_id;
    for (property, value) in properties.into_iter().flat_map(CompoundRef::iter) {
        let property = property.as_str();
        if block.value_of(state, &property).is_none() {
            continue;
        }
        let stated = match value {
            TagRef::String(value) => block.with_text(state, &property, &value.as_str()),
            _ => None,
        };
        unread |= stated.is_none();
        state = stated.unwrap_or(state);
    }
    let id = NbtTag::from(block.identifier.as_str());
    let tag = match blocks.properties_of(state.number()) {
        Some((_, properties)) if !properties.is_empty() => {
            let mut values = NbtCompound::new();
            for (property, value) in properties {
                values.insert(&property, value);
            }
            let mut stated = NbtCompound::new();
            stated.insert("id", id);
            stated.insert("properties", values);
            NbtTag::Compound(stated)
        }
        _ => id,
    };
    ClientBlockState { tag, unread }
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
        assert_eq!(
            read(r#"{"type":"minecraft:simple","state":"minecraft:nope","id":"minecraft:stone"}"#)
                .as_deref(),
            Ok(r#"{"id":"minecraft:stone"}"#)
        );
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
