use bevy_app::{App, FixedPostUpdate, Plugin};
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_engine_block_update::VoxelUpdateSet;
use mcrs_minecraft_engine_bus::BlockActionAck;

use crate::block_break::{BlockActionRequest, handle_player_action, send_acks};
use crate::use_item_on_request::{UseItemOnRequest, handle_use_item_on};

pub struct BlockRequestPlugin;

impl Plugin for BlockRequestPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<BlockActionRequest>();
        app.add_message::<UseItemOnRequest>();
        app.add_message::<BlockActionAck>();
        app.add_observer(handle_player_action);
        app.add_observer(handle_use_item_on);
        app.add_systems(
            FixedPostUpdate,
            send_acks
                .after(VoxelUpdateSet::NetworkSync)
                .run_if(on_message::<BlockActionRequest>.or_eager(on_message::<UseItemOnRequest>)),
        );
    }
}
