use bevy_app::{App, FixedPreUpdate};
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_connection::{NetworkPlugin, ServerSideConnection, WebTransportEndpoint};
use mcrs_minecraft_network::FrameBuffers;
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::handshake::Intent;
use mcrs_minecraft_protocol::handshake::ServerboundHandshake;
use mcrs_minecraft_protocol::login::{ClientboundLoginFinished, GameProfile, LoginCompression};
use mcrs_minecraft_protocol::status::StatusRequest;
use mcrs_minecraft_protocol::status::StatusResponse;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, CompressionThreshold, SwitchMode, VarInt};
use std::time::Duration;
use wtransport::endpoint::endpoint_side::Client;
use wtransport::stream::BiStream;
use wtransport::tls::Sha256Digest;
use wtransport::{ClientConfig, Connection, Endpoint};

struct WebTransportPeer {
    _endpoint: Endpoint<Client>,
    _session: Connection,
    io: PacketIo<BiStream>,
}

async fn open_session(
    server: WebTransportEndpoint,
    intent: Intent,
) -> anyhow::Result<WebTransportPeer> {
    let config = ClientConfig::builder()
        .with_bind_default()
        .with_server_certificate_hashes([Sha256Digest::new(server.certificate_hash)])
        .build();
    let endpoint = Endpoint::client(config)?;
    let session = endpoint
        .connect(format!("https://127.0.0.1:{}/", server.address.port()))
        .await?;
    let (send, recv) = session.open_bi().await?.await?;
    let mut io = PacketIo::new(BiStream::join((send, recv)));

    io.send_packet(&ServerboundHandshake {
        protocol_version: VarInt(VERSION.protocol_version),
        server_address: Bounded("127.0.0.1"),
        server_port: server.address.port(),
        intent,
    })
    .await?;

    Ok(WebTransportPeer {
        _endpoint: endpoint,
        _session: session,
        io,
    })
}

#[test]
fn a_browser_transport_session_drives_a_status_exchange_and_a_login() {
    let (mut app, _) = crate::support::server(NetworkPlugin::default());

    let server = *app.world().resource::<WebTransportEndpoint>();
    assert_ne!(server.address.port(), 0, "the UDP port was not reported");
    assert_eq!(
        server.certificate_hash_hex().len(),
        64,
        "the certificate hash is not a SHA-256 digest"
    );

    app.update();

    let client_runtime = tokio::runtime::Runtime::new().expect("a runtime for the test peer");

    let json = client_runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(20), async {
            let mut peer = open_session(server, Intent::Status).await?;
            peer.io.send_packet(&StatusRequest).await?;
            let response = peer.io.recv_packet::<StatusResponse>().await?;
            anyhow::Ok(response.json.to_owned())
        })
        .await
        .expect("the status exchange timed out")
        .expect("the status exchange failed")
    });
    assert!(
        json.contains(&VERSION.protocol_version.to_string()),
        "the status response did not carry the protocol version: {json}"
    );

    let _login = client_runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(20), open_session(server, Intent::Login))
            .await
            .expect("the login session timed out")
            .expect("the login session failed")
    });

    accepted_connection(&mut app);
}

fn accepted_connection(app: &mut App) -> Entity {
    let mut connections = app
        .world_mut()
        .query_filtered::<Entity, With<ServerSideConnection>>();
    for _ in 0..200 {
        app.world_mut().run_schedule(FixedPreUpdate);
        if let Ok(connection) = connections.single(app.world()) {
            return connection;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("the login session never reached the ECS as a ServerSideConnection");
}

#[test]
fn frame_012_a_browser_transport_session_gets_no_header() {
    let (mut app, _) = crate::support::server(NetworkPlugin {
        compressed_header: Some(|_, header| header.extend_from_slice(b"header")),
        ..NetworkPlugin::default()
    });
    let server = *app.world().resource::<WebTransportEndpoint>();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut peer = runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(20), open_session(server, Intent::Login))
            .await
            .unwrap()
            .unwrap()
    });

    let connection = accepted_connection(&mut app);
    let mut connection = app
        .world_mut()
        .get_mut::<ServerSideConnection>(connection)
        .unwrap();
    let threshold = CompressionThreshold(256);
    let json = "a".repeat(1000);
    connection.raw.announce_compression(threshold);
    let profile = GameProfile {
        id: Uuid::nil(),
        username: Bounded("Steve"),
        properties: Vec::new().into(),
    };
    connection.raw.finish_login(profile, Uuid::nil());
    connection
        .raw
        .append(
            &StatusResponse { json: &json },
            &mut FrameBuffers::default(),
        )
        .unwrap();
    connection.raw.flush().unwrap();

    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(20), async {
            peer.io.recv_packet::<LoginCompression>().await.unwrap();
            peer.io
                .recv_packet::<ClientboundLoginFinished>()
                .await
                .unwrap();
            peer.io
                .compression_announced(threshold, SwitchMode::Immediate);
            let status = peer.io.recv_packet::<StatusResponse>().await.unwrap();
            assert_eq!(status.json, json);
        })
        .await
        .unwrap();
    });
}
