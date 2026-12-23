use crate::support::{answer, refusal, server, supported_range};
use bevy_app::App;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_connection::{BoundAddress, NetworkPlugin};
use mcrs_minecraft_engine_connection::{LoginMode, WebTransportEndpoint};
use mcrs_minecraft_network_server::{BungeeCordTrust, Forwarding, GuardTokens};
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::handshake::Intent;
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::status::StatusResponse;
use mcrs_minecraft_protocol_translation::Selector;
use mcrs_minecraft_text::Text;
use std::net::{Ipv4Addr, TcpListener, UdpSocket};

const TOKEN: &str = "example-token";
const CLIENT: &str = "\x00203.0.113.7\x0011111111222243338444555555555555";

fn bungeecord() -> LoginMode {
    LoginMode::Forwarded(Forwarding::BungeeCord(BungeeCordTrust::Tokens(
        GuardTokens::new([TOKEN]).unwrap(),
    )))
}

#[test]
fn fwd_bc_004_each_failed_check_of_a_login_or_a_transfer_gives_its_text() {
    let (_app, address) = server(NetworkPlugin {
        accepts_transfers: true,
        login_mode: bungeecord(),
        ..Default::default()
    });
    let wrong = r#"[{"name":"bungeeguard-token","value":"example-tokem"}]"#;
    let right = r#"[{"name":"bungeeguard-token","value":"example-token"}]"#;
    let native = VERSION.protocol_version;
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
                vec![Text::text(supported_range(&Selector::default()))],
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
    let (_app, address) = server(NetworkPlugin {
        login_mode: bungeecord(),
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
            bungeecord(),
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
            LoginMode::Online,
            vec![
                ("h".repeat(1024), Intent::Status, status),
                ("h".repeat(1025), Intent::Status, None),
                ("h".repeat(1025), Intent::Login, None),
            ],
        ),
    ];
    for (login_mode, cases) in modes {
        let mode = format!("{login_mode:?}");
        let (_app, address) = server(NetworkPlugin {
            login_mode,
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
        login_mode: bungeecord(),
        ..Default::default()
    });
    assert_eq!(app.world().resource::<BoundAddress>().0, address);
    assert!(!app.world().contains_resource::<WebTransportEndpoint>());
}
