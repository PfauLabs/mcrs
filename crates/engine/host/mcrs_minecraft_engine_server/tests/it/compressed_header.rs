use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_login::login::NetworkCompressionThreshold;
use mcrs_minecraft_engine_server::ServerNetworkPlugin;
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::frame::{HeaderWriter, TransformSelector};
use mcrs_minecraft_protocol::handshake::{Intent, ServerboundHandshake};
use mcrs_minecraft_protocol::login::{
    ClientboundLoginFinished, LoginCompression, ServerboundHello, ServerboundLoginAcknowledged,
};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{
    Bounded, CompressionThreshold, EndpointProfile, PROTOCOL_26_3, Packet, PacketEncoder,
    SwitchMode, VarInt,
};
use mcrs_minecraft_protocol_translation::Selector;
use tokio::net::TcpStream;

use crate::connection_limits::with_server;

const THRESHOLD: i32 = 1;
const ZLIB: u8 = 0x78;

fn marked_size(packet: &[u8], header: &mut HeaderWriter<'_>) {
    header.write(b"size");
    header.write(&(packet.len() as u32).to_le_bytes());
}

async fn receive_marked(io: &mut PacketIo<TcpStream>) {
    let (data_length, rest) = io.recv_frame().await.unwrap();
    let expected = [&b"size"[..], &data_length.to_le_bytes(), &[ZLIB]].concat();
    assert_eq!(rest[..expected.len()], expected);
}

#[test]
fn frame_012_the_header_of_the_server_starts_with_compression_in_both_switch_modes() {
    let network = || ServerNetworkPlugin {
        compression_threshold: NetworkCompressionThreshold(THRESHOLD),
        compressed_header: Some(marked_size),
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
                    receive_marked(&mut io).await;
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
            receive_marked(&mut io).await;
        });
    }
}
