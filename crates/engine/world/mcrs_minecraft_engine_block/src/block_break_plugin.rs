use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_tick::TickSet;

use crate::advance_digs::{advance_digs, any_digger};
use crate::block_break::break_requested_block;
use crate::block_simulation::DimensionBlockRules;
use crate::break_session::BreakSession;
use crate::diggers::Diggers;

#[derive(Debug, Default)]
pub struct BlockBreakPlugin;

impl Plugin for BlockBreakPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(BlockBreakDimensionPlugin);
    }

    fn finish(&self, app: &mut App) {
        DimensionBlockRules::require(app, "BlockBreakPlugin");
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BlockBreakDimensionPlugin;

impl Plugin for BlockBreakDimensionPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(break_requested_block);
        app.init_resource::<Diggers>();
        if let Err(error) = app.try_register_required_components::<Player, BreakSession>() {
            tracing::error!("a player does not require its dig session: {error}");
        }
        app.add_systems(
            FixedUpdate,
            advance_digs
                .run_if(any_digger)
                .in_set(TickSet::ClientInput)
                .before_ignore_deferred(DamageSet::PacketCollect),
        );
    }
}
