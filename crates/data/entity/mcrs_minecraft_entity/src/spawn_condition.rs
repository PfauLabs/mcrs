use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use mcrs_minecraft_worldgen_key::registry_keys::Structure;
use serde::{Deserialize, Serialize};

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpawnSelector<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<SpawnCondition<M>>,
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub priority: i32,
}

#[registry_value]
#[data_value(registry = mcrs_minecraft_entity_data_key::spawn_condition_type_keys::SpawnConditionType)]
#[derive(Debug, Clone, PartialEq)]
pub enum SpawnCondition<M: Refs = Resolved> {
    Structure {
        structures: M::Set<Structure>,
    },
    Biome {
        biomes: M::Set<mcrs_minecraft_worldgen_key::registry_keys::Biome>,
    },
    MoonBrightness {
        range: MinMaxBounds<f64>,
    },
}
