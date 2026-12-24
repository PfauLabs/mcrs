use bevy_ecs::entity::Entity;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::{EntityWorldMut, World};
use mcrs_minecraft_engine_bus::{PacketPayload, to};
use mcrs_minecraft_engine_session::{PlayerSession, Session, SessionPlacement};
use mcrs_minecraft_protocol::ConnectionState;
use tracing::warn;

use crate::session::HostAnchorRef;

pub trait ConnectionCommandsExt {
    fn send_packet(&mut self, packet: PacketPayload) -> &mut Self;
}

impl ConnectionCommandsExt for EntityCommands<'_> {
    fn send_packet(&mut self, packet: PacketPayload) -> &mut Self {
        self.queue_silenced(move |connection: EntityWorldMut| {
            let entity = connection.id();
            if !send_to_connection(connection.into_world_mut(), entity, packet) {
                warn!("a packet for {entity} is dropped: its player is not in the game");
            }
        })
    }
}

#[must_use]
pub fn send_to_connection(world: &mut World, connection: Entity, packet: PacketPayload) -> bool {
    let Some(session) = session_in_game(world, connection) else {
        return false;
    };
    world.write_message(to(session, packet)).is_some()
}

fn session_in_game(world: &World, connection: Entity) -> Option<PlayerSession> {
    if world.get::<ConnectionState>(connection) != Some(&ConnectionState::Game) {
        return None;
    }
    let &HostAnchorRef(anchor) = world.get(connection)?;
    world.get::<SessionPlacement>(anchor)?.place().attached()?;
    world.get::<Session>(anchor).map(|session| session.0)
}
