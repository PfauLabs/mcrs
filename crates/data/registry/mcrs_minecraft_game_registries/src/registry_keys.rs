use mcrs_minecraft_resource::{Registered, RegistryKey, ResourceLocation, rl};

pub enum ChatType {}

pub const CHAT_TYPE: RegistryKey<crate::registry_keys::ChatType> =
    <crate::registry_keys::ChatType as Registered>::REGISTRY;
impl Registered for crate::registry_keys::ChatType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:chat_type"));
}

pub enum SulfurCubeArchetype {}

pub const SULFUR_CUBE_ARCHETYPE: RegistryKey<crate::registry_keys::SulfurCubeArchetype> =
    <crate::registry_keys::SulfurCubeArchetype as Registered>::REGISTRY;
impl Registered for crate::registry_keys::SulfurCubeArchetype {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:sulfur_cube_archetype"));
}

pub enum TestEnvironment {}

pub const TEST_ENVIRONMENT: RegistryKey<crate::registry_keys::TestEnvironment> =
    <crate::registry_keys::TestEnvironment as Registered>::REGISTRY;
impl Registered for crate::registry_keys::TestEnvironment {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:test_environment"));
}

pub const TEST_ENVIRONMENT_DEFINITION_TYPE: RegistryKey<crate::test_environment_definition_type_keys::TestEnvironmentDefinitionType> = <crate::test_environment_definition_type_keys::TestEnvironmentDefinitionType as Registered>::REGISTRY;
impl Registered for crate::test_environment_definition_type_keys::TestEnvironmentDefinitionType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:test_environment_definition_type"));
}

pub enum TestInstance {}

pub const TEST_INSTANCE: RegistryKey<crate::registry_keys::TestInstance> =
    <crate::registry_keys::TestInstance as Registered>::REGISTRY;
impl Registered for crate::registry_keys::TestInstance {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:test_instance"));
}

pub const TEST_INSTANCE_TYPE: RegistryKey<crate::test_instance_type_keys::TestInstanceType> =
    <crate::test_instance_type_keys::TestInstanceType as Registered>::REGISTRY;
impl Registered for crate::test_instance_type_keys::TestInstanceType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:test_instance_type"));
}

pub enum WorldPreset {}

pub const WORLD_PRESET: RegistryKey<crate::registry_keys::WorldPreset> =
    <crate::registry_keys::WorldPreset as Registered>::REGISTRY;
impl Registered for crate::registry_keys::WorldPreset {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/world_preset"));
}

pub const STATIC_REGISTRIES: &[(ResourceLocation<'static>, &[ResourceLocation<'static>])] = &[
    (
        TEST_ENVIRONMENT_DEFINITION_TYPE.location(),
        crate::test_environment_definition_type_keys::TestEnvironmentDefinitionType::ENTRIES,
    ),
    (
        TEST_INSTANCE_TYPE.location(),
        crate::test_instance_type_keys::TestInstanceType::ENTRIES,
    ),
];
