use mcrs_minecraft_resource::{Registered, RegistryKey, ResourceLocation};

pub const CARVER_TYPE: RegistryKey<crate::carver_type_keys::CarverType> =
    <crate::carver_type_keys::CarverType as Registered>::REGISTRY;

pub const STATIC_REGISTRIES: &[(ResourceLocation<'static>, &[ResourceLocation<'static>])] = &[(
    CARVER_TYPE.location(),
    crate::carver_type_keys::CarverType::ENTRIES,
)];
