use bevy_ecs::entity::Entity;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::{EntityWorldMut, World};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_session::{Session, SessionPlacement};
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
    let Some((session, epoch)) = session_in_game(world, connection) else {
        return false;
    };
    let packet = OutboundPlayerPacket {
        target: PacketTarget::SinglePlayer(session.0),
        data: packet,
        session: session.0,
        epoch,
    };
    world.write_message(packet).is_some()
}

fn session_in_game(world: &World, connection: Entity) -> Option<(Session, u32)> {
    if world.get::<ConnectionState>(connection) != Some(&ConnectionState::Game) {
        return None;
    }
    let &HostAnchorRef(anchor) = world.get(connection)?;
    let placement = world.get::<SessionPlacement>(anchor)?;
    placement.place().attached()?;
    Some((*world.get::<Session>(anchor)?, placement.epoch()))
}
