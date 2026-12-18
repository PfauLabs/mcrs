use bevy::asset::{AssetPath, LoadState};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_resource::ExtractResource;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_resource_set::vanilla_source;
use mcrs_minecraft_voxel_shape::Aabb;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::geometry::should_show_outline;

pub const DESTROY_STAGE_COUNT: usize = 10;

pub const DESTROY_STAGE_PATHS: [&str; DESTROY_STAGE_COUNT] = [
    "minecraft/textures/block/destroy_stage_0.png",
    "minecraft/textures/block/destroy_stage_1.png",
    "minecraft/textures/block/destroy_stage_2.png",
    "minecraft/textures/block/destroy_stage_3.png",
    "minecraft/textures/block/destroy_stage_4.png",
    "minecraft/textures/block/destroy_stage_5.png",
    "minecraft/textures/block/destroy_stage_6.png",
    "minecraft/textures/block/destroy_stage_7.png",
    "minecraft/textures/block/destroy_stage_8.png",
    "minecraft/textures/block/destroy_stage_9.png",
];

#[derive(Clone, Debug, PartialEq)]
pub struct SelectionTarget {
    pub pos: BlockPos,
    pub boxes: Vec<Aabb>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CrackOverlay {
    pub pos: BlockPos,
    pub stage: u8,
    pub boxes: Vec<Aabb>,
}

#[derive(Resource, Clone, Default, PartialEq, ExtractResource)]
#[extract_app(RenderApp)]
pub struct BlockOverlay {
    pub selection: Option<SelectionTarget>,
    pub cracks: Vec<CrackOverlay>,
    pub destroy_stages: [Option<Handle<Image>>; DESTROY_STAGE_COUNT],
    pub revision: u64,
}

impl BlockOverlay {
    pub fn set_selection(
        &mut self,
        pos: Option<BlockPos>,
        boxes: &[Aabb],
        mode: GameMode,
        hud_hidden: bool,
    ) {
        let next = pos
            .filter(|_| should_show_outline(mode, hud_hidden) && !boxes.is_empty())
            .map(|pos| SelectionTarget {
                pos,
                boxes: boxes.to_vec(),
            });
        if self.selection != next {
            self.selection = next;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn set_selection_state(
        &mut self,
        pos: Option<BlockPos>,
        state: Option<BlockStateId>,
        blocks: &BlockDefinitions,
        mode: GameMode,
        hud_hidden: bool,
    ) {
        let boxes = state.map_or(&[][..], |state| {
            blocks.shape(blocks.state(state).selection_shape)
        });
        self.set_selection(pos, boxes, mode, hud_hidden);
    }

    pub fn set_cracks<'a>(
        &mut self,
        entries: impl IntoIterator<Item = (BlockPos, u8, &'a [Aabb])>,
    ) {
        let next: Vec<CrackOverlay> = entries
            .into_iter()
            .filter(|(_, stage, boxes)| {
                usize::from(*stage) < DESTROY_STAGE_COUNT && !boxes.is_empty()
            })
            .map(|(pos, stage, boxes)| CrackOverlay {
                pos,
                stage,
                boxes: boxes.to_vec(),
            })
            .collect();
        if self.cracks != next {
            self.cracks = next;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn set_crack_states(
        &mut self,
        entries: impl IntoIterator<Item = (BlockPos, u8, BlockStateId)>,
        blocks: &BlockDefinitions,
    ) {
        self.set_cracks(entries.into_iter().map(|(pos, stage, state)| {
            let boxes = blocks.shape(blocks.state(state).selection_shape);
            (pos, stage, boxes)
        }));
    }
}

pub fn load_destroy_stages(mut overlay: ResMut<BlockOverlay>, asset_server: Res<AssetServer>) {
    let mut changed = false;
    for (slot, path) in overlay
        .destroy_stages
        .iter_mut()
        .zip(DESTROY_STAGE_PATHS.iter())
    {
        let asset_path = AssetPath::from(*path).with_source(vanilla_source::SOURCE);
        let ready = slot.as_ref().is_some_and(|existing| {
            existing.path() == Some(&asset_path)
                && matches!(
                    asset_server.load_state(existing.id()),
                    LoadState::Loaded | LoadState::Loading
                )
        });
        if !ready {
            *slot = Some(asset_server.load(asset_path));
            changed = true;
        }
    }
    if changed {
        overlay.revision = overlay.revision.wrapping_add(1);
    }
}
