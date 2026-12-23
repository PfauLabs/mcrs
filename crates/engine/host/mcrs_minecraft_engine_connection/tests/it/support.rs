use bevy_app::App;
use bytes::Bytes;
use mcrs_minecraft_engine_connection::{BoundAddress, NetworkPlugin};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::frame::TransformSelector;
use mcrs_minecraft_protocol::handshake::{Intent, ServerboundHandshake};
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::status::StatusRequest;
use mcrs_minecraft_protocol::{Bounded, Decode, Encode, EndpointProfile, Packet, VarInt};
use mcrs_minecraft_protocol_translation::Selector;
use mcrs_minecraft_text::Text;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

pub const HOST: &str = "127.0.0.1";

pub fn server(plugin: NetworkPlugin) -> (App, SocketAddr) {
    let mut app = App::new();
    app.add_plugins(NetworkPlugin {
        address: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0).into(),
        announce_on_lan: false,
        ..plugin
    });
    let address = app.world().resource::<BoundAddress>().0;
    app.update();
    (app, address)
}

pub async fn handshake(
    address: SocketAddr,
    protocol_version: i32,
    intent: Intent,
) -> anyhow::Result<PacketIo<tokio::net::TcpStream>> {
    let mut io = PacketIo::connect(address).await?;
    io.send_packet(&ServerboundHandshake {
        protocol_version: VarInt(protocol_version),
        server_address: Bounded(HOST),
        server_port: address.port(),
        intent,
    })
    .await?;
    Ok(io)
}

fn handshake_frame(protocol_version: i32, host: &str, intent: Intent) -> Vec<u8> {
    let mut packet = Vec::new();
    VarInt(ServerboundHandshake::ID)
        .encode(&mut packet)
        .unwrap();
    VarInt(protocol_version).encode(&mut packet).unwrap();
    Bounded::<&str, 32767>(host).encode(&mut packet).unwrap();
    25565_u16.encode(&mut packet).unwrap();
    intent.encode(&mut packet).unwrap();
    let mut frame = Vec::new();
    VarInt(i32::try_from(packet.len()).unwrap())
        .encode(&mut frame)
        .unwrap();
    frame.extend_from_slice(&packet);
    frame
}

pub fn answer(
    address: SocketAddr,
    protocol_version: i32,
    host: &str,
    intent: Intent,
) -> Option<(i32, Bytes)> {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let exchange = async {
            let mut io = PacketIo::connect(address).await.unwrap();
            io.send_encoded(&handshake_frame(protocol_version, host, intent))
                .await
                .unwrap();
            if intent == Intent::Status {
                io.send_packet(&StatusRequest).await.ok();
            }
            io.recv_frame().await.ok()
        };
        tokio::time::timeout(Duration::from_secs(10), exchange)
            .await
            .unwrap()
    })
}

pub fn refusal(address: SocketAddr, protocol_version: i32, host: &str, intent: Intent) -> Text {
    let (id, body) = answer(address, protocol_version, host, intent).unwrap();
    assert_eq!(id, ClientboundLoginDisconnect::ID);
    let packet = ClientboundLoginDisconnect::decode(&mut &body[..]).unwrap();
    serde_json::from_str(packet.reason.0).unwrap()
}

pub fn supported_range(selector: &Selector) -> String {
    let first = selector.oldest().first_release();
    let last = EndpointProfile::NATIVE.last_release();
    if first == last {
        first.to_owned()
    } else {
        format!("{first} to {last}")
    }
}
