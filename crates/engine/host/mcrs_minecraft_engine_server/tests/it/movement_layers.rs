use std::time::{Duration, Instant};

use mcrs_minecraft_engine_server::{InboundRateLimit, ServerNetworkPlugin};
use mcrs_minecraft_network::RawConnection;
use mcrs_minecraft_protocol::game::ClientboundDisconnect;
use mcrs_minecraft_protocol::{Packet, WritePacket};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundClientTickEnd, ServerboundMovePlayerPos,
};
use mcrs_minecraft_protocol_serverbound::{MoveFlags, Position};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::{Decode, Encode};

use crate::server::RunningServer;

const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(60);

async fn send_until_disconnected<P: Encode + Packet>(
    connection: &mut RawConnection,
    packet: &P,
    interval: Duration,
) -> Text {
    let deadline = Instant::now() + DISCONNECT_TIMEOUT;
    while Instant::now() < deadline {
        connection.write_packet_fallible(packet).unwrap();
        connection.flush().unwrap();
        while let Some(received) = connection.try_recv().unwrap() {
            if received.id == ClientboundDisconnect::ID {
                let disconnect = ClientboundDisconnect::decode(&mut &received.payload[..]).unwrap();
                return disconnect.reason.to_text().unwrap();
            }
        }
        tokio::time::sleep(interval).await;
    }
    panic!("no disconnect within {DISCONNECT_TIMEOUT:?}");
}

fn reason_of<P: Encode + Packet>(
    network: ServerNetworkPlugin,
    packet: &P,
    interval: Duration,
) -> Text {
    let server = RunningServer::start(network);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let reason = runtime.block_on(async {
        let mut connection = server.join().await;
        send_until_disconnected(&mut connection, packet, interval).await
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
    let reason = reason_of(
        ServerNetworkPlugin::embedded(),
        &not_finite,
        Duration::from_millis(50),
    );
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
    let reason = reason_of(
        network,
        &ServerboundClientTickEnd,
        Duration::from_millis(10),
    );
    assert_eq!(
        reason,
        Text::translate("disconnect.exceeded_packet_rate", Vec::new())
    );
}
