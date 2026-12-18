use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum StructureProcessorType;
    BlackstoneReplace = "minecraft:blackstone_replace",
    BlockAge = "minecraft:block_age",
    BlockIgnore = "minecraft:block_ignore",
    BlockRot = "minecraft:block_rot",
    Capped = "minecraft:capped",
    Gravity = "minecraft:gravity",
    JigsawReplacement = "minecraft:jigsaw_replacement",
    LavaSubmergedBlock = "minecraft:lava_submerged_block",
    Nop = "minecraft:nop",
    ProtectedBlocks = "minecraft:protected_blocks",
    Rule = "minecraft:rule",
}

impl Registered for StructureProcessorType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/structure_processor"));
}
