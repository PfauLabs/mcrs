use bevy_ecs::message::Messages;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_session::{PlayerSession, SessionAnchors, SessionPlacement};
use mcrs_minecraft_text::Text;

use mcrs_minecraft_engine_bridge::SessionConnection;
use mcrs_minecraft_engine_bus::{
    DisconnectCause, OutboundPlayerPacket, PacketPayload, PacketTarget,
};

pub(crate) fn deliver_all(world: &mut World, mut packets: Vec<OutboundPlayerPacket>) {
    if packets.iter().any(closes_connection) {
        let closes;
        (closes, packets) = packets.into_iter().partition(closes_connection);
        for close in closes {
            if let (
                PacketTarget::SinglePlayer(session),
                PacketPayload::Disconnect { cause, reason },
            ) = (close.target, close.data)
            {
                disconnect(world, session, cause, reason);
            }
        }
    }
    let mut last: Option<(PlayerSession, Option<u32>)> = None;
    for packet in &mut packets {
        let PacketTarget::SinglePlayer(target) = packet.target else {
            continue;
        };
        packet.epoch = match last {
            Some((session, epoch)) if session == target => epoch,
            _ => {
                let epoch = epoch_of(world, target);
                last = Some((target, epoch));
                epoch
            }
        };
    }
    world
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .write_batch(packets);
}

fn closes_connection(packet: &OutboundPlayerPacket) -> bool {
    matches!(
        (&packet.target, &packet.data),
        (
            PacketTarget::SinglePlayer(_),
            PacketPayload::Disconnect { .. }
        )
    )
}

pub(crate) fn disconnect(
    world: &mut World,
    session: PlayerSession,
    cause: DisconnectCause,
    reason: Text,
) {
    let Some(connection) = world
        .get_resource::<SessionAnchors>()
        .and_then(|anchors| anchors.get(session))
        .and_then(|anchor| world.get::<SessionConnection>(anchor))
        .map(SessionConnection::entity)
    else {
        return;
    };
    let (mut entities, mut commands) = world.entities_and_commands();
    if let Ok(mut entity) = entities.get_mut(connection)
        && let Some(mut socket) = entity.get_mut::<ServerSideConnection>()
    {
        socket.kick(commands.entity(connection), cause, reason);
    }
    world.flush();
}

fn epoch_of(world: &World, target: PlayerSession) -> Option<u32> {
    let anchor = world.get_resource::<SessionAnchors>()?.get(target)?;
    Some(world.get::<SessionPlacement>(anchor)?.epoch())
}
