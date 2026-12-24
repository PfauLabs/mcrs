use bevy_ecs::message::Messages;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget};
use mcrs_minecraft_engine_session::{PlayerSession, SessionAnchors, SessionPlacement};

pub(crate) fn deliver_all(world: &mut World, mut packets: Vec<OutboundPlayerPacket>) {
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

fn epoch_of(world: &World, target: PlayerSession) -> Option<u32> {
    let anchor = world.get_resource::<SessionAnchors>()?.get(target)?;
    Some(world.get::<SessionPlacement>(anchor)?.epoch())
}
