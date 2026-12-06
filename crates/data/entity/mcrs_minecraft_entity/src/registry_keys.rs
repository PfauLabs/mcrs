use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub const STRUCTURE: RegistryKey<crate::spawn_condition::Structure> =
    <crate::spawn_condition::Structure as Registered>::REGISTRY;
impl Registered for crate::spawn_condition::Structure {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/structure"));
}
