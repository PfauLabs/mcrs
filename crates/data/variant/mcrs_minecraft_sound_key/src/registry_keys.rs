use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum BlockSoundSet {}

pub const BLOCK_SOUND_SET: RegistryKey<crate::registry_keys::BlockSoundSet> =
    <crate::registry_keys::BlockSoundSet as Registered>::REGISTRY;
impl Registered for crate::registry_keys::BlockSoundSet {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:block_sound_set"));
}

pub const SOUND_EVENT: RegistryKey<crate::sound_event_keys::SoundEvent> =
    <crate::sound_event_keys::SoundEvent as Registered>::REGISTRY;
impl Registered for crate::sound_event_keys::SoundEvent {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:sound_event"));
}
