use bevy_app::App;
use bytes::Bytes;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_connection::{BoundAddress, NetworkPlugin};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_network_server::{
    BungeeCordTrust, Forwarding, GuardTokens, WebTransportEndpoint,
};
use mcrs_minecraft_protocol::frame::TransformSelector;
use mcrs_minecraft_protocol::handshake::{Intent, ServerboundHandshake};
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::status::{StatusRequest, StatusResponse};
use mcrs_minecraft_protocol::{Bounded, Decode, Encode, EndpointProfile, Packet, VarInt};
use mcrs_minecraft_protocol_translation::Selector;
use mcrs_minecraft_text::Text;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket};
use std::time::Duration;

const TOKEN: &str = "example-token";
const CLIENT: &str = "\x00203.0.113.7\x0011111111222243338444555555555555";

fn bungeecord() -> Forwarding {
    Forwarding::BungeeCord(BungeeCordTrust::Tokens(GuardTokens::new([TOKEN]).unwrap()))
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

fn answer(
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

fn refusal(address: SocketAddr, protocol_version: i32, host: &str, intent: Intent) -> Text {
    let (id, body) = answer(address, protocol_version, host, intent).unwrap();
    assert_eq!(id, ClientboundLoginDisconnect::ID);
    let packet = ClientboundLoginDisconnect::decode(&mut &body[..]).unwrap();
    serde_json::from_str(packet.reason.0).unwrap()
}

#[test]
fn fwd_bc_004_each_failed_check_of_a_login_or_a_transfer_gives_its_text() {
    let (_app, address) = crate::support::server(NetworkPlugin {
        accepts_transfers: true,
        forwarding: Some(bungeecord()),
        ..Default::default()
    });
    let wrong = r#"[{"name":"bungeeguard-token","value":"example-tokem"}]"#;
    let right = r#"[{"name":"bungeeguard-token","value":"example-token"}]"#;
    let native = VERSION.protocol_version;
    let oldest = Selector::default().oldest().first_release();
    let last = EndpointProfile::NATIVE.last_release();
    let range = if oldest == last {
        last.to_owned()
    } else {
        format!("{oldest} to {last}")
    };
    let cases = [
        (
            native,
            "mc.example.com".to_owned(),
            Text::text("This server requires you to connect with BungeeCord."),
        ),
        (
            native,
            format!("mc.example.com{CLIENT}\0{right}\0more"),
            Text::text("Malformed player details"),
        ),
        (
            native,
            format!("mc.example.com{CLIENT}\0{wrong}"),
            Text::text("Unable to verify player details"),
        ),
        (
            native,
            format!("mc.example.com\0localhost\011111111222243338444555555555555\0{right}"),
            Text::text("Malformed player details"),
        ),
        (
            native + 1,
            "mc.example.com".to_owned(),
            Text::translate(
                "multiplayer.disconnect.incompatible",
                vec![Text::text(range)],
            ),
        ),
    ];
    for intent in [Intent::Login, Intent::Transfer] {
        for (protocol_version, host, text) in &cases {
            assert_eq!(
                refusal(address, *protocol_version, host, intent),
                *text,
                "{intent:?} {host:?}"
            );
        }
    }
}

#[test]
fn fwd_bc_004_a_transfer_that_is_off_is_refused_before_the_forwarded_data() {
    let (_app, address) = crate::support::server(NetworkPlugin {
        forwarding: Some(bungeecord()),
        ..Default::default()
    });
    assert_eq!(
        refusal(
            address,
            VERSION.protocol_version,
            "mc.example.com",
            Intent::Transfer
        ),
        Text::translate("multiplayer.disconnect.transfers_disabled", vec![])
    );
}

#[test]
fn fwd_bc_001_004_a_status_ignores_the_forwarded_data_and_the_mode_sets_the_host_limit() {
    let status = Some(StatusResponse::ID);
    let refused = Some(ClientboundLoginDisconnect::ID);
    let modes = [
        (
            Some(bungeecord()),
            vec![
                ("mc.example.com".to_owned(), Intent::Status, status),
                (
                    "mc.example.com\0a\0b\0{\0".to_owned(),
                    Intent::Status,
                    status,
                ),
                ("h".repeat(4096), Intent::Status, status),
                ("h".repeat(4097), Intent::Status, None),
                ("h".repeat(4096), Intent::Login, refused),
                ("h".repeat(4097), Intent::Login, None),
            ],
        ),
        (
            None,
            vec![
                ("h".repeat(1024), Intent::Status, status),
                ("h".repeat(1025), Intent::Status, None),
                ("h".repeat(1025), Intent::Login, None),
            ],
        ),
    ];
    for (forwarding, cases) in modes {
        let mode = format!("{forwarding:?}");
        let (_app, address) = crate::support::server(NetworkPlugin {
            forwarding,
            ..Default::default()
        });
        for (host, intent, expected) in cases {
            let id = answer(address, VERSION.protocol_version, &host, intent).map(|(id, _)| id);
            assert_eq!(id, expected, "{mode} {intent:?} {}", host.len());
        }
    }
}

#[test]
fn fwd_cfg_003_the_bungeecord_mode_leaves_the_udp_port_free() {
    let udp = std::iter::repeat_with(|| UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap())
        .find(|udp| TcpListener::bind(udp.local_addr().unwrap()).is_ok())
        .unwrap();
    let address = udp.local_addr().unwrap();
    let mut app = App::new();
    app.add_plugins(NetworkPlugin {
        address,
        announce_on_lan: false,
        forwarding: Some(bungeecord()),
        ..Default::default()
    });
    assert_eq!(app.world().resource::<BoundAddress>().0, address);
    assert!(!app.world().contains_resource::<WebTransportEndpoint>());
}
