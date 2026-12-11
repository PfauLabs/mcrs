use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_voxel::ColumnPos;
use std::collections::BTreeMap;

use crate::piece::Piece;
use crate::piece_box::PieceBox;
use glam::IVec3;
use mcrs_minecraft_block_predicate::predicate::HeightmapName;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::{Mirror, Rotation};
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_worldgen_feature::placer::{BiomeMask, WorldStates};

use super::frozen::{ElementId, FrozenStructure, FrozenStructures, PoolId, TemplateId};
use crate::orient::random_rotation;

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

impl<W: SiteWorld> Context<'_, W> {
    pub(crate) fn terrain_column_admits(&mut self, x: i32, z: i32) -> bool {
        let max_y = self.accessor_min_y + self.accessor_height - 1;
        self.world
            .column_admits(x, z, self.accessor_min_y - 1, max_y, &self.structure.biomes)
    }

    pub(crate) fn first_occupied_height(
        &mut self,
        x: i32,
        z: i32,
        heightmap: HeightmapName,
    ) -> i32 {
        self.world.free_height(x, z, heightmap) - 1
    }

    pub(crate) fn on_top_of_chunk_centre(
        &mut self,
        heightmap: HeightmapName,
    ) -> Option<(IVec3, Stub)> {
        let middle = self.chunk.middle_block(0);
        let (x, z) = (middle.x, middle.z);
        self.terrain_column_admits(x, z)
            .then(|| self.on_top_of_chunk_centre_without_biome_check(heightmap))
    }

    pub(crate) fn on_top_of_chunk_centre_without_biome_check(
        &mut self,
        heightmap: HeightmapName,
    ) -> (IVec3, Stub) {
        let middle = self.chunk.middle_block(0);
        let (x, z) = (middle.x, middle.z);
        let y = self.first_occupied_height(x, z, heightmap);
        (IVec3::new(x, y, z), Stub::Plain)
    }

    pub(crate) fn corner_heights(
        &mut self,
        min_x: i32,
        size_x: i32,
        min_z: i32,
        size_z: i32,
    ) -> [i32; 4] {
        [
            (min_x, min_z),
            (min_x, min_z + size_z),
            (min_x + size_x, min_z),
            (min_x + size_x, min_z + size_z),
        ]
        .map(|(x, z)| self.first_occupied_height(x, z, HeightmapName::WorldSurfaceWg))
    }

    pub(crate) fn lowest_y(&mut self, min_x: i32, min_z: i32, size_x: i32, size_z: i32) -> i32 {
        let [first, rest @ ..] = self.corner_heights(min_x, size_x, min_z, size_z);
        rest.into_iter().fold(first, i32::min)
    }

    pub(crate) fn lowest_y_in_5_by_5(&mut self, x: i32, z: i32, rotation: Rotation) -> i32 {
        let (offset_x, offset_z) = match rotation {
            Rotation::None => (5, 5),
            Rotation::Clockwise90 => (-5, 5),
            Rotation::Clockwise180 => (-5, -5),
            Rotation::Counterclockwise90 => (5, -5),
        };
        self.lowest_y(x, z, offset_x, offset_z)
    }

    pub(crate) fn single_piece_site(&mut self, width: i32, depth: i32) -> Option<(IVec3, Stub)> {
        let middle = self.chunk.middle_block(0);
        let (x, z) = (middle.x, middle.z);
        if !self.terrain_column_admits(x, z) {
            return None;
        }
        let corner = self.chunk.min_block(0);
        let (min_x, min_z) = (corner.x, corner.z);
        if self.lowest_y(min_x, min_z, width, depth) < self.height.sea_level {
            return None;
        }
        Some(self.on_top_of_chunk_centre_without_biome_check(HeightmapName::WorldSurfaceWg))
    }

    pub(crate) fn lowest_corner_site(&mut self, rng: &mut LegacyRandom) -> Option<(IVec3, Stub)> {
        let corner = self.chunk.min_block(0);
        let (x, z) = (corner.x + 7, corner.z + 7);
        if !self.terrain_column_admits(x, z) {
            return None;
        }
        let rotation = random_rotation(rng);
        let y = self.lowest_y_in_5_by_5(x, z, rotation);
        (y >= 60).then_some((IVec3::new(x, y, z), Stub::Rotated(rotation)))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CentrePiece {
    pub element: ElementId,
    pub position: IVec3,
    pub rotation: Rotation,
    pub bounds: PieceBox,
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
