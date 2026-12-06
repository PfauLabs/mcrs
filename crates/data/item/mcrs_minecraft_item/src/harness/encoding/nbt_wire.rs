use crate::component::{
    BucketEntityData, ContainerLoot, CustomData, DebugStickState, MapDecoration, MapDecorations,
    Recipes,
};
use crate::harness::Sample;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::{COMPOUND_ID, DOUBLE_ID, FLOAT_ID, LIST_ID, LONG_ID, STRING_ID};
use mcrs_minecraft_resource::{ResourceKeyBuf, rl};
use std::collections::BTreeMap;

impl Sample for CustomData {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", mcrs_minecraft_nbt::COMPOUND_ID)];
        if !self.0.is_empty() {
            tags.extend([
                ("flag", mcrs_minecraft_nbt::BYTE_ID),
                ("count", mcrs_minecraft_nbt::SHORT_ID),
                ("big", mcrs_minecraft_nbt::INT_ID),
                ("seed", mcrs_minecraft_nbt::LONG_ID),
                ("ratio", mcrs_minecraft_nbt::FLOAT_ID),
                ("precise", mcrs_minecraft_nbt::DOUBLE_ID),
                ("nested", mcrs_minecraft_nbt::COMPOUND_ID),
                ("nested.ids", mcrs_minecraft_nbt::LIST_ID),
            ]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        let mut nested = NbtCompound::new();
        nested.put_string("name", "mcrs".into());
        nested.put_list("ids", vec![NbtTag::Byte(1), NbtTag::Byte(2)]);
        let mut full = NbtCompound::new();
        full.put_byte("flag", 1);
        full.put_short("count", 300);
        full.put_int("big", 100_000);
        full.put_long("seed", 1234567890123);
        full.put_float("ratio", 0.5);
        full.put_double("precise", 0.1);
        full.put_component("nested", nested);
        vec![CustomData::default(), CustomData(full)]
    }
}

impl Sample for BucketEntityData {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        self.0.nbt_tags()
    }

    fn samples() -> Vec<Self> {
        CustomData::samples()
            .into_iter()
            .map(BucketEntityData)
            .collect()
    }
}

impl Sample for MapDecorations {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if !self.0.is_empty() {
            tags.extend([
                ("m1", COMPOUND_ID),
                ("m1.type", STRING_ID),
                ("m1.x", DOUBLE_ID),
                ("m1.z", DOUBLE_ID),
                ("m1.rotation", FLOAT_ID),
            ]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            MapDecorations::default(),
            MapDecorations(BTreeMap::from([(
                "m1".to_string(),
                MapDecoration {
                    kind: ResourceKeyBuf::from_location(
                        mcrs_minecraft_map_decoration::map_decoration_type_keys::MapDecorationType::Player
                            .location()
                            .to_buf(),
                    ),
                    x: 1.5,
                    z: -2.5,
                    rotation: 90.0,
                },
            )])),
        ]
    }
}

impl Sample for DebugStickState {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if !self.0.is_empty() {
            tags.push((Block::OakLog.as_static_str(), STRING_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            DebugStickState::default(),
            DebugStickState(BTreeMap::from([(
                ResourceKeyBuf::from_location(Block::OakLog.location().to_buf()),
                "axis".to_string(),
            )])),
        ]
    }
}

impl Sample for Recipes {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", LIST_ID)]
    }

    fn samples() -> Vec<Self> {
        vec![
            Recipes::default(),
            Recipes(vec![
                ResourceKeyBuf::from_location(rl!("minecraft:stone").to_buf()),
                ResourceKeyBuf::from_location(rl!("minecraft:oak_planks").to_buf()),
            ]),
        ]
    }
}

impl Sample for ContainerLoot {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID), ("loot_table", STRING_ID)];
        if self.seed != 0 {
            tags.push(("seed", LONG_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        let loot_table: ResourceKeyBuf<LootTable> =
            mcrs_minecraft_loot::loot_table_keys::CHESTS_SIMPLE_DUNGEON.into();
        vec![
            ContainerLoot {
                loot_table: loot_table.clone(),
                seed: 0,
            },
            ContainerLoot {
                loot_table,
                seed: 123456789012,
            },
        ]
    }
}
