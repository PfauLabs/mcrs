use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::IntoScheduleConfigs;
use bevy_ecs::schedule::SingleThreadedExecutor;
use mcrs_minecraft_engine_column_lifecycle::TicketPlugin;
use mcrs_minecraft_engine_section::ColumnPlugin;
use mcrs_minecraft_engine_tick::{
    CommandSettle, GameTickSystems, SettleSet, TickSet, game_tick_runs,
};

use crate::section_membership_plugin::SectionMembershipPlugin;

pub struct DimensionPlugin;

impl Plugin for DimensionPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            FixedUpdate,
            (
                TickSet::DomainInput,
                TickSet::ClientInput,
                TickSet::Decide,
                TickSet::Simulate,
                TickSet::WorldWrite,
                TickSet::Project,
                TickSet::Output,
            )
                .chain(),
        );
        app.configure_sets(FixedUpdate, GameTickSystems.run_if(game_tick_runs));
        app.init_schedule(CommandSettle);
        app.edit_schedule(CommandSettle, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
        app.configure_sets(
            CommandSettle,
            (
                SettleSet::Hits,
                SettleSet::Report,
                SettleSet::Player,
                SettleSet::Effects,
            )
                .chain(),
        );
        app.add_plugins(TicketPlugin);
        app.add_plugins(ColumnPlugin);
        app.add_plugins(SectionMembershipPlugin);
    }
}
