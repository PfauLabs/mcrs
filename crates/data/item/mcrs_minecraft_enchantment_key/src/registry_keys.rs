use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum Enchantment {}

pub const ENCHANTMENT: RegistryKey<crate::registry_keys::Enchantment> =
    <crate::registry_keys::Enchantment as Registered>::REGISTRY;
impl Registered for crate::registry_keys::Enchantment {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:enchantment"));
}

pub const ENCHANTMENT_EFFECT_COMPONENT_TYPE: RegistryKey<crate::enchantment_effect_component_type_keys::EnchantmentEffectComponentType> = <crate::enchantment_effect_component_type_keys::EnchantmentEffectComponentType as Registered>::REGISTRY;

pub const ENCHANTMENT_ENTITY_EFFECT_TYPE: RegistryKey<crate::enchantment_entity_effect_type_keys::EnchantmentEntityEffectType> = <crate::enchantment_entity_effect_type_keys::EnchantmentEntityEffectType as Registered>::REGISTRY;

pub const ENCHANTMENT_LEVEL_BASED_VALUE_TYPE: RegistryKey<crate::enchantment_level_based_value_type_keys::EnchantmentLevelBasedValueType> = <crate::enchantment_level_based_value_type_keys::EnchantmentLevelBasedValueType as Registered>::REGISTRY;

pub const ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE: RegistryKey<crate::enchantment_location_based_effect_type_keys::EnchantmentLocationBasedEffectType> = <crate::enchantment_location_based_effect_type_keys::EnchantmentLocationBasedEffectType as Registered>::REGISTRY;

pub const ENCHANTMENT_PROVIDER_TYPE: RegistryKey<
    crate::enchantment_provider_type_keys::EnchantmentProviderType,
> = <crate::enchantment_provider_type_keys::EnchantmentProviderType as Registered>::REGISTRY;

pub const ENCHANTMENT_VALUE_EFFECT_TYPE: RegistryKey<
    crate::enchantment_value_effect_type_keys::EnchantmentValueEffectType,
> = <crate::enchantment_value_effect_type_keys::EnchantmentValueEffectType as Registered>::REGISTRY;
