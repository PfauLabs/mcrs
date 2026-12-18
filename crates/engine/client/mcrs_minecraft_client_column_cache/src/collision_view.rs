use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_world::CollisionSection;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::FluidSample;
use mcrs_minecraft_collision_world::SectionLookup;
use mcrs_minecraft_collision_world::SectionMasks;
use mcrs_minecraft_collision_world::WorldBorder;
use mcrs_minecraft_collision_world::fluid_from_table;
use mcrs_minecraft_volume::DenseSection;
use mcrs_minecraft_volume::SectionBlocks;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;

use mcrs_minecraft_client_column::Columns;

#[derive(Clone, Copy, Debug)]
pub struct ClientBlocks<'a, C> {
    columns: &'a C,
    tables: &'a Tables,
}

impl<'a, C: Columns> ClientBlocks<'a, C> {
    #[must_use]
    pub fn new(columns: &'a C, tables: &'a Tables) -> Self {
        Self { columns, tables }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ClientSection<'a> {
    blocks: DenseSection<'a>,
    masks: SectionMasks,
}

impl<C: Columns> CollisionWorld for ClientBlocks<'_, C> {
    type Section<'s>
        = ClientSection<'s>
    where
        Self: 's;

    fn section(&self, at: SectionPos) -> SectionLookup<Self::Section<'_>> {
        let Some(extent) = self.columns.extent() else {
            return SectionLookup::Outside;
        };
        if !extent.contains_section_y(at.y) {
            return SectionLookup::Outside;
        }
        let Some(column) = self.columns.column(at.x, at.z) else {
            return SectionLookup::Unloaded;
        };
        let section = match column.section(at.y) {
            Some(stored) => ClientSection {
                blocks: DenseSection(&stored.blocks),
                masks: SectionMasks::from_palette(
                    &self.tables.collision,
                    stored.states.iter().copied(),
                ),
            },
            None => ClientSection {
                blocks: DenseSection::air(),
                masks: SectionMasks::EMPTY,
            },
        };
        SectionLookup::Loaded(section)
    }

    fn border(&self) -> Option<&WorldBorder> {
        None
    }

    fn fluid_at(&self, pos: BlockPos) -> Option<FluidSample> {
        fluid_from_table(self, &self.tables.collision, pos)
    }
}

impl CollisionSection for ClientSection<'_> {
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

    use super::*;
    use crate::column_store::ColumnStore;
    use mcrs_minecraft_client_column::Column;
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::ColumnPos;

    #[test]
    fn a_section_reads_as_outside_or_unloaded_by_its_place() {
        let blocks = TestBlocks::new();
        let tables = Tables::new(blocks.table.clone());
        let layout = ColumnLayout::new(0, 2).expect("a column extent");
        let mut store = ColumnStore::default();
        store.enter(layout);
        store.insert(
            ColumnPos::new(0, 0),
            Column::unlit(layout.min_section_y(), vec![None, None]),
        );
        let world = ClientBlocks::new(&store, &tables);
        for (at, expected) in [
            (SectionPos::new(0, -1, 0), SectionLookup::Outside),
            (SectionPos::new(0, 2, 0), SectionLookup::Outside),
            (SectionPos::new(1, 0, 0), SectionLookup::Unloaded),
        ] {
            let read: SectionLookup<()> = match world.section(at) {
                SectionLookup::Outside => SectionLookup::Outside,
                SectionLookup::Unloaded => SectionLookup::Unloaded,
                SectionLookup::Loaded(_) => SectionLookup::Loaded(()),
            };
            assert_eq!(read, expected, "{at:?}");
        }
    }
}
