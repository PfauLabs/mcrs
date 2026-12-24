use bevy_ecs::message::Messages;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_session::{PlayerSession, Session, SessionAnchors, SessionPlacement};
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
    let mut last: Option<SessionStamp> = None;
    for packet in &mut packets {
        let stamp = match (&packet.target, last) {
            (PacketTarget::SinglePlayer(target), Some(last)) if *target == last.target => {
                last.stamp
            }
            (PacketTarget::SinglePlayer(target), _) => {
                let stamp = Stamp::of(world, *target);
                last = Some(SessionStamp {
                    target: *target,
                    stamp,
                });
                stamp
            }
            _ => Stamp::NONE,
        };
        stamp.apply(packet);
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

#[derive(Clone, Copy, Debug)]
struct Stamp {
    session: PlayerSession,
    epoch: u32,
}

#[derive(Clone, Copy, Debug)]
struct SessionStamp {
    target: PlayerSession,
    stamp: Stamp,
}

impl Stamp {
    const NONE: Self = Self {
        session: PlayerSession(0),
        epoch: 0,
    };

    fn of(world: &World, target: PlayerSession) -> Self {
        world
            .get_resource::<SessionAnchors>()
            .and_then(|anchors| anchors.get(target))
            .and_then(|anchor| world.get_entity(anchor).ok())
            .and_then(|anchor| {
                Some(Self {
                    session: anchor.get::<Session>()?.0,
                    epoch: anchor.get::<SessionPlacement>()?.epoch(),
                })
            })
            .unwrap_or(Self::NONE)
    }

    fn apply(self, packet: &mut OutboundPlayerPacket) {
        packet.session = self.session;
        packet.epoch = self.epoch;
    }
}
