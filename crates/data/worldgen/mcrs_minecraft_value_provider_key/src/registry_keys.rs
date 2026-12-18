use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const FLOAT_PROVIDER_TYPE: RegistryKey<crate::float_provider_type_keys::FloatProviderType> =
    <crate::float_provider_type_keys::FloatProviderType as Registered>::REGISTRY;

pub const HEIGHT_PROVIDER_TYPE: RegistryKey<crate::height_provider_type_keys::HeightProviderType> =
    <crate::height_provider_type_keys::HeightProviderType as Registered>::REGISTRY;

pub const INT_PROVIDER_TYPE: RegistryKey<crate::int_provider_type_keys::IntProviderType> =
    <crate::int_provider_type_keys::IntProviderType as Registered>::REGISTRY;
