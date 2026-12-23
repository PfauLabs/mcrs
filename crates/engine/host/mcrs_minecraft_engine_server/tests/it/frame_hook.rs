use std::net::Ipv4Addr;

use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_login::login::NetworkCompressionThreshold;
use mcrs_minecraft_engine_server::ServerNetworkPlugin;
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_network::{CompressedFrame, FrameBody};
use mcrs_minecraft_network_server::Upstream;
use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::frame::{TransformSelector, decompress};
use mcrs_minecraft_protocol::handshake::{Intent, ServerboundHandshake};
use mcrs_minecraft_protocol::login::{
    ClientboundLoginFinished, LoginCompression, ServerboundHello, ServerboundLoginAcknowledged,
};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{
    Bounded, CompressionThreshold, Decode, EndpointProfile, PROTOCOL_26_3, Packet, PacketEncoder,
    SwitchMode, VarInt,
};
use mcrs_minecraft_protocol_translation::Selector;
use tokio::net::TcpStream;

use crate::connection_limits::with_server;

const THRESHOLD: i32 = 1;

fn id_first(frame: &CompressedFrame<'_>, body: &mut FrameBody) {
    body.var_int(frame.id);
    body.var_int(frame.data_length);
    body.stream();
}

async fn receive_id_first(io: &mut PacketIo<TcpStream>) {
    let (id, game_body) = io.recv_frame().await.unwrap();
    let packet = decompress(
        Bytes::copy_from_slice(&game_body),
        CompressionThreshold(THRESHOLD),
        &mut None,
    )
    .unwrap();
    assert_eq!(VarInt::decode(&mut &packet[..]).unwrap(), VarInt(id));
}

#[test]
fn frame_012_an_upstream_gets_the_layout_of_its_hook_in_both_switch_modes() {
    let network = || ServerNetworkPlugin {
        compression_threshold: NetworkCompressionThreshold(THRESHOLD),
        upstreams: vec![Upstream::new(Ipv4Addr::LOCALHOST.into()).with_frame_hook(id_first)],
        ..ServerNetworkPlugin::embedded()
    };
    let oldest = Selector::default().oldest().protocol();
    for protocol_version in [oldest, PROTOCOL_26_3, VERSION.protocol_version] {
        with_server(network(), async |address| {
            let mut io = PacketIo::connect(address).await.unwrap();
            io.send_packet(&ServerboundHandshake {
                protocol_version: VarInt(protocol_version),
                server_address: Bounded("127.0.0.1"),
                server_port: address.port(),
                intent: Intent::Login,
            })
            .await
            .unwrap();
            io.send_packet(&ServerboundHello {
                username: Bounded("Steve"),
                profile_id: Uuid::nil(),
            })
            .await
            .unwrap();
            assert_eq!(io.recv_frame().await.unwrap().0, LoginCompression::ID);

            match EndpointProfile::of(protocol_version).unwrap().switch_mode() {
                SwitchMode::Immediate => {
                    receive_id_first(&mut io).await;
                    let mut game = PacketEncoder::new();
                    game.append_packet(
                        &ServerboundLoginAcknowledged,
                        CompressionThreshold(THRESHOLD),
                    )
                    .unwrap();
                    io.send_encoded(game.framed()).await.unwrap();
                }
                SwitchMode::Acknowledged => {
                    let (id, _) = io.recv_frame().await.unwrap();
                    assert_eq!(id, ClientboundLoginFinished::ID);
                    io.send_packet(&ServerboundLoginAcknowledged).await.unwrap();
                }
            }
            receive_id_first(&mut io).await;
        });
    }
}
