use crate::advance_digs::{advance_digs, any_digger};
use crate::block_break::{
    BlockActionRequest, BlockBreakSet, break_blocks, handle_player_action, send_acks,
};
use crate::break_session::BreakSession;
use crate::diggers::Diggers;
use crate::pending_writes::PendingWritesPlugin;
use crate::use_item_on_request::{UseItemOnRequest, handle_use_item_on};
use bevy_app::{App, FixedPostUpdate, FixedUpdate, Plugin};
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_engine_block_update::{BlockBroken, VoxelUpdateSet};
use mcrs_minecraft_engine_bus::BlockActionAck;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_state::PlayerMotionSet;
use mcrs_minecraft_engine_tick::TickSet;

pub struct BlockBreakPlugin;

impl Plugin for BlockBreakPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<PendingWritesPlugin>() {
            app.add_plugins(PendingWritesPlugin);
        }
        app.add_message::<BlockActionRequest>();
        app.add_message::<UseItemOnRequest>();
        app.add_message::<BlockActionAck>();
        app.add_message::<BlockBroken>();
        app.add_observer(handle_player_action);
        app.add_observer(handle_use_item_on);
        app.init_resource::<Diggers>();
        if let Err(error) = app.try_register_required_components::<Player, BreakSession>() {
            tracing::error!("a player does not require its dig session: {error}");
        }
        app.add_systems(
            FixedUpdate,
            (
                break_blocks
                    .after(PlayerMotionSet::Movement)
                    .run_if(on_message::<BlockActionRequest>),
                advance_digs.run_if(any_digger),
            )
                .chain()
                .in_set(TickSet::ClientInput)
                .in_set(BlockBreakSet),
        );
        app.add_systems(
            FixedPostUpdate,
            send_acks
                .after(VoxelUpdateSet::NetworkSync)
                .run_if(on_message::<BlockActionRequest>.or_eager(on_message::<UseItemOnRequest>)),
        );
    }
}
