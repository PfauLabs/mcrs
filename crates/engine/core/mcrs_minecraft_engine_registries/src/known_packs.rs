use bevy_ecs::resource::Resource;
use mcrs_minecraft_datapack::KnownPack;

#[derive(Resource, Clone, Debug, Default)]
pub struct KnownPacks(pub Vec<KnownPack>);
