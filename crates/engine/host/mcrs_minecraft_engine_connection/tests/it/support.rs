use bevy_app::App;
use mcrs_minecraft_engine_connection::{BoundAddress, NetworkPlugin};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::handshake::Intent;
use mcrs_minecraft_protocol::packets::intent::serverbound::ServerboundHandshake;
use mcrs_minecraft_protocol::{Bounded, VarInt};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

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
        server_address: Bounded("127.0.0.1"),
        server_port: address.port(),
        intent,
    })
    .await?;
    Ok(io)
}
