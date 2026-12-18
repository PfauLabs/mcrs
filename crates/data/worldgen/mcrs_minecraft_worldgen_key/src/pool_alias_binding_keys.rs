use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum PoolAliasBindingType;
    Random = "minecraft:random",
    RandomGroup = "minecraft:random_group",
    Direct = "minecraft:direct",
}

impl Registered for PoolAliasBindingType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/pool_alias_binding"));
}
