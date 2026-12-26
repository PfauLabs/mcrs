use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_heightmap::HeightmapPredicates;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_key::biome_keys::THE_VOID;
use mcrs_voxel::{BlockStateId, ColumnPos};

use crate::column_draft::ColumnDraft;
use crate::ready_column::{ReadyColumn, ReadyColumnError};

#[derive(Clone, Copy)]
pub struct PlanInputs<'a> {
    pub seed: WorldSeed,
    pub layout: ColumnLayout,
    pub blocks: &'a BlockDefinitions,
    pub registries: &'a Registries,
    pub predicates: &'a HeightmapPredicates,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UnknownName {
    #[error("no block {0}")]
    Block(ResourceLocationBuf),
    #[error("no biome {0}")]
    Biome(ResourceLocationBuf),
}

impl PlanInputs<'_> {
    pub fn block(&self, name: ResourceLocation<'_>) -> Result<BlockStateId, UnknownName> {
        let name = ResourceLocationBuf::from(name);
        self.blocks
            .default_state(name.as_str())
            .ok_or(UnknownName::Block(name))
    }

    pub fn biome(&self, name: ResourceLocation<'_>) -> Result<u8, UnknownName> {
        self.registries
            .registry::<BiomeFile>()
            .and_then(|biomes| biomes.by_name(name))
            .and_then(|biome| biome.narrow().ok())
            .ok_or_else(|| UnknownName::Biome(name.into()))
    }

    pub fn ready_column(
        &self,
        fill: impl FnOnce(&mut ColumnDraft),
    ) -> Result<ReadyColumn, ReadyColumnError> {
        let mut draft = ColumnDraft::new(self.layout);
        draft.begin(ColumnPos::new(0, 0), self.biome(THE_VOID.location())?);
        fill(&mut draft);
        let column = draft.finish(self.blocks.state_count(), self.predicates)?;
        Ok(ReadyColumn(*column))
    }
}
