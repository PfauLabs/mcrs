use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Changed, Commands, Entity, MessageWriter, Or, Query, Res, With, Without};
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnLoading, ColumnTicket, ColumnTicketSet, HotTicket, PlayerSimulationPlugin,
    SimulationDistance,
};
use mcrs_minecraft_engine_columns::ColumnStreamSet;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_section::ColumnLifecycleSet;
use mcrs_minecraft_engine_session::{Owner, PlayerViewDistance};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_motion_state::Transform;
use mcrs_voxel::ColumnPos;

#[derive(Debug, Default)]
pub struct LiveColumnsPlugin;

impl Plugin for LiveColumnsPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(LiveColumnsDimensionPlugin);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct LiveColumnsDimensionPlugin;

impl Plugin for LiveColumnsDimensionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PlayerSimulationPlugin);
        app.add_systems(
            FixedUpdate,
            track_hot_tickets
                .run_if(any_with_component::<ColumnLoading>.and_then(hot_tickets_stale))
                .in_set(TickSet::Project)
                .after(ColumnLifecycleSet)
                .before(ColumnTicketSet)
                .before(ColumnStreamSet),
        );
    }
}

fn hot_tickets_stale(
    distance: Res<SimulationDistance>,
    players: Query<
        (),
        (
            With<Player>,
            Or<(
                Changed<Transform>,
                Changed<PlayerViewDistance>,
                Changed<Owner>,
                Changed<HotTicket>,
                Without<HotTicket>,
            )>,
        ),
    >,
) -> bool {
    distance.is_changed() || !players.is_empty()
}

fn track_hot_tickets(
    distance: Res<SimulationDistance>,
    mut players: Query<
        (
            Entity,
            &Transform,
            Option<&PlayerViewDistance>,
            Option<&mut HotTicket>,
        ),
        (With<Player>, With<Owner>),
    >,
    mut tickets: MessageWriter<ColumnTicket>,
    mut commands: Commands,
) {
    let simulated = i32::from(distance.horizontal).saturating_add(1);
    for (player, transform, view, held) in &mut players {
        let viewed = view.map_or(simulated, |view| {
            i32::from(view.distance()).saturating_add(1)
        });
        let wanted = HotTicket::new(
            ColumnPos::from(transform.translation),
            simulated.min(viewed),
        );
        let Some(mut held) = held else {
            commands.entity(player).try_insert(wanted);
            continue;
        };
        if *held != wanted {
            held.move_to(wanted, &mut tickets);
        }
    }
}
