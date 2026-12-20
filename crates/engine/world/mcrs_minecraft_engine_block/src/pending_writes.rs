use crate::block_simulation::BlockSimulationSet;
use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::not;
use bevy_ecs::system::{Res, ResMut, SystemParam};
use mcrs_minecraft_engine_block_update::BlockSetRequest;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_volume::{BlockVolume, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId};
use rustc_hash::FxHashMap;

#[derive(Resource, Default)]
pub(crate) struct PendingWrites(FxHashMap<BlockPos, BlockStateId>);

impl PendingWrites {
    fn block(&self, view: &DimensionView<'_>, pos: BlockPos) -> Result<BlockStateId, Unavailable> {
        match self.0.get(&pos) {
            Some(&state) => Ok(state),
            None => view.block(pos),
        }
    }
}

pub(crate) struct PendingWritesPlugin;

impl Plugin for PendingWritesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingWrites>();
        app.add_systems(
            FixedUpdate,
            clear_pending_writes
                .run_if(not(pending_writes_empty))
                .in_set(TickSet::WorldWrite)
                .after(BlockSimulationSet),
        );
    }
}

#[derive(SystemParam)]
pub struct BlockWrites<'w> {
    pending: ResMut<'w, PendingWrites>,
    requests: MessageWriter<'w, BlockSetRequest>,
}

impl BlockWrites<'_> {
    pub fn write(&mut self, request: BlockSetRequest) {
        self.pending.0.insert(request.pos, request.new_state);
        self.requests.write(request);
    }

    pub fn block(
        &self,
        view: &DimensionView<'_>,
        pos: BlockPos,
    ) -> Result<BlockStateId, Unavailable> {
        self.pending.block(view, pos)
    }

    pub fn is_pending(&self, pos: BlockPos) -> bool {
        self.pending.0.contains_key(&pos)
    }
}

#[derive(SystemParam)]
pub struct PendingBlocks<'w> {
    pending: Res<'w, PendingWrites>,
}

impl PendingBlocks<'_> {
    pub fn block(
        &self,
        view: &DimensionView<'_>,
        pos: BlockPos,
    ) -> Result<BlockStateId, Unavailable> {
        self.pending.block(view, pos)
    }

    pub fn is_pending(&self, pos: BlockPos) -> bool {
        self.pending.0.contains_key(&pos)
    }
}

pub(crate) fn pending_writes_empty(pending: Res<PendingWrites>) -> bool {
    pending.0.is_empty()
}

pub(crate) fn clear_pending_writes(mut pending: ResMut<PendingWrites>) {
    pending.0.clear();
}
