use crate::Framing;
use crate::JoinError;
use crate::PacketIoError;
use crate::RawConnection;
use crate::identity;
use crate::packet_io::{ByteStream, Inbound, PacketIo, Peer, decode_body, decode_named};
use bytes::Bytes;
use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_key_exchange::StreamKeyPair;
use mcrs_minecraft_login_rsa::{EncryptedKeyExchange, server_hash};
use mcrs_minecraft_login_x25519::{KeySet, LoginParameters, PublicKey, X25519KeyPair};
use mcrs_minecraft_protocol::client_information::ClientInformation;
use mcrs_minecraft_protocol::client_information::{ChatMode, DisplayedSkinParts, ParticleStatus};
use mcrs_minecraft_protocol::common::Brand;
use mcrs_minecraft_protocol::common::{
    CookieRequest, CookieResponse, KeepAlive, ModList, Pong, PropertyMap, ResourcePack,
    ResourcePackStatus, ServerboundPayload,
};
use mcrs_minecraft_protocol::configuration::KnownPack;
use mcrs_minecraft_protocol::configuration::{
    ClientboundCodeOfConduct, ClientboundCookieRequest, ClientboundDisconnect,
    ClientboundFinishConfiguration, ClientboundKeepAlive, ClientboundPing, ClientboundRegistryData,
    ClientboundResourcePackPush, ClientboundSelectKnownPacks, ClientboundStoreCookie,
    ClientboundUpdateEnabledFeatures, ClientboundUpdateTags,
};
use mcrs_minecraft_protocol::configuration::{
    ServerboundClientInformation, ServerboundCookieResponse, ServerboundCustomPayload,
    ServerboundFinishConfiguration, ServerboundKeepAlive, ServerboundPong, ServerboundResourcePack,
    ServerboundSelectKnownPacks,
};
use mcrs_minecraft_protocol::frame::Identity;
use mcrs_minecraft_protocol::handshake::Intent;
use mcrs_minecraft_protocol::handshake::ServerboundHandshake;
use mcrs_minecraft_protocol::login::GameProfile;
use mcrs_minecraft_protocol::login::{
    ClientboundApplyOptions, ClientboundKey, ClientboundLoginDisconnect, ClientboundLoginFinished,
    LoginCompression, OptionFlags,
};
use mcrs_minecraft_protocol::login::{
    ServerboundHello, ServerboundKey, ServerboundLoginAcknowledged, ServerboundOptionsApplied,
};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{
    BodyError, CompressionThreshold, PROTOCOL_26_2, Packet, WritePacket,
};
use mcrs_minecraft_protocol::{EndpointProfile, KeyForm, SwitchMode};
use mcrs_minecraft_protocol::{login, login_26_3};
use mcrs_minecraft_resource::{EnabledFeatures, ResourceLocationBuf};
use mcrs_minecraft_session::JoinFailure;
#[cfg(not(target_family = "wasm"))]
use mcrs_minecraft_session::{DEFAULT_JOIN_URL, JoinRequest, SessionCall};
#[cfg(target_family = "wasm")]
use mcrs_minecraft_session::{NotCompleted, classify_join};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::{Bounded, VarInt};
use rand::Rng;
use std::collections::HashMap;
use std::fmt;
use std::net::SocketAddr;
use tracing::{info, warn};

#[derive(Clone, PartialEq, Eq)]
pub struct AccessToken(String);

impl AccessToken {
    #[must_use]
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }
}

impl fmt::Debug for AccessToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AccessToken(..)")
    }
}

fn login_failed(failure: &JoinFailure) -> Text {
    let argument = match failure {
        JoinFailure::Other(text) => Text::plain(text.clone()),
        known => Text::translate(known.argument().to_owned(), Vec::new()),
    };
    Text::translate("disconnect.loginFailedInfo", [argument])
}

