use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_random::fnv1a;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyedSeed {
    pub world: u64,
    pub table: Id<LootTable>,
    pub origin: BlockPos,
    pub tick: u64,
    pub turn: u32,
    pub cause: u32,
}

pub fn name_key(name: &str) -> u64 {
    fnv1a(name.as_bytes())
}

pub(crate) fn stream(seed: KeyedSeed, name_key: u64) -> XoroshiroRandom {
    let key = [
        name_key,
        u64::from(seed.origin.x.cast_unsigned()),
        u64::from(seed.origin.y.cast_unsigned()),
        u64::from(seed.origin.z.cast_unsigned()),
        seed.tick,
        u64::from(seed.cause) | (u64::from(seed.turn) << 32),
    ]
    .into_iter()
    .fold(mix(seed.world), |state, word| mix(state ^ word));
    XoroshiroRandom::new(key)
}

fn mix(value: u64) -> u64 {
    let value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}
