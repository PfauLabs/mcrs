use std::collections::BTreeSet;
use std::fmt::Display;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::GeneratorSpawn;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the generator {generator} failed: {text}")]
pub struct GeneratorFailure {
    pub generator: ResourceLocationBuf,
    pub text: String,
}

impl GeneratorFailure {
    pub fn new(generator: ResourceLocation<'_>, error: impl Display) -> Self {
        Self {
            generator: generator.to_buf(),
            text: error.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GeneratorType {
    pub id: ResourceLocation<'static>,
    pub read: fn(&ChunkGenerator) -> Result<ChunkGenerator, GeneratorFailure>,
    pub plan: fn(&DimensionRecipe, &DimensionBuild<'_>, &mut World) -> Result<(), GeneratorFailure>,
    pub spawn: fn(&DimensionRecipe, &World) -> GeneratorSpawn,
    pub sea_level: fn(&DimensionRecipe, &World) -> i32,
    pub attach: fn(&mut World, Entity, &mut World),
}

#[derive(Resource, Clone, Debug, Default)]
pub struct GeneratorTypes(Vec<GeneratorType>);

impl GeneratorTypes {
    pub fn add(&mut self, row: GeneratorType) {
        self.0.push(row);
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<GeneratorType> {
        self.0.iter().find(|row| row.id == *id).copied()
    }

    #[must_use]
    pub fn repeated(&self) -> Option<ResourceLocation<'static>> {
        let mut seen = BTreeSet::new();
        self.0.iter().map(|row| row.id).find(|id| !seen.insert(*id))
    }
}
