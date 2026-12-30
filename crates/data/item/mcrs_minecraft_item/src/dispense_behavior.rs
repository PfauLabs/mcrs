use mcrs_minecraft_block_key::registry_keys::BlockTransformer;
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_resource::RegistryValue;
use mcrs_minecraft_sound::Sound;
use mcrs_minecraft_value_provider::FloatProvider;
use serde::{Deserialize, Deserializer, Serialize};

fn projectile_spread<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let value = <f32 as Deserialize>::deserialize(d)?;
    if value.total_cmp(&0.0).is_ge() && value.total_cmp(&128.0).is_le() {
        Ok(value)
    } else {
        let value = mcrs_minecraft_snbt::java_float(value);
        Err(<D::Error as serde::de::Error>::custom(format_args!(
            "Value {value} outside of range [0.0:128.0]"
        )))
    }
}

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DispenseSound<M: Refs = Resolved> {
    pub sound: Sound<M>,
    pub volume: FloatProvider,
    pub pitch: FloatProvider,
}

#[registry_value]
#[data_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DispenseAction<M: Refs = Resolved> {
    #[serde(rename = "minecraft:brush_armadillo", alias = "brush_armadillo")]
    BrushArmadillo,
    #[serde(
        rename = "minecraft:charge_respawn_anchor",
        alias = "charge_respawn_anchor"
    )]
    ChargeRespawnAnchor,
    #[serde(rename = "minecraft:convert_to_mud", alias = "convert_to_mud")]
    ConvertToMud,
    #[serde(rename = "minecraft:drop_item", alias = "drop_item")]
    DropItem,
    #[serde(rename = "minecraft:empty_bucket", alias = "empty_bucket")]
    EmptyBucket,
    #[serde(rename = "minecraft:equip", alias = "equip")]
    Equip,
    #[serde(rename = "minecraft:equip_chest", alias = "equip_chest")]
    EquipChest,
    #[serde(rename = "minecraft:equip_sulfur_cube", alias = "equip_sulfur_cube")]
    EquipSulfurCube,
    #[serde(rename = "minecraft:fill_bottle", alias = "fill_bottle")]
    FillBottle,
    #[serde(rename = "minecraft:fill_bucket", alias = "fill_bucket")]
    FillBucket,
    #[serde(rename = "minecraft:grow_plant", alias = "grow_plant")]
    GrowPlant,
    #[serde(rename = "minecraft:ignite", alias = "ignite")]
    Ignite,
    #[serde(
        rename = "minecraft:insert_into_container",
        alias = "insert_into_container"
    )]
    InsertIntoContainer,
    #[serde(rename = "minecraft:place_armor_stand", alias = "place_armor_stand")]
    PlaceArmorStand,
    #[serde(rename = "minecraft:place_boat", alias = "place_boat")]
    PlaceBoat,
    #[serde(rename = "minecraft:place_minecart", alias = "place_minecart")]
    PlaceMinecart,
    #[serde(rename = "minecraft:place_block", alias = "place_block")]
    PlaceBlock,
    #[serde(rename = "minecraft:shear", alias = "shear")]
    Shear,
    #[serde(rename = "minecraft:shoot_projectile", alias = "shoot_projectile")]
    ShootProjectile {
        offset: [f64; 3],
        scale: f64,
        #[serde(deserialize_with = "projectile_spread")]
        uncertainty: f32,
        #[serde(deserialize_with = "projectile_spread")]
        power: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sound: Option<DispenseSound<M>>,
    },
    #[serde(
        rename = "minecraft:spawn_golem_from_carved_pumpkin",
        alias = "spawn_golem_from_carved_pumpkin"
    )]
    SpawnGolemFromCarvedPumpkin,
    #[serde(rename = "minecraft:spawn_mob", alias = "spawn_mob")]
    SpawnMob,
    #[serde(rename = "minecraft:spawn_tnt", alias = "spawn_tnt")]
    SpawnTnt,
    #[serde(
        rename = "minecraft:spawn_wither_from_wither_skeleton_skull",
        alias = "spawn_wither_from_wither_skeleton_skull"
    )]
    SpawnWitherFromWitherSkeletonSkull,
    #[serde(rename = "minecraft:transform_block", alias = "transform_block")]
    TransformBlock {
        transformer: M::Id<BlockTransformer>,
    },
}

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DispenseBehaviorValue<M: Refs = Resolved>(pub Vec<DispenseAction<M>>);

impl RegistryValue for DispenseBehaviorValue {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::DispenseBehaviorValue;
}
