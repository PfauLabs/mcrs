use mcrs_minecraft_entity_key::{EntityUuid, mix};
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_random::fnv1a;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyedSeed {
    pub world: u64,
    pub table: Id<LootTable>,
    pub tick: u64,
    pub source: LootSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LootSource {
    Entity(EntityUuid),
    Block {
        at: BlockPos,
        turn: u32,
        cause: BlockLootCause,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockLootCause {
    Break,
    Removal,
}

pub fn name_key(name: &str) -> u64 {
    fnv1a(name.as_bytes())
}

pub(crate) fn stream(seed: KeyedSeed, name_key: u64) -> XoroshiroRandom {
    let state = [name_key, seed.tick]
        .into_iter()
        .fold(mix(seed.world), |state, word| mix(state ^ word));
    let key = match seed.source {
        LootSource::Entity(uuid) => uuid
            .words()
            .into_iter()
            .fold(state, |state, word| mix(state ^ word)),
        LootSource::Block { at, turn, cause } => [
            u64::from(at.x.cast_unsigned()),
            u64::from(at.y.cast_unsigned()),
            u64::from(at.z.cast_unsigned()),
            u64::from(turn),
            match cause {
                BlockLootCause::Break => 1,
                BlockLootCause::Removal => 2,
            },
        ]
        .into_iter()
        .fold(state, |state, word| mix(state ^ word)),
    };
    XoroshiroRandom::new(key)
}
