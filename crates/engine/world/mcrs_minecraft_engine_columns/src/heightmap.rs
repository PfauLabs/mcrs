use bevy_app::{App, Last, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_section::{ColumnIndex, SectionIndex};
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, HeightmapPredicates, MotionHeightmap, NoLeavesHeightmap, SolidHeightmap,
    SurfaceHeightmap, apply_write, heightmap_predicates,
};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_voxel::{ColumnPos, SectionPos};
use rustc_hash::FxHashMap;

#[derive(Resource, Clone)]
pub struct BlockHeightmapPredicates(pub HeightmapPredicates);

pub struct HeightmapPredicatesPlugin;

impl Plugin for HeightmapPredicatesPlugin {
    fn build(&self, _app: &mut App) {}

    fn finish(&self, app: &mut App) {
        let world = app.world();
        let tags = world
            .get_resource::<CurrentRegistries>()
            .and_then(|registries| registries.tags::<Block>());
        let (Some(blocks), Some(tags)) = (world.get_resource::<Blocks>(), tags) else {
            tracing::error!(
                "the registries declare no block registry with its tags; there are no heightmap predicates"
            );
            return;
        };
        let predicates = BlockHeightmapPredicates(heightmap_predicates(blocks, &tags));
        app.insert_resource(predicates);
    }
}

#[derive(Resource, Default, Debug)]
pub struct PendingColumnHeightmaps(pub FxHashMap<(Entity, ColumnPos), ColumnHeightmapSet>);

pub struct DimHeightmapPlugin;

impl Plugin for DimHeightmapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingColumnHeightmaps>().add_systems(
            Last,
            update_column_heightmaps.run_if(resource_exists::<BlockHeightmapPredicates>),
        );
    }
}

pub fn prime_column_heightmaps(
    mut pending: ResMut<PendingColumnHeightmaps>,
    indices: Query<&ColumnIndex>,
    dim_configs: Query<&DimensionTypeConfig>,
    mut columns: Query<
        Option<(
            &mut SurfaceHeightmap,
            &mut SolidHeightmap,
            &mut MotionHeightmap,
            &mut NoLeavesHeightmap,
        )>,
    >,
    mut commands: Commands,
) {
    if pending.0.is_empty() {
        return;
    }
    for ((dimension, col), built) in pending.0.drain() {
        let Some(entity) = indices
            .get(dimension)
            .ok()
            .and_then(|index| index.get(&col))
            .map(|slot| slot.entity)
        else {
            continue;
        };
        let Ok(existing) = columns.get_mut(entity) else {
            continue;
        };
        let Ok(config) = dim_configs.get(dimension) else {
            continue;
        };
        if let Some((mut surface, mut solid, mut motion, mut no_leaves)) = existing {
            surface.0.raise_to(&built.surface.0);
            solid.0.raise_to(&built.solid.0);
            motion.0.raise_to(&built.motion.0);
            no_leaves.0.raise_to(&built.no_leaves.0);
        } else {
            let Some(layout) = config.layout() else {
                tracing::error!(
                    height = config.height,
                    "the dimension type gives no column extent"
                );
                continue;
            };
            let mut set = ColumnHeightmapSet::new(layout);
            set.raise_to(&built);
            commands.entity(entity).insert(set);
        }
    }
}

pub fn update_column_heightmaps(
    mut placed: MessageReader<BlockPlaced>,
    predicates: Res<BlockHeightmapPredicates>,
    sections: Query<&InDimension>,
    indices: Query<(&ColumnIndex, &SectionIndex)>,
    mut columns: Query<(
        &mut SurfaceHeightmap,
        &mut SolidHeightmap,
        &mut MotionHeightmap,
        &mut NoLeavesHeightmap,
    )>,
) {
    for edit in placed.read() {
        let Ok(&InDimension(dimension)) = sections.get(edit.chunk) else {
            continue;
        };
        let col = ColumnPos::from(edit.block_pos);
        let Ok((column_index, section_index)) = indices.get(dimension) else {
            continue;
        };
        let Some(entity) = column_index.get(&col).map(|slot| slot.entity) else {
            continue;
        };
        let Ok((mut surface, mut solid, mut motion, mut no_leaves)) = columns.get_mut(entity)
        else {
            continue;
        };
        let x = (edit.block_pos.x & SectionPos::MASK as i32) as usize;
        let z = (edit.block_pos.z & SectionPos::MASK as i32) as usize;
        let y = edit.block_pos.y;
        let kinds = predicates.0.get(edit.new_state.into());
        let read = |at: i32| block_at(section_index, col, x, at, z);

        apply_write(
            &mut surface.0,
            &mut solid.0,
            &mut motion.0,
            &mut no_leaves.0,
            x,
            z,
            y,
            kinds,
            &predicates.0,
            &read,
        );
    }
}

fn block_at(index: &SectionIndex, col: ColumnPos, x: usize, y: i32, z: usize) -> VoxelId {
    let section = SectionPos::new(col.x, y >> SectionPos::BITS, col.z);
    index
        .blocks(section)
        .and_then(|blocks| blocks.get_cell(x, (y & SectionPos::MASK as i32) as usize, z))
        .map_or_else(VoxelId::default, Into::into)
}
