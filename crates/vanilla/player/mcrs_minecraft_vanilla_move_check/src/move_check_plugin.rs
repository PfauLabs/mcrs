use bevy_app::{App, FixedPostUpdate, FixedUpdate, Plugin};
use bevy_ecs::schedule::common_conditions::{any_with_component, on_message, resource_exists};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_state::PlayerMotionSet;
use mcrs_minecraft_engine_tick::TickSet;

use crate::check_movement::{check_movement, end_run_of_leaver, note_teleports, note_velocity};
use crate::mismatch_log::log_mismatch;
use crate::move_check::MoveCheck;
use crate::move_inbox::{MoveInbox, add_packet_observers};
use crate::recent_blocks::{RecentBlocks, forget_old_blocks, note_block_changes};

#[derive(Debug)]
pub struct MoveCheckPlugin;

impl Plugin for MoveCheckPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(MoveCheckDimensionPlugin);
    }
}

#[derive(Clone)]
pub(crate) struct MoveCheckDimensionPlugin;

impl Plugin for MoveCheckDimensionPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<Player, MoveCheck>() {
            tracing::error!("a player has no movement check: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, MoveInbox>() {
            tracing::error!("a player has no record of its client ticks: {error}");
        }
        app.init_resource::<RecentBlocks>();
        add_packet_observers(app);
        app.add_observer(note_velocity)
            .add_observer(end_run_of_leaver)
            .add_observer(log_mismatch);
        app.add_systems(
            FixedUpdate,
            (
                note_block_changes.run_if(on_message::<BlockPlaced>),
                forget_old_blocks.run_if(RecentBlocks::any),
                check_movement.run_if(
                    resource_exists::<Baked<Tables>>.and_then(any_with_component::<MoveCheck>),
                ),
            )
                .chain()
                .in_set(TickSet::Simulate),
        );
        app.add_systems(
            FixedPostUpdate,
            note_teleports.after(PlayerMotionSet::Teleport),
        );
    }
}
