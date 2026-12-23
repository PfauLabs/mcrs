use bevy_app::{App, AppExit, PluginGroup, Update};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::Added;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_server::BoundAddress;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_network::Peer;
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_network_server::{BungeeCordTrust, Forwarding, GuardTokens};
use mcrs_minecraft_profile::Property;
use mcrs_minecraft_protocol::frame::TransformSelector;
use mcrs_minecraft_protocol::handshake::{Intent, ServerboundHandshake};
use mcrs_minecraft_protocol::login::{self, ClientboundLoginFinished, ServerboundHello};
use mcrs_minecraft_protocol::uuid::{Uuid, uuid};
use mcrs_minecraft_protocol::{Bounded, Decode, EndpointProfile, Packet, VarInt};
use mcrs_minecraft_protocol_translation::Selector;
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_vanilla_light::LightingPlugin;
use mcrs_minecraft_vanilla_worldgen::WorldGenPlugin;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;
use tokio::net::TcpStream;

const TOKEN: &str = "example-token";

struct ForwardedLogin {
    finished: Vec<u8>,
    client_port: u16,
    connection: PacketIo<TcpStream>,
}

async fn log_in(server: SocketAddr, protocol: i32, address: Ipv4Addr, id: Uuid) -> ForwardedLogin {
    let stream = TcpStream::connect(server).await.unwrap();
    let client_port = stream.local_addr().unwrap().port();
    let mut io = PacketIo::new(stream);
    let host = format!(
        "mc.example.com\0{address}\0{}\0{}",
        id.simple(),
        concat!(
            r#"[{"name":"textures","value":"skin","signature":"signed"},"#,
            r#"{"name":"bungeeguard-token","value":"example-token","signature":""}]"#
        ),
    );
    io.send_packet(&ServerboundHandshake {
        protocol_version: VarInt(protocol),
        server_address: Bounded(&host),
        server_port: server.port(),
        intent: Intent::Login,
    })
    .await
    .unwrap();
    io.send_packet(&ServerboundHello {
        username: Bounded(&format!("Player{protocol}")),
        profile_id: Uuid::nil(),
    })
    .await
    .unwrap();
    let (packet, body) = io.recv_frame().await.unwrap();
    assert_eq!(packet, ClientboundLoginFinished::ID, "{protocol}");
    ForwardedLogin {
        finished: body.to_vec(),
        client_port,
        connection: io,
    }
}

fn report_logins(server: &mut App, accepted: Sender<(GameProfile, Peer)>) {
    server.add_systems(
        Update,
        move |logins: Query<(&GameProfile, &ServerSideConnection), Added<GameProfile>>| {
            for (profile, connection) in &logins {
                accepted.send((profile.clone(), connection.peer())).ok();
            }
        },
    );
}

#[test]
fn fwd_use_001_a_client_of_each_admitted_version_logs_in_under_its_bungeecord_identity() {
    let mut plugins = MinecraftServerPlugins::embedded();
    plugins.network.announce_on_lan = false;
    plugins.network.login_mode = LoginMode::Forwarded(Forwarding::BungeeCord(
        BungeeCordTrust::Tokens(GuardTokens::new([TOKEN]).unwrap()),
    ));
    let mut server = App::new();
    server.add_plugins(
        plugins
            .build()
            .disable::<WorldGenPlugin>()
            .disable::<LightingPlugin>(),
    );
    let (accepted_send, accepted) = std::sync::mpsc::channel();
    report_logins(&mut server, accepted_send);
    let address = server.world().resource::<BoundAddress>().0;
    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    server.add_systems(Update, move |mut exit: MessageWriter<AppExit>| {
        if stop.load(Ordering::Relaxed) {
            exit.write(AppExit::Success);
        }
    });
    let server_thread = mcrs_minecraft_engine_server::spawn_server_thread(server, |app| {
        mcrs_minecraft_engine_server::run_server_loop(app);
    })
    .unwrap();

    let selector = Selector::default();
    let admitted: Vec<i32> = EndpointProfile::rows()
        .iter()
        .filter(|row| selector.select(row).is_some())
        .map(EndpointProfile::protocol)
        .collect();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let outcomes: Vec<_> = admitted
        .iter()
        .zip(1..)
        .map(|(&protocol, host)| {
            let forwarded = Ipv4Addr::new(203, 0, 113, host);
            let id = Uuid::from_u64_pair(
                uuid!("11111111-2222-4333-8444-555555555555")
                    .as_u64_pair()
                    .0,
                u64::from(protocol.unsigned_abs()),
            );
            let login = runtime.block_on(async {
                tokio::time::timeout(
                    Duration::from_secs(30),
                    log_in(address, protocol, forwarded, id),
                )
                .await
                .expect("the login finishes")
            });
            let accepted = accepted.recv_timeout(Duration::from_secs(30)).unwrap();
            (protocol, forwarded, id, login, accepted)
        })
        .collect();
    done.store(true, Ordering::Relaxed);
    server_thread.join().unwrap();

    assert!(!outcomes.is_empty(), "the server admits no version");
    for (protocol, forwarded, id, login, accepted) in outcomes {
        let expected = GameProfile {
            id,
            username: format!("Player{protocol}"),
            properties: vec![Property {
                name: "textures".to_owned(),
                value: "skin".to_owned(),
                signature: Some("signed".to_owned()),
            }],
        };
        assert_eq!(
            login::GameProfile::decode(&mut &login.finished[..]).unwrap(),
            login::GameProfile {
                id,
                username: Bounded(&expected.username),
                properties: vec![Property {
                    name: "textures",
                    value: "skin",
                    signature: Some("signed"),
                }]
                .into(),
            },
            "{protocol}"
        );
        let forwarded = Peer::Known(SocketAddr::from((forwarded, login.client_port)));
        assert_eq!(accepted, (expected, forwarded), "{protocol}");
        drop(login.connection);
    }
}
