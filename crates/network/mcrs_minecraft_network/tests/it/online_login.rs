use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_key_exchange::{
    RSA_SERVER_ID, RotatingKeyPair, RsaExchange, X25519_SERVER_ID, X25519Exchange,
};
use mcrs_minecraft_login_rsa::{EncryptedKeyExchange, RsaServerKey};
use mcrs_minecraft_login_x25519::X25519KeyPair;
use mcrs_minecraft_network::join::{AccessToken, Join, OnlineLogin, join};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::packets::configuration::clientbound::ClientboundFinishConfiguration;
use mcrs_minecraft_protocol::packets::configuration::serverbound::ServerboundFinishConfiguration;
use mcrs_minecraft_protocol::packets::intent::serverbound::ServerboundHandshake;
use mcrs_minecraft_protocol::packets::login::clientbound::{
    ClientboundApplyOptions, ClientboundKey, ClientboundLoginFinished, OptionFlags,
};
use mcrs_minecraft_protocol::packets::login::serverbound::{
    ServerboundHello, ServerboundKey, ServerboundLoginAcknowledged, ServerboundOptionsApplied,
};
use mcrs_minecraft_protocol::packets::login_26_3;
use mcrs_minecraft_protocol::profile::GameProfile;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, PROTOCOL_26_3, Packet};
use mcrs_minecraft_session::{DEFAULT_JOIN_URL, JoinFailure, JoinRequest, SessionCall};
use std::borrow::Cow;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::Duration;
use tokio::net::TcpListener;

const TOKEN: &str = "token-that-must-stay-secret";

struct Recorded {
    server_hash: String,
    access_token: String,
    url: String,
}

static RECORDED: Mutex<Vec<Recorded>> = Mutex::new(Vec::new());

fn record_join(_session: &SessionCall, request: &JoinRequest<'_>) -> Result<(), JoinFailure> {
    RECORDED.lock().unwrap().push(Recorded {
        server_hash: request.server_hash.to_owned(),
        access_token: request.access_token.to_owned(),
        url: request.url.to_owned(),
    });
    Ok(())
}

fn refuse_join(_session: &SessionCall, _request: &JoinRequest<'_>) -> Result<(), JoinFailure> {
    Err(JoinFailure::UserBanned)
}

fn join_input(address: SocketAddr, protocol_version: i32, online: OnlineLogin) -> Join {
    Join {
        server_address: "127.0.0.1".to_owned(),
        server_port: address.port(),
        remote_addr: address,
        username: "Steve".to_owned(),
        profile_id: Uuid::nil(),
        protocol_version,
        view_distance: 8,
        holds_vanilla_pack: false,
        online,
    }
}

fn online() -> OnlineLogin {
    OnlineLogin {
        access_token: Some(AccessToken::new(TOKEN)),
        join_call: record_join,
        ..OnlineLogin::default()
    }
}

fn profile() -> GameProfile<'static> {
    GameProfile {
        id: Uuid::nil(),
        username: Bounded("Steve"),
        properties: Cow::default(),
    }
}

async fn finish_configuration(io: &mut PacketIo<tokio::net::TcpStream>) {
    io.send_packet(&ClientboundFinishConfiguration)
        .await
        .unwrap();
    loop {
        let (id, _) = io.recv_frame().await.unwrap();
        if id == ServerboundFinishConfiguration::ID {
            break;
        }
    }
}

async fn accept(listener: &TcpListener) -> (PacketIo<tokio::net::TcpStream>, u32, String) {
    let mut io = PacketIo::new(listener.accept().await.unwrap().0);
    let handshake = io.recv_packet::<ServerboundHandshake>().await.unwrap();
    let protocol = u32::try_from(handshake.protocol_version.0).unwrap();
    let name = io
        .recv_packet::<ServerboundHello>()
        .await
        .unwrap()
        .username
        .0
        .to_owned();
    (io, protocol, name)
}

async fn serve_x25519(listener: &TcpListener) -> String {
    let (mut io, protocol, name) = accept(listener).await;
    let mut rng = rand::rng();
    let mut rotating = RotatingKeyPair::new(&mut rng, Duration::ZERO);
    let exchange = X25519Exchange::begin(
        &mut rotating,
        &mut rng,
        Duration::ZERO,
        Duration::from_secs(60),
        protocol,
        &name,
    );
    let data = exchange.key_data();
    io.send_packet(&ClientboundKey {
        salt: data.salt,
        server_id: Bounded(X25519_SERVER_ID),
        server_key: Bounded(data.server_key.as_slice()),
        authenticate: true,
    })
    .await
    .unwrap();
    let established = {
        let key = io.recv_packet::<ServerboundKey>().await.unwrap();
        exchange.finish(key.client_key.0, &key.signature).unwrap()
    };
    io.send_packet(&ClientboundApplyOptions {
        options: OptionFlags::new().with_cipher(true),
    })
    .await
    .unwrap();
    let (id, _) = io.recv_frame().await.unwrap();
    assert_eq!(id, ServerboundOptionsApplied::ID);
    io.switch_cipher(&established.keys);
    io.send_packet(&ClientboundLoginFinished {
        profile: profile(),
        session_id: Uuid::nil(),
        options: OptionFlags::new(),
    })
    .await
    .unwrap();
    let (id, _) = io.recv_frame().await.unwrap();
    assert_eq!(id, ServerboundLoginAcknowledged::ID);
    finish_configuration(&mut io).await;
    established.server_hash
}

