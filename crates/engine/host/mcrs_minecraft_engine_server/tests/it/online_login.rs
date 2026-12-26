use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Mutex;

use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_login::HasJoinedCall;
use mcrs_minecraft_engine_login::login::{
    LoginSettings, NetworkCompressionThreshold, ServicesKeysSource,
};
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, ServerNetworkPlugin};
use mcrs_minecraft_engine_shared::WorldHost;
use mcrs_minecraft_key_exchange::StreamKeyPair;
use mcrs_minecraft_login_rsa::EncryptedKeyExchange;
use mcrs_minecraft_network::JoinError;
use mcrs_minecraft_network::join::{
    AccessToken, Join, Joined, OnlineLogin, ServerProfile, join, log_in,
};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_network_server::Upstream;
use mcrs_minecraft_profile::{ProfileProperties, offline_player_uuid};
use mcrs_minecraft_protocol::PROTOCOL_26_3;
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::login_26_3;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_session::{
    HasJoinedClass, HasJoinedRequest, JoinFailure, JoinRequest, SessionCall, VerifiedProfile,
};

use tokio::net::TcpStream;

use crate::connection_limits::{in_play, send_proxy_header, with_server, with_worlds};
use crate::server::begin_login;

const TOKEN: &str = "token-that-must-stay-secret";
const NAME: &str = "Steve";
const ACCOUNT_ID: Uuid = Uuid::from_u128(0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00);

struct Asked {
    name: String,
    client_ip: Option<IpAddr>,
}

static JOINED_HASHES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static ASKED: Mutex<Vec<Asked>> = Mutex::new(Vec::new());

fn record_join(_session: &SessionCall, request: &JoinRequest<'_>) -> Result<(), JoinFailure> {
    JOINED_HASHES
        .lock()
        .unwrap()
        .push(request.server_hash.to_owned());
    Ok(())
}

fn skip_join(_session: &SessionCall, _request: &JoinRequest<'_>) -> Result<(), JoinFailure> {
    Ok(())
}

fn fake_has_joined(_session: &SessionCall, request: &HasJoinedRequest<'_>) -> HasJoinedClass {
    ASKED.lock().unwrap().push(Asked {
        name: request.username.to_owned(),
        client_ip: request.client_ip,
    });
    let joined = JOINED_HASHES
        .lock()
        .unwrap()
        .iter()
        .any(|hash| hash == request.server_hash);
    if joined {
        HasJoinedClass::Verified(VerifiedProfile {
            id: ACCOUNT_ID,
            properties: ProfileProperties::default(),
        })
    } else {
        HasJoinedClass::NotVerified
    }
}

fn online_server() -> ServerNetworkPlugin {
    ServerNetworkPlugin {
        compression_threshold: NetworkCompressionThreshold(0),
        login_mode: LoginMode::Online,
        login: LoginSettings {
            prevent_proxy_connections: true,
            has_joined_call: fake_has_joined,
            services_keys: ServicesKeysSource::Off,
            ..LoginSettings::default()
        },
        ..ServerNetworkPlugin::embedded()
    }
}

