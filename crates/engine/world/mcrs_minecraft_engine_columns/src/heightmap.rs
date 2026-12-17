use bevy_app::{App, Last, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::{ColumnHeights, VoxelId};
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_section::{ColumnIndex, SectionIndex};
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, HeightmapPredicates, MotionHeightmap, NoLeavesHeightmap, SolidHeightmap,
    SurfaceHeightmap, apply_write, heightmap_predicates,
};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{ColumnPos, SectionPos};
use rustc_hash::FxHashMap;

#[derive(Resource, Clone)]
pub struct BlockHeightmapPredicates(pub HeightmapPredicates);

pub struct HeightmapPredicatesPlugin;

impl Plugin for HeightmapPredicatesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            rebuild_heightmap_predicates.run_if(resource_exists_and_changed::<CurrentRegistries>),
        );
    }
}

fn rebuild_heightmap_predicates(
    mut commands: Commands,
    blocks: Res<Blocks>,
    registries: Res<CurrentRegistries>,
) {
    let Some(tags) = registries.tags::<Block>() else {
        tracing::error!(
            "the registries declare no block registry with its tags; the heightmap predicates stay as they were"
        );
        return;
    };
    commands.insert_resource(BlockHeightmapPredicates(heightmap_predicates(
        &blocks, &tags,
    )));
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
            merge_max(&mut surface.0, &built.surface.0);
            merge_max(&mut solid.0, &built.solid.0);
            merge_max(&mut motion.0, &built.motion.0);
            merge_max(&mut no_leaves.0, &built.no_leaves.0);
        } else {
            let Some(layout) =
                ColumnLayout::new(config.min_y >> SectionPos::BITS, config.section_count)
            else {
                tracing::error!(
                    height = config.height,
                    "the dimension type gives no column extent"
                );
                continue;
            };
            let mut set = ColumnHeightmapSet::new(layout);
            merge_max(&mut set.surface.0, &built.surface.0);
            merge_max(&mut set.solid.0, &built.solid.0);
            merge_max(&mut set.motion.0, &built.motion.0);
            merge_max(&mut set.no_leaves.0, &built.no_leaves.0);
            commands.entity(entity).insert(set);
        }
    }
}

fn merge_max(into: &mut ColumnHeights, from: &ColumnHeights) {
    for z in 0..SectionPos::SIZE {
        for x in 0..SectionPos::SIZE {
            let candidate = from.get(x, z);
            if candidate == from.min_y() {
                continue;
            }
            let candidate = candidate.clamp(into.min_y(), into.max_y());
            if candidate > into.get(x, z) {
                into.set(x, z, candidate);
            }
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
