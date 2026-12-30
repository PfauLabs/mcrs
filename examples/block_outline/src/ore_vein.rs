use bevy::color::Srgba;
use bevy::math::Vec3;
use bevy::prelude::*;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_terrain::block_outline::{TargetOutline, TargetOutlineSystems};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_render::block_outline::{
    Outline, OutlineStyle, OutlineSurface, Stroke, StrokeWidth,
};
use mcrs_minecraft_voxel_shape::Aabb;
use mcrs_voxel::{BlockPos, BlockStateId};

const VEIN_LIMIT: usize = 64;

const AIMED: Stroke = Stroke {
    color: Srgba::WHITE,
    width: StrokeWidth::Scaled(4.0),
};

const VEIN: Stroke = Stroke {
    color: Srgba::new(1.0, 0.75, 0.1, 1.0),
    width: StrokeWidth::Pixels(3.0),
};

#[derive(Component)]
struct VeinOutline;

pub(crate) struct OreVeinOutlinePlugin;

impl Plugin for OreVeinOutlinePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, restyle_target).add_systems(
            PostUpdate,
            // A block of the vein that the player does not aim at can change too.
            outline_vein
                .run_if(
                    any_match_filter::<Changed<TargetOutline>>
                        .or_else(resource_exists_and_changed::<ColumnStore>),
                )
                .after(TargetOutlineSystems),
        );
        app.world_mut().spawn((
            VeinOutline,
            Outline::EMPTY,
            OutlineStyle {
                normal: VEIN,
                ..OutlineStyle::default()
            },
        ));
    }
}

// Only the normal look changes, so the high-contrast option keeps its own strokes.
fn restyle_target(mut style: Single<&mut OutlineStyle, With<TargetOutline>>) {
    style.normal = AIMED;
}

fn outline_vein(
    target: Single<&TargetOutline>,
    mut vein: Single<&mut Outline, With<VeinOutline>>,
    blocks: Option<Res<Blocks>>,
    store: Option<Res<ColumnStore>>,
) {
    let next = match (target.0, blocks, store) {
        (Some((origin, state)), Some(blocks), Some(store)) if is_ore(&blocks, state) => {
            let block = blocks.0.block_index(state);
            let boxes: Vec<Aabb> = connected(origin, |pos| {
                blocks.0.block_index(store.block_or_air(pos)) == block
            })
            .into_iter()
            .map(|pos| unit_box(origin, pos))
            .collect();
            Outline::from_boxes(origin, &boxes, OutlineSurface::Solid)
        }
        _ => Outline::EMPTY,
    };
    vein.set_if_neq(next);
}

// No tag holds all ores: the tags for each metal and gem miss nether quartz ore.
fn is_ore(blocks: &Blocks, state: BlockStateId) -> bool {
    blocks
        .0
        .block_index(state)
        .and_then(|block| blocks.0.entry(block))
        .is_some_and(|entry| entry.identifier.path().ends_with("_ore"))
}

fn connected(origin: BlockPos, same: impl Fn(BlockPos) -> bool) -> Vec<BlockPos> {
    let mut found = vec![origin];
    let mut visited = 0;
    while let Some(&from) = found.get(visited) {
        visited += 1;
        for direction in Direction::ALL {
            let next = from + direction.normal();
            if found.len() < VEIN_LIMIT && !found.contains(&next) && same(next) {
                found.push(next);
            }
        }
    }
    found
}

fn unit_box(origin: BlockPos, pos: BlockPos) -> Aabb {
    let min = (pos - origin).as_vec3();
    Aabb {
        min,
        max: min + Vec3::ONE,
    }
}
