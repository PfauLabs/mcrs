use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Mutex;

use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_login::login::{LoginPlugin, LoginSettings, NetworkCompressionThreshold};
use mcrs_minecraft_engine_server::ServerNetworkPlugin;
use mcrs_minecraft_network::join::{AccessToken, Join, Joined, OnlineLogin, join};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::PROTOCOL_26_3;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_session::{
    HasJoinedClass, HasJoinedRequest, JoinFailure, JoinRequest, VerifiedProfile,
};

use crate::connection_limits::with_server;

const TOKEN: &str = "token-that-must-stay-secret";
const NAME: &str = "Steve";
const ACCOUNT_ID: Uuid = Uuid::from_u128(0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00);

struct Asked {
    name: String,
    client_ip: Option<IpAddr>,
}

static JOINED_HASHES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static ASKED: Mutex<Vec<Asked>> = Mutex::new(Vec::new());

fn record_join(request: &JoinRequest<'_>) -> Result<(), JoinFailure> {
    JOINED_HASHES
        .lock()
        .unwrap()
        .push(request.server_hash.to_owned());
    Ok(())
}

fn skip_join(_request: &JoinRequest<'_>) -> Result<(), JoinFailure> {
    Ok(())
}

fn fake_has_joined(request: &HasJoinedRequest<'_>) -> HasJoinedClass {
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
            properties: Vec::new(),
        })
    } else {
        HasJoinedClass::NotVerified
    }
}

fn online_server() -> ServerNetworkPlugin {
    ServerNetworkPlugin {
        compression_threshold: NetworkCompressionThreshold(0),
        login: LoginPlugin {
            settings: LoginSettings {
                prevent_proxy_connections: true,
                has_joined_call: fake_has_joined,
                ..LoginSettings::default()
            },
        },
        ..ServerNetworkPlugin::embedded()
    }
}

async fn join_as(
    address: SocketAddr,
    protocol_version: i32,
    join_call: fn(&JoinRequest<'_>) -> Result<(), JoinFailure>,
) -> Result<Joined, String> {
    let io = PacketIo::connect(address).await.unwrap();
    join(
        io,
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
        },
    )
    .await
    .map_err(|error| format!("{error:#}"))
}

const BOTH_VERSIONS: [i32; 2] = [PROTOCOL_26_3, VERSION.protocol_version];

#[test]
fn login_seq_002_an_online_login_ends_with_the_profile_of_the_session_server() {
    for protocol_version in BOTH_VERSIONS {
        with_server(online_server(), async |address| {
            let joined = join_as(address, protocol_version, record_join)
                .await
                .unwrap_or_else(|reason| panic!("{protocol_version}: {reason}"));
            assert_eq!(joined.profile.id, ACCOUNT_ID, "{protocol_version}");
            assert_eq!(joined.profile.username, NAME, "{protocol_version}");
        });
        let asked = ASKED.lock().unwrap();
        let last = asked.last().expect("the server asked the session server");
        assert_eq!(last.name, NAME, "{protocol_version}");
        assert_eq!(
            last.client_ip,
            Some(Ipv4Addr::LOCALHOST.into()),
            "{protocol_version}"
        );
    }
}

#[test]
fn login_err_005_a_join_that_the_session_server_denies_ends_in_a_readable_disconnect() {
    for protocol_version in BOTH_VERSIONS {
        with_server(online_server(), async |address| {
            let reason = join_as(address, protocol_version, skip_join)
                .await
                .err()
                .expect("the login is refused");
            assert!(
                reason.contains("multiplayer.disconnect.unverified_username"),
                "{protocol_version}: {reason}"
            );
        });
    }
}
