use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bridge::{
    BridgeFrames, OutboundQueue, PendingConnections, dispatch_encode,
};
use mcrs_minecraft_engine_bus::{PacketPayload, to};
use mcrs_minecraft_engine_connection::{BridgeTelemetry, ServerSideConnection};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_network::OutboundReceiver;
use mcrs_minecraft_protocol::frame::split_frame;
use mcrs_minecraft_protocol::table::Decoded;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::{self, ClientboundGamePacket};

use crate::mock_connection::make_mock_raw_connection;

pub struct PacketViewer {
    world: World,
    connection: Entity,
    frames: OutboundReceiver,
}

impl PacketViewer {
    pub fn new() -> Self {
        let mut world = World::new();
        world.init_resource::<BridgeTelemetry>();
        world.init_resource::<PendingConnections>();
        world.init_resource::<BridgeFrames>();
        let (raw, frames) = make_mock_raw_connection();
        let connection = world
            .spawn((
                ServerSideConnection { raw: Box::new(raw) },
                OutboundQueue::default(),
            ))
            .id();
        Self {
            world,
            connection,
            frames,
        }
    }

    pub fn receive(
        &mut self,
        payloads: impl IntoIterator<Item = PacketPayload>,
        mut see: impl FnMut(ClientboundGamePacket<'_>),
    ) -> usize {
        let mut queue = self
            .world
            .get_mut::<OutboundQueue>(self.connection)
            .unwrap();
        for data in payloads {
            queue.push(to(PlayerSession(0), data));
        }
        self.world.run_system_cached(dispatch_encode).unwrap();
        let mut received = 0;
        while let Ok(frames) = self.frames.try_recv() {
            received += frames.len();
            let mut rest = bytes::BytesMut::from(&frames[..]);
            while !rest.is_empty() {
                let frame = split_frame(&mut rest).unwrap();
                let mut body: &[u8] = &frame;
                let id = VarInt::decode(&mut body).unwrap().0;
                if let Decoded::Packet(packet) = game_clientbound::decode(id, &mut body).unwrap() {
                    assert!(
                        body.is_empty(),
                        "packet {id} has {} trailing bytes",
                        body.len()
                    );
                    see(packet);
                }
            }
        }
        received
    }
}
