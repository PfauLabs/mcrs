use mcrs_minecraft_resource::{ResourceKey, rl};

pub const AMPLIFIED: ResourceKey<'static, crate::registry_keys::WorldPreset> =
    ResourceKey::new(rl!("minecraft:amplified"));
pub const DEBUG_ALL_BLOCK_STATES: ResourceKey<'static, crate::registry_keys::WorldPreset> =
    ResourceKey::new(rl!("minecraft:debug_all_block_states"));
pub const FLAT: ResourceKey<'static, crate::registry_keys::WorldPreset> =
    ResourceKey::new(rl!("minecraft:flat"));
pub const FLAT_ALL_DIMENSIONS: ResourceKey<'static, crate::registry_keys::WorldPreset> =
    ResourceKey::new(rl!("minecraft:flat_all_dimensions"));
pub const LARGE_BIOMES: ResourceKey<'static, crate::registry_keys::WorldPreset> =
    ResourceKey::new(rl!("minecraft:large_biomes"));
pub const NORMAL: ResourceKey<'static, crate::registry_keys::WorldPreset> =
    ResourceKey::new(rl!("minecraft:normal"));
pub const SINGLE_BIOME_SURFACE: ResourceKey<'static, crate::registry_keys::WorldPreset> =
    ResourceKey::new(rl!("minecraft:single_biome_surface"));