fn request(
    address: SocketAddr,
    protocol_version: i32,
    join_call: fn(&SessionCall, &JoinRequest<'_>) -> Result<(), JoinFailure>,
) -> Join {
    Join {
        server_address: address.ip().to_string(),
        server_port: address.port(),
        remote_addr: address,
        username: NAME.to_owned(),
        profile_id: Uuid::nil(),
        protocol_version,
        view_distance: 2,
        holds_vanilla_pack: false,
        online: OnlineLogin {
            access_token: Some(AccessToken::new(TOKEN)),
            join_call,
            ..OnlineLogin::default()
        },
    }
}

async fn join_as(
    address: SocketAddr,
    protocol_version: i32,
    join_call: fn(&SessionCall, &JoinRequest<'_>) -> Result<(), JoinFailure>,
) -> Result<Joined, String> {
    let io = PacketIo::connect(address).await.unwrap();
    join(io, request(address, protocol_version, join_call))
        .await
        .map_err(|error| format!("{error:#}"))
}

async fn profile_after_login(
    address: SocketAddr,
    protocol_version: i32,
    join_call: fn(&SessionCall, &JoinRequest<'_>) -> Result<(), JoinFailure>,
) -> Result<ServerProfile, String> {
    let mut io = PacketIo::connect(address).await.unwrap();
    let request = request(address, protocol_version, join_call);
    let profile = if protocol_version == VERSION.protocol_version {
        join(io, request).await.map(|joined| joined.profile)
    } else {
        log_in(&mut io, &request)
            .await
            .map(|logged_in| logged_in.profile)
    };
    profile.map_err(|error| format!("{error:#}"))
}

const BOTH_VERSIONS: [i32; 2] = [PROTOCOL_26_3, VERSION.protocol_version];

#[test]
fn login_seq_002_and_err_005_an_online_server_admits_a_verified_login_and_explains_a_refusal() {
    with_server(online_server(), async |address| {
        for protocol_version in BOTH_VERSIONS {
            a_verified_login_ends_with_the_profile(address, protocol_version).await;
            a_denied_join_ends_in_a_readable_disconnect(address, protocol_version).await;
        }
        a_wrong_26_3_challenge_ends_in_an_encrypted_readable_disconnect(address).await;
    });
}

async fn a_verified_login_ends_with_the_profile(address: SocketAddr, protocol_version: i32) {
    let profile = profile_after_login(address, protocol_version, record_join)
        .await
        .unwrap_or_else(|reason| panic!("{protocol_version}: {reason}"));
    assert_eq!(profile.id, ACCOUNT_ID, "{protocol_version}");
    assert_eq!(profile.username, NAME, "{protocol_version}");
    let asked = ASKED.lock().unwrap();
    let last = asked.last().expect("the server asked the session server");
    assert_eq!(last.name, NAME, "{protocol_version}");
    assert_eq!(
        last.client_ip,
        Some(Ipv4Addr::LOCALHOST.into()),
        "{protocol_version}"
    );
}

async fn a_denied_join_ends_in_a_readable_disconnect(address: SocketAddr, protocol_version: i32) {
    let reason = join_as(address, protocol_version, skip_join)
        .await
        .err()
        .expect("the login is refused");
    assert!(
        reason.contains("multiplayer.disconnect.unverified_username"),
        "{protocol_version}: {reason}"
    );
}

async fn a_wrong_26_3_challenge_ends_in_an_encrypted_readable_disconnect(address: SocketAddr) {
    let mut io = begin_login(address, PROTOCOL_26_3, NAME).await;
    let hello = io
        .recv_packet::<login_26_3::ClientboundHello>()
        .await
        .unwrap();
    let mut challenge: [u8; 4] = hello.verify_token.try_into().unwrap();
    challenge[0] ^= 1;
    let secret = [5u8; 16];
    let encrypted =
        EncryptedKeyExchange::encrypt(hello.public_key, &mut rand::rng(), &secret, &challenge)
            .unwrap();
    io.send_packet(&login_26_3::ServerboundKey {
        shared_secret: &encrypted.secret,
        verify_token: &encrypted.challenge,
    })
    .await
    .unwrap();
    io.switch_cipher(&StreamKeyPair::shared_secret(secret));
    let disconnect = io
        .recv_packet::<ClientboundLoginDisconnect>()
        .await
        .unwrap();
    let reason = format!("{:?}", disconnect.reason.0);
    assert!(reason.contains("disconnect.genericReason"), "{reason}");
    assert!(reason.contains("Internal Exception"), "{reason}");
}

#[test]
fn login_cfg_002_the_owner_of_an_online_server_joins_without_an_account_and_a_guest_does_not() {
    let owner_id = Uuid::from_u128(0x0a0b_0c0d);
    let worlds = DimensionWorldsPlugin {
        host: Some(WorldHost {
            name: NAME.to_owned(),
            id: owner_id,
        }),
        ..Default::default()
    };
    with_worlds(worlds, online_server(), async |address| {
        for (name, owner) in [("sTEVE", true), ("Alex", false)] {
            let io = PacketIo::connect(address).await.unwrap();
            let joined = join(
                io,
                Join {
                    server_address: address.ip().to_string(),
                    server_port: address.port(),
                    remote_addr: address,
                    username: name.to_owned(),
                    profile_id: owner_id,
                    protocol_version: VERSION.protocol_version,
                    view_distance: 2,
                    holds_vanilla_pack: false,
                    online: OnlineLogin::default(),
                },
            )
            .await;
            match (owner, joined) {
                (true, Ok(joined)) => assert_eq!(joined.profile.id, owner_id),
                (false, Err(JoinError::Refused(reason))) => {
                    let reason = format!("{reason:?}");
                    assert!(
                        reason.contains("disconnect.loginFailedInfo.invalidSession"),
                        "{reason}"
                    );
                }
                (owner, joined) => panic!("{name}: owner {owner}, joined {}", joined.is_ok()),
            }
        }
    });
}

const NOT_VERIFIED_PEER: Ipv4Addr = Ipv4Addr::new(203, 0, 113, 7);

fn not_verified_or_unavailable(
    _session: &SessionCall,
    request: &HasJoinedRequest<'_>,
) -> HasJoinedClass {
    match request.client_ip {
        Some(ip) if ip != IpAddr::from(NOT_VERIFIED_PEER) => HasJoinedClass::Unavailable,
        _ => HasJoinedClass::NotVerified,
    }
}

#[test]
fn login_cfg_002_a_peer_behind_a_proxy_is_the_owner_only_from_a_loopback_client_address() {
    let owner_id = offline_player_uuid(NAME);
    let owner_server =
        |login_mode: LoginMode, has_joined_call: HasJoinedCall| ServerNetworkPlugin {
            upstreams: vec![Upstream::new(Ipv4Addr::LOCALHOST.into()).with_proxy_header()],
            login_mode,
            login: LoginSettings {
                has_joined_call,
                ..online_server().login
            },
            ..online_server()
        };
    let offline: &[(&str, Ipv4Addr, bool)] = &[
        ("offline", NOT_VERIFIED_PEER, false),
        ("offline loopback client", Ipv4Addr::LOCALHOST, true),
    ];
    let online: &[(&str, Ipv4Addr, bool)] = &[
        ("not verified", NOT_VERIFIED_PEER, false),
        ("unavailable", Ipv4Addr::new(203, 0, 113, 8), false),
        ("loopback client", Ipv4Addr::LOCALHOST, true),
    ];
    let servers: [(LoginMode, HasJoinedCall, _); 2] = [
        (LoginMode::Offline, fake_has_joined, offline),
        (LoginMode::Online, not_verified_or_unavailable, online),
    ];
    for (login_mode, has_joined_call, peers) in servers {
        let online_mode = matches!(login_mode, LoginMode::Online);
        with_worlds(
            DimensionWorldsPlugin {
                host: Some(WorldHost {
                    name: NAME.to_owned(),
                    id: owner_id,
                }),
                ..Default::default()
            },
            owner_server(login_mode, has_joined_call),
            async |address| {
                for &(case, source, owner) in peers {
                    let mut stream = TcpStream::connect(address).await.unwrap();
                    send_proxy_header(&mut stream, &source.to_string()).await;
                    let joined = join(
                        PacketIo::new(stream),
                        request(address, VERSION.protocol_version, skip_join),
                    )
                    .await
                    .map_err(|error| format!("{error:#}"));
                    match (owner, joined) {
                        (true, Ok(mut joined)) => {
                            assert_eq!(joined.profile.id, owner_id, "{case}");
                            let login = in_play(&mut joined).await;
                            assert_eq!(login.online_mode, online_mode, "{case}");
                        }
                        (false, Err(reason)) => assert!(
                            reason.contains("multiplayer.disconnect.unverified_username"),
                            "{case}: {reason}"
                        ),
                        (owner, joined) => {
                            panic!("{case}: owner {owner}, joined {}", joined.is_ok())
                        }
                    }
                }
            },
        );
    }
}
