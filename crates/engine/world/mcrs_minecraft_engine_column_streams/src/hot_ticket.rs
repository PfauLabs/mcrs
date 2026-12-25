use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Changed, Commands, Entity, MessageWriter, Or, Query, Res, With, Without};
use mcrs_minecraft_engine_column_lifecycle::{ColumnTicket, HotTicket, SimulationDistance};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_session::{Owner, PlayerViewDistance};
use mcrs_voxel::ColumnPos;

pub(crate) fn hot_tickets_stale(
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

pub(crate) fn track_hot_tickets(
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
