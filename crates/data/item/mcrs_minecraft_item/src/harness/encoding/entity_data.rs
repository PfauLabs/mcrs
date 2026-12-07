use crate::component::common::TypedEntityData;
use crate::component::{BeeOccupant, Bees, BlockEntityData, EntityData};
use crate::harness::Sample;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, LIST_ID, STRING_ID};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation, rl};

impl Sample for Bees {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", LIST_ID)]
    }

    fn samples() -> Vec<Self> {
        vec![
            Bees::default(),
            Bees(vec![
                BeeOccupant {
                    entity_data: typed(rl!("minecraft:pig"), sample_tag()),
                    ticks_in_hive: mcrs_minecraft_codec::Bounded(10),
                    min_ticks_in_hive: mcrs_minecraft_codec::Bounded(600),
                },
                BeeOccupant {
                    entity_data: typed(rl!("minecraft:zombie"), NbtCompound::new()),
                    ticks_in_hive: mcrs_minecraft_codec::Bounded(0),
                    min_ticks_in_hive: mcrs_minecraft_codec::Bounded(-1),
                },
            ]),
        ]
    }
}

macro_rules! typed_entity_component_samples {
    ($($ty:ident [$first:literal, $second:literal]),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                typed_tags(&self.0.tag)
            }

            fn samples() -> Vec<Self> {
                vec![
                    $ty(typed(rl!($first), NbtCompound::new())),
                    $ty(typed(rl!($second), sample_tag())),
                ]
            }
        }
    )*};
}

typed_entity_component_samples! {
    EntityData ["minecraft:zombie", "minecraft:pig"],
    BlockEntityData ["minecraft:chest", "minecraft:sign"],
}

fn typed<R>(id: ResourceLocation<'static>, tag: NbtCompound) -> TypedEntityData<R> {
    TypedEntityData {
        id: ResourceKeyBuf::from_location(id.to_buf()),
        tag,
    }
}

fn sample_tag() -> NbtCompound {
    let mut tag = NbtCompound::new();
    tag.put_byte("Health", 20);
    tag.put_bool("IsBaby", true);
    tag.put_string("CustomName", "bee".into());
    tag
}

fn typed_tags(tag: &NbtCompound) -> Vec<(&'static str, u8)> {
    let mut tags = vec![("", COMPOUND_ID), ("id", STRING_ID)];
    if !tag.is_empty() {
        tags.extend([
            ("Health", BYTE_ID),
            ("IsBaby", BYTE_ID),
            ("CustomName", STRING_ID),
        ]);
    }
    tags
}
