use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub const BLOCK: RegistryKey<crate::block_keys::Block> =
    <crate::block_keys::Block as Registered>::REGISTRY;
impl Registered for crate::block_keys::Block {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:block"));
}

pub const BLOCK_ENTITY_TYPE: RegistryKey<crate::block_entity_type_keys::BlockEntityType> =
    <crate::block_entity_type_keys::BlockEntityType as Registered>::REGISTRY;
impl Registered for crate::block_entity_type_keys::BlockEntityType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:block_entity_type"));
}

pub const BLOCK_PREDICATE_TYPE: RegistryKey<crate::block_predicate_type_keys::BlockPredicateType> =
    <crate::block_predicate_type_keys::BlockPredicateType as Registered>::REGISTRY;
impl Registered for crate::block_predicate_type_keys::BlockPredicateType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:block_predicate_type"));
}

pub enum BlockTransformer {}

pub const BLOCK_TRANSFORMER: RegistryKey<crate::registry_keys::BlockTransformer> =
    <crate::registry_keys::BlockTransformer as Registered>::REGISTRY;
impl Registered for crate::registry_keys::BlockTransformer {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:block_transformer"));
}

pub const FLUID: RegistryKey<crate::fluid_keys::Fluid> =
    <crate::fluid_keys::Fluid as Registered>::REGISTRY;
impl Registered for crate::fluid_keys::Fluid {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:fluid"));
}

pub enum DirectBlockStateProvider {}

pub const BLOCK_STATE_PROVIDER: RegistryKey<crate::registry_keys::DirectBlockStateProvider> =
    <crate::registry_keys::DirectBlockStateProvider as Registered>::REGISTRY;
impl Registered for crate::registry_keys::DirectBlockStateProvider {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/block_state_provider"));
}

pub const BLOCK_STATE_PROVIDER_TYPE: RegistryKey<
    crate::block_state_provider_type_keys::BlockStateProviderType,
> = <crate::block_state_provider_type_keys::BlockStateProviderType as Registered>::REGISTRY;
impl Registered for crate::block_state_provider_type_keys::BlockStateProviderType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/block_state_provider_type"));
}
