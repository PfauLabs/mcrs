use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum BlockSoundSet {}

pub const BLOCK_SOUND_SET: RegistryKey<crate::registry_keys::BlockSoundSet> =
    <crate::registry_keys::BlockSoundSet as Registered>::REGISTRY;
impl Registered for crate::registry_keys::BlockSoundSet {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:block_sound_set"));
}

pub enum SoundEvent {}

pub const SOUND_EVENT: RegistryKey<crate::registry_keys::SoundEvent> =
    <crate::registry_keys::SoundEvent as Registered>::REGISTRY;
impl Registered for crate::registry_keys::SoundEvent {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:sound_event"));
}
