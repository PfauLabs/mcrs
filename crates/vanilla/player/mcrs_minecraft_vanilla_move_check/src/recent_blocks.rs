use std::collections::VecDeque;

use bevy_ecs::message::MessageReader;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Res, ResMut};
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_voxel::{BlockPos, BoundingBox};
use rustc_hash::FxHashMap;

use crate::near_zone::blocks_of;

const KEPT_GAME_TICKS: i64 = 40;

#[derive(Resource, Debug, Default)]
pub(crate) struct RecentBlocks {
    changed_at: FxHashMap<BlockPos, i64>,
    order: VecDeque<(i64, BlockPos)>,
}

impl RecentBlocks {
    pub(crate) fn any(recent: Res<Self>) -> bool {
        !recent.order.is_empty()
    }

    pub(crate) fn note(&mut self, at: BlockPos, now: GameTime) {
        if self.changed_at.insert(at, now.0) != Some(now.0) {
            self.order.push_back((now.0, at));
        }
    }

    pub(crate) fn touch(&self, zone: BoundingBox) -> bool {
        !self.changed_at.is_empty() && blocks_of(zone).any(|at| self.changed_at.contains_key(&at))
    }

    fn forget_before(&mut self, oldest: i64) {
        while let Some((time, at)) = self.order.pop_front_if(|(time, _)| *time < oldest) {
            if self.changed_at.get(&at) == Some(&time) {
                self.changed_at.remove(&at);
            }
        }
    }
}

pub(crate) fn note_block_changes(
    mut placed: MessageReader<BlockPlaced>,
    mut recent: ResMut<RecentBlocks>,
    now: Res<GameTime>,
) {
    for change in placed.read() {
        recent.note(change.block_pos, *now);
    }
}

pub(crate) fn forget_old_blocks(mut recent: ResMut<RecentBlocks>, now: Res<GameTime>) {
    recent.forget_before(now.0.saturating_sub(KEPT_GAME_TICKS));
}
