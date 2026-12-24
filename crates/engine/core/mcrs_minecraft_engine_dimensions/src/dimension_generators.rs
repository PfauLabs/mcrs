use alloc::vec::Vec;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::DimensionList;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_world_preset::dimension::DimensionGeneration;

#[derive(Resource, Clone, Debug, Default)]
pub struct DimensionGenerators(pub Vec<DimensionGeneration>);

impl DimensionGenerators {
    pub fn iter<'a>(
        &'a self,
        dimensions: &'a DimensionList,
    ) -> impl Iterator<Item = (&'a ResourceKeyBuf<Dimension>, &'a DimensionGeneration)> {
        dimensions.iter().map(|(key, _)| key).zip(&self.0)
    }

    pub fn get(
        &self,
        dimensions: &DimensionList,
        dimension: &ResourceKeyBuf<Dimension>,
    ) -> Option<&DimensionGeneration> {
        self.0.get(dimensions.index_of(dimension)?)
    }
}
