use mcrs_minecraft_registries::{Refs, Resolved, dispatch, registry_value};
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use mcrs_minecraft_worldgen_key::registry_keys::Structure;
use serde::{Deserialize, Serialize};

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnSelector<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<SpawnCondition<M>>,
    pub priority: i32,
}

#[registry_value]
#[dispatch(registry = mcrs_minecraft_entity_data_key::spawn_condition_type_keys::SpawnConditionType)]
#[derive(Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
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