#[cfg(not(target_family = "wasm"))]
pub type JoinCall = fn(&SessionCall, &JoinRequest<'_>) -> Result<(), JoinFailure>;

#[cfg(not(target_family = "wasm"))]
fn session_join_call(session: &SessionCall, request: &JoinRequest<'_>) -> Result<(), JoinFailure> {
    session.join(request)
}

#[derive(Clone, Debug)]
pub struct OnlineLogin {
    pub access_token: Option<AccessToken>,
    #[cfg(not(target_family = "wasm"))]
    pub session: SessionCall,
    #[cfg(not(target_family = "wasm"))]
    pub join_call: JoinCall,
    pub lan_world: bool,
}

impl Default for OnlineLogin {
    fn default() -> Self {
        Self {
            access_token: None,
            #[cfg(not(target_family = "wasm"))]
            session: SessionCall::new(),
            #[cfg(not(target_family = "wasm"))]
            join_call: session_join_call,
            lan_world: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Join {
    pub server_address: String,
    pub server_port: u16,
    pub remote_addr: SocketAddr,
    pub username: String,
    pub profile_id: Uuid,
    pub protocol_version: i32,
    pub view_distance: u8,
    pub holds_vanilla_pack: bool,
    pub online: OnlineLogin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct ServerProfile {
    pub id: Uuid,
    pub username: String,
}

pub struct LoggedIn {
    pub profile: ServerProfile,
    pub endpoint: &'static EndpointProfile,
}

pub struct Joined {
    pub connection: RawConnection,
    pub profile: ServerProfile,
    pub configuration: Configuration,
}

pub struct LoginFinished {
    pub connection: RawConnection,
    pub profile: ServerProfile,
}

pub async fn join<S: ByteStream>(mut io: PacketIo<S>, join: Join) -> Result<Joined, JoinError> {
    let LoggedIn { profile, endpoint } = log_in(&mut io, &join).await?;
    let configuration = collect(&mut io, &join).await?;
    info!(
        "configured by {}:{} as {}",
        join.server_address, join.server_port, profile.username
    );
    let mut connection = into_connection(io, &join, endpoint);
    connection.write_packet_fallible(&ServerboundFinishConfiguration)?;
    connection.flush()?;
    Ok(Joined {
        connection,
        profile,
        configuration,
    })
}

pub async fn start_configuration<S: ByteStream>(
    mut io: PacketIo<S>,
    join: Join,
) -> Result<LoginFinished, JoinError> {
    let LoggedIn { profile, endpoint } = log_in(&mut io, &join).await?;
    write_first_configuration_packets(&mut io, join.view_distance);
    io.flush()
        .await
        .map_err(|error| JoinError::Configuration(error.into()))?;
    info!(
        "logged in to {}:{} as {}",
        join.server_address, join.server_port, profile.username
    );
    Ok(LoginFinished {
        connection: into_connection(io, &join, endpoint),
        profile,
    })
}

fn into_connection<S: ByteStream>(
    io: PacketIo<S>,
    join: &Join,
    endpoint: &'static EndpointProfile,
) -> RawConnection {
    io.into_raw_connection(
        Peer::Known(join.remote_addr),
        endpoint,
        Inbound::FromServer,
        Identity,
        None,
        Framing::default(),
    )
}

async fn collect<S: ByteStream>(
    io: &mut PacketIo<S>,
    join: &Join,
) -> Result<Configuration, JoinError> {
    let vanilla_pack = if join.holds_vanilla_pack {
        VanillaPack::Held
    } else {
        VanillaPack::Absent
    };
    let failed = JoinError::Configuration;
    write_first_configuration_packets(io, join.view_distance);
    io.flush().await.map_err(|error| failed(error.into()))?;
    let mut collected = Configuration::default();
    let mut cookies = Cookies::default();
    loop {
        let (id, body) = io.recv_frame().await.map_err(failed)?;
        if id == ClientboundCodeOfConduct::ID {
            return Err(JoinError::CodeOfConduct);
        }
        let step = collected
            .read(id, &body, vanilla_pack, &mut cookies, io)
            .map_err(failed)?;
        io.flush().await.map_err(|error| failed(error.into()))?;
        match step {
            ConfigurationStep::Pending => {}
            ConfigurationStep::Finished(configuration) => return Ok(configuration),
            ConfigurationStep::Refused(reason) => return Err(JoinError::Kicked(reason)),
        }
    }
}

pub async fn log_in<S: ByteStream>(
    io: &mut PacketIo<S>,
    join: &Join,
) -> Result<LoggedIn, JoinError> {
    let Some(endpoint) = EndpointProfile::of(join.protocol_version) else {
        return Err(JoinError::UnknownProtocol(join.protocol_version));
    };
    let switch_mode = endpoint.switch_mode();
    io.send_packet(&ServerboundHandshake {
        protocol_version: VarInt(join.protocol_version),
        server_address: Bounded(join.server_address.as_str()),
        server_port: join.server_port,
        intent: Intent::Login,
    })
    .await?;
    io.send_packet(&ServerboundHello {
        username: Bounded(join.username.as_str()),
        profile_id: join.profile_id,
    })
    .await?;

    let mut keys: Option<StreamKeyPair> = None;
    let profile = loop {
        let (id, body) = io.recv_frame().await?;
        if id == ClientboundLoginDisconnect::ID {
            let packet = decode_body::<ClientboundLoginDisconnect>(&body)?;
            let reason = packet
                .reason
                .0
                .parse()
                .unwrap_or_else(|_| Text::plain(packet.reason.0.to_owned()));
            return Err(JoinError::Refused(reason));
        } else if id == ClientboundKey::ID {
            if io.cipher_inbound_is_on() || keys.is_some() {
                return Err(JoinError::SecondKeyExchange);
            }
            match endpoint.key_form() {
                KeyForm::Rsa => rsa_key_exchange(io, join, &body).await?,
                KeyForm::X25519 => {
                    keys = Some(x25519_key_exchange(io, join, endpoint, &body).await?);
                }
            }
        } else if id == ClientboundApplyOptions::ID && switch_mode == SwitchMode::Acknowledged {
            let options = decode_body::<ClientboundApplyOptions>(&body)?.options;
            io.apply_options(options, &ServerboundOptionsApplied, keys.as_ref())
                .await?;
        } else if id == LoginCompression::ID {
            let threshold =
                CompressionThreshold(decode_body::<LoginCompression>(&body)?.threshold.0);
            io.compression_announced(threshold, switch_mode);
        } else if id == ClientboundLoginFinished::ID {
            let (profile, options) = match switch_mode {
                SwitchMode::Immediate if endpoint.protocol() < PROTOCOL_26_2 => {
                    let profile: GameProfile = decode_named(&body, ClientboundLoginFinished::NAME)?;
                    (profile, OptionFlags::new())
                }
                SwitchMode::Immediate => (
                    decode_body::<login_26_3::ClientboundLoginFinished>(&body)?.profile,
                    OptionFlags::new(),
                ),
                SwitchMode::Acknowledged => {
                    let packet = decode_body::<ClientboundLoginFinished>(&body)?;
                    (packet.profile, packet.options)
                }
            };
            let profile = ServerProfile {
                id: profile.id,
                username: profile.username.0.to_owned(),
            };
            io.apply_options(options, &ServerboundLoginAcknowledged, keys.as_ref())
                .await?;
            break profile;
        } else if id == login::ClientboundCookieRequest::ID {
            let request = decode_body::<login::ClientboundCookieRequest>(&body)?.0;
            io.send_packet(&login::ServerboundCookieResponse(CookieResponse {
                key: request.key,
                payload: None,
            }))
            .await?;
        } else {
            return Err(JoinError::UnexpectedPacket(id));
        }
    };
    Ok(LoggedIn { profile, endpoint })
}

async fn rsa_key_exchange<S: ByteStream>(
    io: &mut PacketIo<S>,
    join: &Join,
    body: &[u8],
) -> Result<(), JoinError> {
    let hello = decode_body::<login_26_3::ClientboundHello>(body)?;
    let challenge: [u8; 4] = hello
        .verify_token
        .try_into()
        .map_err(|_| JoinError::ChallengeLength(hello.verify_token.len()))?;
    let mut secret = [0u8; 16];
    let encrypted = {
        let mut rng = rand::rng();
        rng.fill_bytes(&mut secret);
        EncryptedKeyExchange::encrypt(hello.public_key, &mut rng, &secret, &challenge)?
    };
    if hello.authenticate {
        let hash = server_hash(hello.server_id.0, &secret, hello.public_key)?;
        join_session_server(join, &hash).await?;
    }
    io.send_packet(&login_26_3::ServerboundKey {
        shared_secret: &encrypted.secret,
        verify_token: &encrypted.challenge,
    })
    .await?;
    io.switch_cipher(&StreamKeyPair::shared_secret(secret));
    Ok(())
}

async fn x25519_key_exchange<S: ByteStream>(
    io: &mut PacketIo<S>,
    join: &Join,
    endpoint: &EndpointProfile,
    body: &[u8],
) -> Result<StreamKeyPair, JoinError> {
    let key = decode_body::<ClientboundKey>(body)?;
    let server_key = PublicKey::decode(key.server_key.0)?;
    let pair = X25519KeyPair::generate(&mut rand::rng());
    let secret = pair.agree(&server_key)?;
    let public = pair.public();
    let parameters = LoginParameters {
        protocol_version: u32::try_from(endpoint.protocol())
            .map_err(|_| JoinError::UnknownProtocol(endpoint.protocol()))?,
        salt: key.salt,
        authenticate: key.authenticate,
        name_a: key.server_id.0,
        key_a: &server_key,
        name_b: &join.username,
        key_b: &public,
    };
    let key_set = KeySet::derive(&secret, &parameters);
    let signature = key_set.signature(&parameters);
    if key.authenticate {
        let digest = key_set.authentication_digest(&parameters);
        join_session_server(join, &digest).await?;
    }
    io.send_packet(&ServerboundKey {
        client_key: Bounded(&public.encode()),
        signature,
    })
    .await?;
    let stream = key_set.stream_keys(&signature);
    Ok(StreamKeyPair {
        inbound: stream.server_to_client,
        outbound: stream.client_to_server,
    })
}

async fn join_session_server(join: &Join, server_hash: &str) -> Result<(), JoinError> {
    let result = match &join.online.access_token {
        Some(token) => run_join_call(join, token, server_hash).await,
        None => Err(JoinFailure::InvalidSession),
    };
    match result {
        Ok(()) => Ok(()),
        Err(failure) if join.online.lan_world => {
            warn!(
                "the session server did not confirm the join: {}",
                failure.argument()
            );
            Ok(())
        }
        Err(failure) => Err(JoinError::Refused(login_failed(&failure))),
    }
}

#[cfg(not(target_family = "wasm"))]
async fn run_join_call(
    join: &Join,
    token: &AccessToken,
    server_hash: &str,
) -> Result<(), JoinFailure> {
    let call = join.online.join_call;
    let session = join.online.session.clone();
    let access_token = token.0.clone();
    let server_hash = server_hash.to_owned();
    let profile_id = join.profile_id;
    tokio::task::spawn_blocking(move || {
        call(
            &session,
            &JoinRequest {
                url: DEFAULT_JOIN_URL,
                client_version: VERSION.id,
                access_token: &access_token,
                profile_id,
                server_hash: &server_hash,
            },
        )
    })
    .await
    .unwrap_or(Err(JoinFailure::ServersUnavailable))
}

#[cfg(target_family = "wasm")]
async fn run_join_call(
    _join: &Join,
    _token: &AccessToken,
    _server_hash: &str,
) -> Result<(), JoinFailure> {
    classify_join(Err(NotCompleted))
}

pub(crate) fn write_first_configuration_packets(out: &mut impl WritePacket, view_distance: u8) {
    out.write_packet(&ServerboundCustomPayload::from(ServerboundPayload::Brand(
        Brand {
            brand: identity::BRAND,
        },
    )));
    out.write_packet(&ServerboundCustomPayload::from(
        ServerboundPayload::ModList(ModList(vec![(
            identity::MOD_ENTRY,
            PropertyMap(vec![(identity::COMMIT_PROPERTY, identity::COMMIT_HASH)]),
        )])),
    ));
    out.write_packet(&ServerboundClientInformation(client_information(
        view_distance,
    )));
}

#[must_use]
pub fn client_information(view_distance: u8) -> ClientInformation<'static> {
    ClientInformation {
        locale: "en_us",
        view_distance,
        chat_mode: ChatMode::Enabled,
        chat_colors: true,
        displayed_skin_parts: DisplayedSkinParts::from_bits(0x7f),
        main_arm: MainArm::Right,
        enable_text_filtering: false,
        allow_server_listings: true,
        particle_status: ParticleStatus::All,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VanillaPack {
    Held,
    Absent,
}

#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Cookies(HashMap<ResourceLocationBuf, Box<[u8]>>);

impl Cookies {
    fn store(&mut self, cookie: ClientboundStoreCookie<'_>) {
        self.0.insert(cookie.key.into(), cookie.payload.0.into());
    }

    fn answer<'a>(&'a self, request: CookieRequest<'a>) -> CookieResponse<'a> {
        let payload = self.0.get(&ResourceLocationBuf::from(request.key));
        CookieResponse {
            key: request.key,
            payload: payload.map(|payload| Bounded(&**payload)),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Configuration {
    pub registry_data: Vec<Bytes>,
    pub tags: Vec<Bytes>,
    pub enabled_features: Option<EnabledFeatures>,
    pub vanilla_known: bool,
}

#[must_use]
#[derive(Clone, Debug, PartialEq)]
pub enum ConfigurationStep {
    Pending,
    Finished(Configuration),
    Refused(Text),
}

impl Configuration {
    pub fn read<W: WritePacket>(
        &mut self,
        id: i32,
        body: &Bytes,
        vanilla_pack: VanillaPack,
        cookies: &mut Cookies,
        out: &mut W,
    ) -> Result<ConfigurationStep, PacketIoError>
    where
        PacketIoError: From<W::Error>,
    {
        if id == ClientboundSelectKnownPacks::ID {
            let offer = decode_body::<ClientboundSelectKnownPacks>(body)?;
            let vanilla = KnownPack::core(VERSION.id);
            let known_packs =
                if vanilla_pack == VanillaPack::Held && offer.known_packs.contains(&vanilla) {
                    vec![vanilla]
                } else {
                    Vec::new()
                };
            self.vanilla_known = !known_packs.is_empty();
            out.write_packet_fallible(&ServerboundSelectKnownPacks { known_packs })?;
        } else if id == ClientboundRegistryData::ID {
            self.registry_data.push(body.clone());
        } else if id == ClientboundUpdateEnabledFeatures::ID {
            let update = decode_body::<ClientboundUpdateEnabledFeatures>(body)?;
            let flags = update.features.into_iter().map(ResourceLocationBuf::from);
            self.enabled_features = Some(flags.collect());
        } else if id == ClientboundUpdateTags::ID {
            self.tags.push(body.clone());
        } else if id == ClientboundKeepAlive::ID {
            let keep_alive = decode_body::<ClientboundKeepAlive>(body)?;
            out.write_packet_fallible(&ServerboundKeepAlive(KeepAlive {
                payload: keep_alive.0.payload,
            }))?;
        } else if id == ClientboundPing::ID {
            let ping = decode_body::<ClientboundPing>(body)?;
            out.write_packet_fallible(&ServerboundPong(Pong {
                payload: ping.0.payload,
            }))?;
        } else if id == ClientboundStoreCookie::ID {
            cookies.store(decode_body::<ClientboundStoreCookie>(body)?);
        } else if id == ClientboundCookieRequest::ID {
            let request = decode_body::<ClientboundCookieRequest>(body)?.0;
            out.write_packet_fallible(&ServerboundCookieResponse(cookies.answer(request)))?;
        } else if id == ClientboundResourcePackPush::ID {
            let pack = decode_body::<ClientboundResourcePackPush>(body)?;
            out.write_packet_fallible(&ServerboundResourcePack(ResourcePack {
                id: pack.id,
                status: ResourcePackStatus::Declined,
            }))?;
        } else if id == ClientboundFinishConfiguration::ID {
            decode_body::<ClientboundFinishConfiguration>(body)?;
            return Ok(ConfigurationStep::Finished(std::mem::take(self)));
        } else if id == ClientboundDisconnect::ID {
            let disconnect = decode_body::<ClientboundDisconnect>(body)?;
            let reason = disconnect.reason.to_text();
            return Ok(ConfigurationStep::Refused(
                reason.map_err(BodyError::of::<ClientboundDisconnect>)?,
            ));
        }
        Ok(ConfigurationStep::Pending)
    }
}

#[cfg(test)]
#[cfg(not(target_family = "wasm"))]
mod tests {
    use super::*;
    use bytes::BytesMut;
    use mcrs_minecraft_protocol::decode::PacketDecoder;
    use mcrs_minecraft_protocol::status::StatusResponse;
    use mcrs_minecraft_protocol::{PacketEncoder, PacketError};
    use mcrs_minecraft_resource::rl;
    use mcrs_minecraft_wire::{Decode, Encode};
    use std::borrow::Cow;
    use std::time::Duration;

    const UNCOMPRESSED: CompressionThreshold = CompressionThreshold(-1);

    struct Written(PacketEncoder);

    impl WritePacket for Written {
        type Error = PacketError;

        fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), PacketError>
        where
            P: Packet + Encode,
        {
            self.0.append_packet(packet, UNCOMPRESSED)
        }
    }

    #[test]
    fn the_client_sends_brand_then_mod_list_then_client_information() {
        let mut written = Written(PacketEncoder::new());
        write_first_configuration_packets(&mut written, 11);
        let mut decoder = PacketDecoder::new();
        decoder.queue_bytes(BytesMut::from(written.0.framed()));
        let frames: Vec<_> =
            std::iter::from_fn(|| decoder.try_next_packet(UNCOMPRESSED).unwrap()).collect();

        let ids: Vec<i32> = frames.iter().map(|frame| frame.id).collect();
        assert_eq!(
            ids,
            [
                ServerboundCustomPayload::ID,
                ServerboundCustomPayload::ID,
                ServerboundClientInformation::ID
            ]
        );

        let ServerboundPayload::Brand(brand) =
            ServerboundPayload::decode(&mut &frames[0].body[..]).unwrap()
        else {
            panic!("the first payload is not a brand");
        };
        assert_eq!(brand.brand, identity::BRAND);

        let ServerboundPayload::ModList(ModList(entries)) =
            ServerboundPayload::decode(&mut &frames[1].body[..]).unwrap()
        else {
            panic!("the second payload is not a mod list");
        };
        assert_eq!(entries.len(), 1);
        let (id, properties) = &entries[0];
        assert_eq!(*id, identity::MOD_ENTRY);
        assert_eq!(properties.0.len(), 1);
        assert_eq!(properties.0[0].0, identity::COMMIT_PROPERTY);
        assert_eq!(properties.0[0].1, identity::COMMIT_HASH);

        let information = ClientInformation::decode(&mut &frames[2].body[..]).unwrap();
        assert_eq!(information.view_distance, 11);
    }

    fn join_request(address: SocketAddr) -> Join {
        Join {
            server_address: "127.0.0.1".to_owned(),
            server_port: address.port(),
            remote_addr: address,
            username: "Steve".to_owned(),
            profile_id: Uuid::nil(),
            protocol_version: VERSION.protocol_version,
            view_distance: 8,
            holds_vanilla_pack: false,
            online: OnlineLogin::default(),
        }
    }

    fn login_finished() -> ClientboundLoginFinished<'static> {
        ClientboundLoginFinished {
            profile: GameProfile {
                id: Uuid::nil(),
                username: Bounded("Steve"),
                properties: Cow::default(),
            },
            session_id: Uuid::nil(),
            options: OptionFlags::new(),
        }
    }

    async fn served<T>(
        server: impl AsyncFnOnce(&mut PacketIo<tokio::net::TcpStream>) -> T,
    ) -> (T, Result<Joined, JoinError>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let serving = async {
            let mut io = PacketIo::new(listener.accept().await.unwrap().0);
            io.recv_frame().await.unwrap();
            io.recv_frame().await.unwrap();
            (server(&mut io).await, io)
        };
        let joining = async {
            join(
                PacketIo::connect(address).await.unwrap(),
                join_request(address),
            )
            .await
        };
        let ((answers, _io), joined) = tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(serving, joining)
        })
        .await
        .unwrap();
        (answers, joined)
    }

    #[test]
    fn a_cookie_request_during_the_login_is_answered_without_a_payload() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let key = rl!("mcrs:k");
        let (answer, joined) = runtime.block_on(served(async |io| {
            io.send_packet(&login::ClientboundCookieRequest(CookieRequest {
                key: rl!("mcrs:k"),
            }))
            .await
            .unwrap();
            let answer = io.recv_frame().await.unwrap();
            io.send_packet(&login_finished()).await.unwrap();
            io.send_packet(&ClientboundFinishConfiguration)
                .await
                .unwrap();
            answer
        }));
        joined.unwrap();
        assert_eq!(answer.0, login::ServerboundCookieResponse::ID);
        assert_eq!(
            CookieResponse::decode(&mut &answer.1[..]).unwrap(),
            CookieResponse { key, payload: None }
        );
    }

    #[test]
    fn a_join_without_a_host_refuses_the_code_of_conduct() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let ((), joined) = runtime.block_on(served(async |io| {
            io.send_packet(&login_finished()).await.unwrap();
            io.send_packet(&ClientboundCodeOfConduct { text: "Be kind" })
                .await
                .unwrap();
        }));
        assert!(matches!(joined, Err(JoinError::CodeOfConduct)));
    }

    #[test]
    fn an_acknowledged_switch_login_compresses_each_direction_at_its_own_boundary() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let mut io = PacketIo::new(listener.accept().await.unwrap().0);
                let handshake = io.recv_packet::<ServerboundHandshake>().await.unwrap();
                assert_eq!(
                    handshake.protocol_version.0,
                    mcrs_minecraft_core::VERSION.protocol_version
                );
                io.recv_frame().await.unwrap();
                io.send_packet(&LoginCompression {
                    threshold: VarInt(256),
                })
                .await
                .unwrap();
                io.send_packet(&ClientboundLoginFinished {
                    options: OptionFlags::new().with_compression(true),
                    ..login_finished()
                })
                .await
                .unwrap();
                let (id, _) = io.recv_frame().await.unwrap();
                assert_eq!(
                    id,
                    ServerboundLoginAcknowledged::ID,
                    "an uncompressed acknowledgement"
                );
                io.compression_announced(CompressionThreshold(256), SwitchMode::Immediate);
                io.send_packet(&ClientboundFinishConfiguration)
                    .await
                    .unwrap();
                loop {
                    let (id, _) = io.recv_frame().await.unwrap();
                    if id == ServerboundFinishConfiguration::ID {
                        break io;
                    }
                }
            });

            let io = PacketIo::connect(address).await.unwrap();
            let Joined {
                mut connection,
                profile,
                ..
            } = join(io, join_request(address)).await.unwrap();
            assert_eq!(profile.username, "Steve");
            let mut server = server.await.unwrap();

            let json = "a".repeat(1000);
            let large = StatusResponse { json: &json };
            connection.write_packet_fallible(&large).unwrap();
            connection.flush().unwrap();
            let (id, body) = server.recv_frame().await.unwrap();
            assert_eq!((id, body.len()), (StatusResponse::ID, 1002));

            server.send_packet(&large).await.unwrap();
            let received = tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if let Some(packet) = connection.try_recv().unwrap() {
                        return packet;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(
                (received.id, received.payload.len()),
                (StatusResponse::ID, 1002)
            );
        });
    }
}
