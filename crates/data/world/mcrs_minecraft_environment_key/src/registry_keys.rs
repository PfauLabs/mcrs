use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub const ACTIVITY: RegistryKey<crate::activity_keys::Activity> =
    <crate::activity_keys::Activity as Registered>::REGISTRY;

pub const ENVIRONMENT_ATTRIBUTE: RegistryKey<
    crate::environment_attribute_keys::EnvironmentAttribute,
> = <crate::environment_attribute_keys::EnvironmentAttribute as Registered>::REGISTRY;

pub enum Timeline {}

pub const TIMELINE: RegistryKey<crate::registry_keys::Timeline> =
    <crate::registry_keys::Timeline as Registered>::REGISTRY;
impl Registered for crate::registry_keys::Timeline {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:timeline"));
}

pub enum WorldClock {}

pub const WORLD_CLOCK: RegistryKey<crate::registry_keys::WorldClock> =
    <crate::registry_keys::WorldClock as Registered>::REGISTRY;
impl Registered for crate::registry_keys::WorldClock {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:world_clock"));
}
