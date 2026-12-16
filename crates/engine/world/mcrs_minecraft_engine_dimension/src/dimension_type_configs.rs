use bevy_ecs::resource::Resource;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource_id::Id;

use crate::DimensionTypeConfig;

#[derive(Resource, Clone, Debug, Default)]
pub struct DimensionTypeConfigs(Vec<DimensionTypeConfig>);

impl DimensionTypeConfigs {
    #[must_use]
    pub fn of(registries: &Registries) -> Self {
        Self(
            registries
                .registry::<DimensionTypeFile>()
                .map(|types| {
                    types
                        .iter()
                        .map(|(_, _, file)| DimensionTypeConfig::new(file.min_y, file.height))
                        .collect()
                })
                .unwrap_or_default(),
        )
    }

    #[must_use]
    pub fn get(&self, dimension_type: Id<DimensionType>) -> Option<DimensionTypeConfig> {
        self.0.get(usize::from(dimension_type.number())).copied()
    }
}
