use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const CHUNK_STATUS: RegistryKey<crate::chunk_status_keys::ChunkStatus> =
    <crate::chunk_status_keys::ChunkStatus as Registered>::REGISTRY;
