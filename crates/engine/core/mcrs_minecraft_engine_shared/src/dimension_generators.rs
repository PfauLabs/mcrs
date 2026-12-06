use bevy_ecs::resource::Resource;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_world::world::dimension_list::DimensionList;
use mcrs_minecraft_game_registries::worldgen::chunk_generator::ChunkGenerator;
use mcrs_minecraft_resource::ResourceKeyBuf;

#[derive(Resource, Clone, Debug, Default)]
pub struct DimensionGenerators(pub Vec<ChunkGenerator>);

impl DimensionGenerators {
    pub fn iter<'a>(
        &'a self,
        dimensions: &'a DimensionList,
    ) -> impl Iterator<Item = (&'a ResourceKeyBuf<Dimension>, &'a ChunkGenerator)> {
        dimensions.iter().map(|(key, _)| key).zip(&self.0)
    }

    pub fn get(
        &self,
        dimensions: &DimensionList,
        dimension: &ResourceKeyBuf<Dimension>,
    ) -> Option<&ChunkGenerator> {
        self.0.get(dimensions.index_of(dimension)?)
    }
}
