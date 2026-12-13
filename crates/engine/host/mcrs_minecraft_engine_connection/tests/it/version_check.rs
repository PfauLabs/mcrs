use crate::support::{handshake, server};
use bevy_app::FixedPreUpdate;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_connection::{NetworkPlugin, ServerSideConnection};
use mcrs_minecraft_protocol::PROTOCOL_26_3;
use mcrs_minecraft_protocol::handshake::Intent;
use mcrs_minecraft_protocol::packets::login::clientbound::ClientboundLoginDisconnect;
use mcrs_minecraft_text::Text;
use std::net::SocketAddr;
use std::time::Duration;

fn refusal(address: SocketAddr, protocol_version: i32, intent: Intent) -> Text {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(10), async {
            let mut io = handshake(address, protocol_version, intent).await.unwrap();
            let packet = io
                .recv_packet::<ClientboundLoginDisconnect>()
                .await
                .unwrap();
            serde_json::from_str::<Text>(packet.reason.0).unwrap()
        })
        .await
        .unwrap()
    })
}

#[test]
fn a_login_under_another_protocol_version_is_refused_with_the_reason_of_its_age() {
    let (_app, address) = server(NetworkPlugin {
        accepts_transfers: true,
        ..Default::default()
    });
    for intent in [Intent::Login, Intent::Transfer] {
        for (protocol_version, key) in [
            (753, "multiplayer.disconnect.outdated_client"),
            (
                VERSION.protocol_version + 1,
                "multiplayer.disconnect.incompatible",
            ),
        ] {
            assert_eq!(
                refusal(address, protocol_version, intent),
                Text::translate(key, vec![Text::from(VERSION.name)]),
                "{intent:?} {protocol_version}"
            );
        }
    }
}

#[test]
fn a_login_under_26_3_or_the_own_version_reaches_the_server() {
    let (mut app, address) = server(NetworkPlugin {
        accepts_transfers: true,
        ..Default::default()
    });
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let handshakes: Vec<_> = [Intent::Login, Intent::Transfer]
        .into_iter()
        .flat_map(|intent| {
            [PROTOCOL_26_3, VERSION.protocol_version]
                .map(|protocol_version| (protocol_version, intent))
        })
        .collect();
    let _peers: Vec<_> = handshakes
        .iter()
        .map(|&(protocol_version, intent)| {
            runtime.block_on(handshake(address, protocol_version, intent))
        })
        .collect();

    let mut connections = app.world_mut().query::<&ServerSideConnection>();
    for _ in 0..200 {
        app.world_mut().run_schedule(FixedPreUpdate);
        if connections.iter(app.world()).count() == handshakes.len() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("not every accepted version reached the server");
}

#[test]
fn a_transfer_is_refused_before_its_version_is_checked_when_transfers_are_off() {
    let (_app, address) = server(NetworkPlugin {
        accepts_transfers: false,
        ..Default::default()
    });
    for protocol_version in [VERSION.protocol_version, 778] {
        assert_eq!(
            refusal(address, protocol_version, Intent::Transfer),
            Text::translate("multiplayer.disconnect.transfers_disabled", vec![]),
            "{protocol_version}"
        );
    }
}
