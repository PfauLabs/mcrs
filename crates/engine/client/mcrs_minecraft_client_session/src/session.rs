use bevy::prelude::*;
use mcrs_minecraft_client_connection::ConnectionEnded;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundGameEvent;
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = SessionEntities)]
pub struct InSession(pub Entity);

#[derive(Component, Debug)]
#[relationship_target(relationship = InSession, linked_spawn)]
pub struct SessionEntities(Vec<Entity>);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LevelChunksLoad {
    #[default]
    Awaited,
    Started,
}

pub fn session_boundary(
    connections: Query<&ConnectionState, Changed<ConnectionState>>,
    mut ended: MessageReader<ConnectionEnded>,
) -> bool {
    let session_ended = !ended.is_empty();
    ended.clear();
    session_ended || entered_configuration(connections)
}

pub fn entered_configuration(
    connections: Query<&ConnectionState, Changed<ConnectionState>>,
) -> bool {
    connections
        .iter()
        .any(|state| *state == ConnectionState::Configuration)
}

pub(crate) fn add_observers(app: &mut App) {
    app.add_observer(on_level_chunks_load_start);
}

fn on_level_chunks_load_start(
    event: On<Received<ClientboundGameEvent>>,
    mut loads: Query<&mut LevelChunksLoad>,
) {
    if let Some(packet) = event.packet()
        && matches!(packet.game_event, GameEventKind::LevelChunksLoadStart)
        && let Ok(mut load) = loads.get_mut(event.entity)
    {
        load.set_if_neq(LevelChunksLoad::Started);
    }
}
