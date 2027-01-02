use bevy::prelude::*;
use mcrs_minecraft_client_connection::ConnectionEnded;
use mcrs_minecraft_client_session::{SessionSet, session_boundary};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_registries::WorldClockSystems;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundTickingState, ClientboundTickingStep,
};
use mcrs_minecraft_server_ticking::{
    ServerTicking, WorldTickDecision, WorldTicks, WorldTicksPlugin,
};

pub(crate) fn add_systems(app: &mut App) {
    if !app.is_plugin_added::<WorldTicksPlugin>() {
        app.add_plugins(WorldTicksPlugin);
    }
    app.init_resource::<ServerTicking>()
        .add_message::<ConnectionEnded>()
        .configure_sets(FixedUpdate, WorldClockSystems.in_set(WorldTicks))
        .add_systems(
            FixedUpdate,
            decide_world_tick
                .in_set(WorldTickDecision)
                .run_if(decision_pending),
        )
        .add_systems(
            Update,
            reset_server_ticking
                .in_set(SessionSet::Clear)
                .run_if(session_boundary),
        )
        .add_observer(on_ticking_state)
        .add_observer(on_ticking_step);
}

fn decision_pending(ticking: Res<ServerTicking>) -> bool {
    ticking.frozen || ticking.steps > 0 || !ticking.runs()
}

fn decide_world_tick(mut ticking: ResMut<ServerTicking>) {
    let mut decided = *ticking;
    decided.decide();
    ticking.set_if_neq(decided);
}

fn reset_server_ticking(mut ticking: ResMut<ServerTicking>) {
    ticking.set_if_neq(ServerTicking::default());
}

fn on_ticking_state(
    event: On<Received<ClientboundTickingState>>,
    mut ticking: ResMut<ServerTicking>,
) {
    if let Some(packet) = event.packet()
        && (ticking.tick_rate != packet.tick_rate || ticking.frozen != packet.frozen)
    {
        ticking.tick_rate = packet.tick_rate;
        ticking.frozen = packet.frozen;
    }
}

fn on_ticking_step(event: On<Received<ClientboundTickingStep>>, ticking: ResMut<ServerTicking>) {
    if let Some(packet) = event.packet() {
        ticking
            .map_unchanged(|ticking| &mut ticking.steps)
            .set_if_neq(u64::try_from(packet.steps.0).unwrap_or(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldTimePlugin;
    use mcrs_minecraft_client_session_fixtures::{clock_time, receive};
    use mcrs_minecraft_engine_registries::WorldClockPlugin;
    use mcrs_minecraft_environment::WorldClocks;
    use mcrs_minecraft_environment_key::registry_keys::WorldClock;
    use mcrs_minecraft_resource_id::Id;

    fn ticking_state(app: &mut App, connection: Entity, frozen: bool) {
        receive(
            app,
            connection,
            &ClientboundTickingState {
                tick_rate: 20.0,
                frozen,
            },
        )
        .unwrap();
    }

    #[test]
    fn a_frozen_world_stops_world_clocks_and_a_step_runs_them() {
        let mut app = App::new();
        app.add_plugins((WorldClockPlugin, WorldTimePlugin));
        app.world_mut().resource_mut::<WorldClocks>().reconcile(1);
        let connection = app.world_mut().spawn_empty().id();
        let clock = Id::<WorldClock>::checked(0, 1).unwrap();
        let tick = |app: &mut App| app.world_mut().run_schedule(FixedUpdate);
        let total_ticks = |app: &App| clock_time(app, clock).unwrap().total_ticks;

        tick(&mut app);
        assert_eq!(total_ticks(&app), 1);

        ticking_state(&mut app, connection, true);
        for _ in 0..5 {
            tick(&mut app);
        }
        assert_eq!(total_ticks(&app), 1);

        receive(
            &mut app,
            connection,
            &ClientboundTickingStep {
                steps: mcrs_minecraft_wire::VarInt(2),
            },
        )
        .unwrap();
        for _ in 0..4 {
            tick(&mut app);
        }
        assert_eq!(total_ticks(&app), 3);
        assert!(!app.world().resource::<ServerTicking>().runs());

        ticking_state(&mut app, connection, false);
        tick(&mut app);
        assert_eq!(total_ticks(&app), 4);
    }
}
