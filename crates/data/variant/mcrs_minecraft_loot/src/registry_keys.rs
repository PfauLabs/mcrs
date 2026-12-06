use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum ContextFloatProvider {}

pub const CONTEXT_FLOAT_PROVIDER: RegistryKey<crate::registry_keys::ContextFloatProvider> =
    <crate::registry_keys::ContextFloatProvider as Registered>::REGISTRY;
impl Registered for crate::registry_keys::ContextFloatProvider {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:context_float_provider"));
}

pub const CONTEXT_FLOAT_PROVIDER_TYPE: RegistryKey<
    crate::context_float_provider_type_keys::ContextFloatProviderType,
> = <crate::context_float_provider_type_keys::ContextFloatProviderType as Registered>::REGISTRY;
impl Registered for crate::context_float_provider_type_keys::ContextFloatProviderType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:context_float_provider_type"));
}

pub enum ContextIntProvider {}

pub const CONTEXT_INT_PROVIDER: RegistryKey<crate::registry_keys::ContextIntProvider> =
    <crate::registry_keys::ContextIntProvider as Registered>::REGISTRY;
impl Registered for crate::registry_keys::ContextIntProvider {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:context_int_provider"));
}

pub const CONTEXT_INT_PROVIDER_TYPE: RegistryKey<
    crate::context_int_provider_type_keys::ContextIntProviderType,
> = <crate::context_int_provider_type_keys::ContextIntProviderType as Registered>::REGISTRY;
impl Registered for crate::context_int_provider_type_keys::ContextIntProviderType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:context_int_provider_type"));
}

pub const CONTEXT_KEY_SET: RegistryKey<crate::context_key_set_keys::ContextKeySet> =
    <crate::context_key_set_keys::ContextKeySet as Registered>::REGISTRY;
impl Registered for crate::context_key_set_keys::ContextKeySet {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:context_key_set"));
}

pub enum NamedItemModifier {}

pub const ITEM_MODIFIER: RegistryKey<crate::registry_keys::NamedItemModifier> =
    <crate::registry_keys::NamedItemModifier as Registered>::REGISTRY;
impl Registered for crate::registry_keys::NamedItemModifier {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:item_modifier"));
}

pub const LOOT_CONDITION_TYPE: RegistryKey<crate::loot_condition_type_keys::LootConditionType> =
    <crate::loot_condition_type_keys::LootConditionType as Registered>::REGISTRY;
impl Registered for crate::loot_condition_type_keys::LootConditionType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:loot_condition_type"));
}

pub const LOOT_FUNCTION_TYPE: RegistryKey<crate::loot_function_type_keys::LootFunctionType> =
    <crate::loot_function_type_keys::LootFunctionType as Registered>::REGISTRY;
impl Registered for crate::loot_function_type_keys::LootFunctionType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:loot_function_type"));
}

pub const LOOT_NBT_PROVIDER_TYPE: RegistryKey<
    crate::loot_nbt_provider_type_keys::LootNbtProviderType,
> = <crate::loot_nbt_provider_type_keys::LootNbtProviderType as Registered>::REGISTRY;
impl Registered for crate::loot_nbt_provider_type_keys::LootNbtProviderType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:loot_nbt_provider_type"));
}

pub const LOOT_POOL_ENTRY_TYPE: RegistryKey<crate::loot_pool_entry_type_keys::LootPoolEntryType> =
    <crate::loot_pool_entry_type_keys::LootPoolEntryType as Registered>::REGISTRY;
impl Registered for crate::loot_pool_entry_type_keys::LootPoolEntryType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:loot_pool_entry_type"));
}

pub const LOOT_SCORE_PROVIDER_TYPE: RegistryKey<
    crate::loot_score_provider_type_keys::LootScoreProviderType,
> = <crate::loot_score_provider_type_keys::LootScoreProviderType as Registered>::REGISTRY;
impl Registered for crate::loot_score_provider_type_keys::LootScoreProviderType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:loot_score_provider_type"));
}

pub enum LootTable {}

pub const LOOT_TABLE: RegistryKey<crate::registry_keys::LootTable> =
    <crate::registry_keys::LootTable as Registered>::REGISTRY;
impl Registered for crate::registry_keys::LootTable {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:loot_table"));
}

pub enum LootCondition {}

pub const PREDICATE: RegistryKey<crate::registry_keys::LootCondition> =
    <crate::registry_keys::LootCondition as Registered>::REGISTRY;
impl Registered for crate::registry_keys::LootCondition {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:predicate"));
}

pub enum SlotSource {}

pub const SLOT_SOURCE: RegistryKey<crate::registry_keys::SlotSource> =
    <crate::registry_keys::SlotSource as Registered>::REGISTRY;
impl Registered for crate::registry_keys::SlotSource {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:slot_source"));
}

pub const SLOT_SOURCE_TYPE: RegistryKey<crate::slot_source_type_keys::SlotSourceType> =
    <crate::slot_source_type_keys::SlotSourceType as Registered>::REGISTRY;
impl Registered for crate::slot_source_type_keys::SlotSourceType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:slot_source_type"));
}
