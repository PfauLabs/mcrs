use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_voxel::ColumnPos;
use std::collections::BTreeMap;

use crate::piece::Piece;
use glam::IVec3;
use mcrs_minecraft_block_predicate::predicate::HeightmapName;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::BoundingBox;
use mcrs_minecraft_core::{Mirror, Rotation};
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_worldgen_feature::placer::{BiomeMask, WorldStates};

use super::frozen::{ElementId, FrozenStructure, FrozenStructures, PoolId, TemplateId};

pub trait SiteWorld {
    fn biome_at(&mut self, block: IVec3) -> Option<u16>;
    fn column_admits(
        &mut self,
        x: i32,
        z: i32,
        min_block_y: i32,
        max_block_y: i32,
        biomes: &BiomeMask,
    ) -> bool;
    fn all_biomes_within(&mut self, centre: IVec3, radius: i32, biomes: &BiomeMask) -> bool;
    fn free_height(&mut self, x: i32, z: i32, heightmap: HeightmapName) -> i32;
    fn base_column(&mut self, x: i32, z: i32) -> BaseColumn<'_>;
    fn opaque(&self, state: VoxelId, heightmap: HeightmapName) -> bool;
    fn states(&self) -> &WorldStates;
    fn cold_enough_to_snow(&mut self, pos: IVec3, sea_level: i32) -> bool;
}

#[derive(Debug, Clone, Copy)]
pub struct BaseColumn<'a> {
    pub min_y: i32,
    pub states: &'a [VoxelId],
    pub air: VoxelId,
}

impl BaseColumn<'_> {
    pub fn block(&self, y: i32) -> VoxelId {
        usize::try_from(y - self.min_y)
            .ok()
            .and_then(|index| self.states.get(index))
            .copied()
            .unwrap_or(self.air)
    }
}

pub struct Context<'a, W> {
    pub frozen: &'a FrozenStructures,
    pub structure: &'a FrozenStructure,
    pub chunk: ColumnPos,
    pub seed: i64,
    pub height: HeightContext,
    pub accessor_min_y: i32,
    pub accessor_height: i32,
    pub world: &'a mut W,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CentrePiece {
    pub element: ElementId,
    pub position: IVec3,
    pub rotation: Rotation,
    pub bounds: BoundingBox,
    pub ground_level_delta: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stub {
    Jigsaw {
        centre: CentrePiece,
        aliases: BTreeMap<ResourceLocationBuf, PoolId>,
    },
    Rotated(Rotation),
    Portal {
        setup: usize,
        air_pocket: bool,
        template: TemplateId,
        rotation: Rotation,
        mirror: Mirror,
    },
    Fossil,
    Mineshaft(Vec<Piece>),
    Plain,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    pub position: IVec3,
    pub biome_ok: bool,
    pub rng: LegacyRandom,
    pub stub: Stub,
}
