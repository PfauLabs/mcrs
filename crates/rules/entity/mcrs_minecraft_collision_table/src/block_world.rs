use mcrs_minecraft_collision_shape::CollisionTable;
use mcrs_minecraft_collision_world::CollisionSection;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::FluidSample;
use mcrs_minecraft_collision_world::SectionLookup;
use mcrs_minecraft_collision_world::SectionMasks;
use mcrs_minecraft_collision_world::WorldBorder;
use mcrs_minecraft_collision_world::fluid_from_table;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_minecraft_volume::PaletteBuffer;
use mcrs_minecraft_volume::SectionBlocks;
use mcrs_minecraft_volume::Unavailable;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;

pub struct BlockWorld<'a, V> {
    pub blocks: &'a V,
    pub table: &'a CollisionTable,
}

pub struct BlockSection<S> {
    blocks: S,
    masks: SectionMasks,
}

impl<V: BlockVolume> CollisionWorld for BlockWorld<'_, V> {
    type Section<'s>
        = BlockSection<V::Section<'s>>
    where
        Self: 's;

    fn section(&self, at: SectionPos) -> SectionLookup<Self::Section<'_>> {
        match self.blocks.section(at) {
            Ok(blocks) => {
                let mut buffer = PaletteBuffer::default();
                let states = blocks.palette(&mut buffer).iter().map(|(state, _)| state);
                let masks = SectionMasks::from_palette(self.table, states);
                SectionLookup::Loaded(BlockSection { blocks, masks })
            }
            Err(Unavailable::Outside) => SectionLookup::Outside,
            Err(Unavailable::Unloaded | Unavailable::Foreign) => SectionLookup::Unloaded,
        }
    }

    fn border(&self) -> Option<&WorldBorder> {
        None
    }

    fn fluid_at(&self, pos: BlockPos) -> Option<FluidSample> {
        fluid_from_table(self, self.table, pos)
    }
}

impl<S: SectionBlocks> CollisionSection for BlockSection<S> {
    fn masks(&self) -> Option<&SectionMasks> {
        Some(&self.masks)
    }

    fn state(&self, at: LocalPos) -> BlockStateId {
        self.blocks.get(at)
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_physics_fixtures::TestBlocks;
    use mcrs_minecraft_volume::BlockVolumeMut;
    use mcrs_minecraft_volume_paletted::SparseVolume;
    use mcrs_voxel::BlockPos;

    use super::*;

    #[test]
    fn the_masks_of_a_section_cover_the_masks_from_its_blocks() {
        let blocks = TestBlocks::new();
        let mut volume = SparseVolume::unbounded();
        for (y, state) in [
            (0, BlockStateId::AIR),
            (1, blocks.stone),
            (2, BlockStateId::AIR),
        ] {
            volume.insert(SectionPos::new(0, y, 0), state);
        }
        volume
            .set_block(BlockPos::new(3, 40, 5), blocks.stone)
            .unwrap();
        let world = BlockWorld {
            blocks: &volume,
            table: &blocks.table,
        };
        for y in 0..3 {
            let SectionLookup::Loaded(section) = world.section(SectionPos::new(0, y, 0)) else {
                panic!("section {y} is loaded");
            };
            let masks = section.masks().unwrap();
            let exact = SectionMasks::from_states(&blocks.table, |at| section.state(at));
            assert_eq!(masks.solid & exact.solid, exact.solid, "section {y}");
            assert_eq!(masks.air_only, exact.air_only, "section {y}");
            assert_eq!(masks.large, exact.large, "section {y}");
            assert_eq!(masks.inside, exact.inside, "section {y}");
        }
    }
}