async fn serve_rsa(listener: &TcpListener) -> String {
    let (mut io, _, _) = accept(listener).await;
    let mut rng = rand::rng();
    let key = RsaServerKey::generate(&mut rng).unwrap();
    let exchange = RsaExchange::begin(&mut rng);
    let challenge = exchange.key_data().challenge;
    io.send_packet(&login_26_3::clientbound::ClientboundHello {
        server_id: Bounded(RSA_SERVER_ID),
        public_key: key.public_der(),
        verify_token: &challenge,
        authenticate: true,
    })
    .await
    .unwrap();
    let encrypted = {
        let key = io
            .recv_packet::<login_26_3::serverbound::ServerboundKey>()
            .await
            .unwrap();
        EncryptedKeyExchange {
            secret: key.shared_secret.to_vec(),
            challenge: key.verify_token.to_vec(),
        }
    };
    let established = exchange.finish(&key, &mut rng, &encrypted).unwrap();
    io.switch_cipher(&established.keys);
    io.send_packet(&login_26_3::clientbound::ClientboundLoginFinished {
        profile: profile(),
        session_id: Uuid::nil(),
    })
    .await
    .unwrap();
    let (id, _) = io.recv_frame().await.unwrap();
    assert_eq!(id, ServerboundLoginAcknowledged::ID);
    finish_configuration(&mut io).await;
    established.server_hash
}

fn assert_join_recorded(server_hash: &str) {
    let recorded = RECORDED.lock().unwrap();
    let entry = recorded
        .iter()
        .find(|entry| entry.server_hash == server_hash)
        .expect("the client joined with the hash that the server computed");
    assert_eq!(entry.access_token, TOKEN);
    assert_eq!(entry.url, DEFAULT_JOIN_URL);
}

fn run<T>(future: impl Future<Output = T>) -> T {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(60), future)
            .await
            .unwrap()
    })
}

#[test]
fn a_client_completes_the_x25519_login_against_a_server_of_the_same_crates() {
    run(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let input = join_input(address, VERSION.protocol_version, online());
        assert!(!format!("{input:?}").contains(TOKEN));
        let client = async {
            let io = PacketIo::connect(address).await.unwrap();
            join(io, input).await.unwrap().profile.username
        };
        let (server_hash, username) = tokio::join!(serve_x25519(&listener), client);
        assert_eq!(username, "Steve");
        assert_join_recorded(&server_hash);
    });
}

#[test]
fn a_client_completes_the_rsa_login_against_a_server_of_the_same_crates() {
    run(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let input = join_input(address, PROTOCOL_26_3, online());
        let client = async {
            let io = PacketIo::connect(address).await.unwrap();
            join(io, input).await.unwrap().profile.username
        };
        let (server_hash, username) = tokio::join!(serve_rsa(&listener), client);
        assert_eq!(username, "Steve");
        assert_join_recorded(&server_hash);
    });
}

#[test]
fn the_client_sends_no_key_when_the_join_fails_or_has_no_token() {
    let refusing = OnlineLogin {
        access_token: Some(AccessToken::new(TOKEN)),
        join_call: refuse_join,
        ..OnlineLogin::default()
    };
    let tokenless = OnlineLogin {
        join_call: record_join,
        ..OnlineLogin::default()
    };
    for (online, reason) in [
        (refusing, "disconnect.loginFailedInfo.userBanned"),
        (tokenless, "disconnect.loginFailedInfo.invalidSession"),
    ] {
        run(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let input = join_input(address, VERSION.protocol_version, online);
            let client = async {
                let io = PacketIo::connect(address).await.unwrap();
                match join(io, input).await {
                    Ok(_) => panic!("the login must fail"),
                    Err(error) => error,
                }
            };
            let server = async {
                let (mut io, _, _) = accept(&listener).await;
                io.send_packet(&ClientboundKey {
                    salt: 1,
                    server_id: Bounded(X25519_SERVER_ID),
                    server_key: Bounded(
                        X25519KeyPair::from_secret_bytes([5; 32])
                            .public()
                            .encode()
                            .as_slice(),
                    ),
                    authenticate: true,
                })
                .await
                .unwrap();
                io.recv_frame().await
            };
            let (error, next) = tokio::join!(client, server);
            let text = format!("{error:#}");
            assert!(text.contains(reason), "{text}");
            assert!(!text.contains(TOKEN));
            assert!(next.is_err(), "the server receives no key");
        });
    }
}
