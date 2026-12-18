use bevy::prelude::*;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_registries::WorldClockSystems;
use mcrs_minecraft_environment::{AdvanceTime, WorldClocks};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetTime;
use mcrs_minecraft_resource_id::Id;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClientGameTime(pub Option<i64>);

pub(crate) fn add_systems(app: &mut App) {
    app.init_resource::<ClientGameTime>()
        .add_systems(
            FixedUpdate,
            count_game_tick
                .in_set(WorldClockSystems)
                .run_if(game_time_known),
        )
        .add_observer(on_set_time);
}

pub(crate) fn reset_game_time(mut time: ResMut<ClientGameTime>) {
    time.set_if_neq(ClientGameTime::default());
}

fn game_time_known(time: Res<ClientGameTime>) -> bool {
    time.0.is_some()
}

fn count_game_tick(mut time: ResMut<ClientGameTime>) {
    if let Some(game_time) = time.0.as_mut() {
        *game_time = game_time.saturating_add(1);
    }
}

fn on_set_time(
    event: On<Received<ClientboundSetTime>>,
    mut time: ResMut<ClientGameTime>,
    mut clocks: ResMut<WorldClocks>,
    advance_time: Option<ResMut<AdvanceTime>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let elapsed = time
        .0
        .map_or(0, |last| packet.game_time.saturating_sub(last));
    time.set_if_neq(ClientGameTime(Some(packet.game_time)));
    for (_, state) in clocks.iter_mut() {
        state.advance_by_game_ticks(elapsed);
    }
    let count = clocks.len();
    for update in &packet.clocks {
        let Some(id) = u16::try_from(update.clock.0)
            .ok()
            .and_then(|number| Id::checked(number, count))
        else {
            continue;
        };
        if let Some(state) = clocks.get_mut(id) {
            state.total_ticks = update.total_ticks.0;
            state.partial_tick = update.partial_tick;
            state.rate = update.rate;
        }
    }
    if !packet.clocks.is_empty()
        && let Some(mut advance_time) = advance_time
    {
        let advancing = if clocks.is_empty() {
            packet.clocks.iter().any(|update| update.rate > 0.0)
        } else {
            clocks.iter().any(|(_, state)| state.rate > 0.0)
        };
        advance_time.set_if_neq(AdvanceTime(advancing));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_engine_packet_events::PacketDispatcher;
    use mcrs_minecraft_protocol::{Encode, Packet, VarInt, VarLong};
    use mcrs_minecraft_protocol_clientbound::clientbound::ClockUpdate;

    fn send_time(app: &mut App, entity: Entity, packet: ClientboundSetTime) {
        let mut data = Vec::new();
        packet.encode(&mut data).unwrap();
        let trigger = PacketDispatcher::clientbound()
            .with_play(crate::GAME_CLIENTBOUND)
            .dispatch(ClientboundSetTime::STATE, ClientboundSetTime::ID, &data)
            .unwrap()
            .unwrap();
        trigger.raise(app.world_mut().commands(), entity, data.into());
        app.world_mut().flush();
    }

    #[test]
    fn set_time_updates_advance_time_from_clock_rate() {
        let mut app = App::new();
        let mut clocks = WorldClocks::default();
        clocks.reconcile(1);
        app.insert_resource(clocks)
            .insert_resource(AdvanceTime(true));
        add_systems(&mut app);
        let connection = app.world_mut().spawn_empty().id();

        send_time(
            &mut app,
            connection,
            ClientboundSetTime {
                game_time: 100,
                clocks: vec![ClockUpdate {
                    clock: VarInt(0),
                    total_ticks: VarLong(6000),
                    partial_tick: 0.0,
                    rate: 0.0,
                }],
            },
        );
        assert_eq!(*app.world().resource::<AdvanceTime>(), AdvanceTime(false));

        send_time(
            &mut app,
            connection,
            ClientboundSetTime {
                game_time: 120,
                clocks: vec![ClockUpdate {
                    clock: VarInt(0),
                    total_ticks: VarLong(6000),
                    partial_tick: 0.0,
                    rate: 1.0,
                }],
            },
        );
        assert_eq!(*app.world().resource::<AdvanceTime>(), AdvanceTime(true));
    }
}
