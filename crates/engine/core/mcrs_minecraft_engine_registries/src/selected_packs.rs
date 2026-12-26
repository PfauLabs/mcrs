use bevy_ecs::resource::Resource;
use mcrs_minecraft_datapack::KnownPack;
use mcrs_minecraft_resource::EnabledFeatures;

#[derive(Resource, Clone, Debug, Default)]
pub struct SelectedPacks {
    pub known: Vec<KnownPack>,
    pub enabled_features: EnabledFeatures,
}
