use std::future::ready;
use std::time::Duration;

use mcrs_minecraft_engine_server::{InboundRateLimit, ServerNetworkPlugin};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::game::ClientboundDisconnect;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundClientTickEnd, ServerboundMovePlayerPos,
};
use mcrs_minecraft_protocol_serverbound::{MoveFlags, Position};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::{Decode, Encode};
use tokio::net::TcpStream;

use crate::server::RunningServer;

const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(60);

async fn send_until_disconnected<P: Encode + Packet>(
    io: &mut PacketIo<TcpStream>,
    packet: &P,
) -> Text {
    loop {
        io.send_packet(packet).await.unwrap();
        let received = tokio::select! {
            biased;
            received = io.recv_frame() => Some(received.unwrap()),
            () = ready(()) => None,
        };
        if let Some((ClientboundDisconnect::ID, body)) = received {
            let disconnect = ClientboundDisconnect::decode(&mut &body[..]).unwrap();
            return disconnect.reason.to_text().unwrap();
        }
    }
}

fn reason_of<P: Encode + Packet>(network: ServerNetworkPlugin, packet: &P) -> Text {
    let server = RunningServer::start(network);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let reason = runtime.block_on(async {
        let mut io = server.join().await;
        tokio::time::timeout(DISCONNECT_TIMEOUT, send_until_disconnected(&mut io, packet))
            .await
            .expect("the server disconnects the client")
    });
    server.stop();
    reason
}

#[test]
fn a_move_with_a_nan_coordinate_disconnects_a_joined_client() {
    let not_finite = ServerboundMovePlayerPos {
        position: Position::new(f64::NAN, 64.0, 0.0),
        flags: MoveFlags::new(),
    };
    let reason = reason_of(ServerNetworkPlugin::embedded(), &not_finite);
    assert_eq!(
        reason,
        Text::translate("multiplayer.disconnect.invalid_player_movement", Vec::new())
    );
}

#[test]
fn a_rate_above_the_limit_disconnects_a_joined_client() {
    let network = ServerNetworkPlugin {
        rate_limit: InboundRateLimit(50),
        ..ServerNetworkPlugin::embedded()
    };
    let reason = reason_of(network, &ServerboundClientTickEnd);
    assert_eq!(
        reason,
        Text::translate("disconnect.exceeded_packet_rate", Vec::new())
    );
}
