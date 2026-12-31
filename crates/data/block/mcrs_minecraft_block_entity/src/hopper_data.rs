use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};

use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};

use crate::{ContainerData, Text};

fn minus_one() -> i32 {
    -1
}

#[derive(Clone, Debug, PartialEq)]
pub struct HopperData {
    pub container: ContainerData,
    pub transfer_cooldown: i32,
}

#[derive(Deserialize)]
struct HopperFields {
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    x: i32,
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    y: i32,
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    z: i32,
    #[serde(rename = "LootTable", default)]
    loot_table: Option<String>,
    #[serde(rename = "LootTableSeed", default)]
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    loot_table_seed: i64,
    #[serde(rename = "Items", default)]
    items: Vec<NbtCompound>,
    #[serde(rename = "CustomName", default)]
    custom_name: Option<Text>,
    #[serde(default)]
    lock: Option<NbtTag>,
    #[serde(default)]
    components: Option<NbtCompound>,
    #[serde(rename = "TransferCooldown", default = "minus_one")]
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    transfer_cooldown: i32,
}

impl<'de> Deserialize<'de> for HopperData {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let fields = HopperFields::deserialize(deserializer)?;
        Ok(HopperData {
            container: ContainerData {
                x: fields.x,
                y: fields.y,
                z: fields.z,
                loot_table: fields.loot_table,
                loot_table_seed: fields.loot_table_seed,
                items: fields.items,
                custom_name: fields.custom_name,
                lock: fields.lock,
                components: fields.components,
            },
            transfer_cooldown: fields.transfer_cooldown,
        })
    }
}

impl Serialize for HopperData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = serializer.serialize_struct("HopperData", 10)?;
        self.container.serialize_fields(&mut out)?;
        out.serialize_field("TransferCooldown", &self.transfer_cooldown)?;
        out.end()
    }
}
