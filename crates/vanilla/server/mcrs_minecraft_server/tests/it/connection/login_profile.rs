use crate::support::{test_item_table, test_registries};
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{IntoSystem, Query, ResMut, System};
use bytes::BytesMut;
use mcrs_minecraft_core::{MainArm, VERSION};
use mcrs_minecraft_engine_access::{
    BanEntry, BanList, EditBans, EditWhitelist, Whitelist, WhitelistEntry,
};
use mcrs_minecraft_engine_bridge::{
    BridgeFrames, DimInputs, DisconnectProtocolPlugin, HostAnchorRef, OutboundQueue,
    PendingConnections, run_pending_flush,
};
use mcrs_minecraft_engine_bus::{DisconnectCause, OutboundPlayerPacket, PacketTarget};
use mcrs_minecraft_engine_channel::{DimClosed, JoinPose, JoinPrepared, ShutdownRequest, ToDim};
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_connection::run_event_loop;
use mcrs_minecraft_engine_connection::server_side_connection_event::{Login, LoginRefusal};
use mcrs_minecraft_engine_connection::{ConnectionBuffers, ServerSideConnection, TickWake, Woken};
use mcrs_minecraft_engine_dimension::{RunningDimensions, WorldSave};
use mcrs_minecraft_engine_edge::{forget_departures, receive_dim_lifecycle};
use mcrs_minecraft_engine_login::configuration::ConfigurationStatePlugin;
use mcrs_minecraft_engine_login::login::LoginPlugin;
use mcrs_minecraft_engine_login::{ConfigurationStep, LoginState};
use mcrs_minecraft_engine_login::{ServerProfile, ShutdownPlugin};
use mcrs_minecraft_engine_packet_events::PacketDispatcher;
use mcrs_minecraft_engine_player_flow::PlayerPersistencePlugin;
use mcrs_minecraft_engine_session::{Place, PlayerSession, Session, SessionPlacement};
use mcrs_minecraft_engine_shared::{
    GameProfile, InboundPlayerDespawn, OpList, OpListEntry, WorldHost,
};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_item_registries::registry_names::SetForm;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_nbt::{Compound, TagRef};
use mcrs_minecraft_network::Peer;
use mcrs_minecraft_network::ReceivedPacket;
use mcrs_minecraft_network::{InboundSender, OutboundReceiver};
use mcrs_minecraft_network_server::{BungeeCordTrust, ForwardedIdentity, ForwardingSecret};
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::client_information::ClientInformation;
use mcrs_minecraft_protocol::client_information::{ChatMode, DisplayedSkinParts, ParticleStatus};
use mcrs_minecraft_protocol::configuration;
use mcrs_minecraft_protocol::configuration::{
    ServerboundClientInformation, ServerboundFinishConfiguration,
};
use mcrs_minecraft_protocol::decode::PacketDecoder;
use mcrs_minecraft_protocol::frame::PacketFrame;
use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::login::{
    ClientboundLoginDisconnect, ClientboundLoginFinished, CustomQuery, LoginCompression,
    OptionFlags,
};
use mcrs_minecraft_protocol::login::{
    ServerboundCustomQueryAnswer, ServerboundHello, ServerboundLoginAcknowledged,
};
use mcrs_minecraft_protocol::uuid::{Uuid, uuid};
use mcrs_minecraft_protocol::{
    Bounded, CompressionThreshold, Decode, Encode, Packet, RawBytes, VarInt, WritePacket,
};
use mcrs_minecraft_protocol::{EndpointProfile, PROTOCOL_26_3, SwitchMode};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_save::{PlayerDat, write_player_dat};
use mcrs_minecraft_text::{Color, ItemHover, Style, Text};
use mcrs_minecraft_vanilla_access::AccessPlugin;
use mcrs_minecraft_vanilla_chat::{
    JoinAnnouncement, JoinAnnouncerPlugin, LeaveAnnouncement, LeaveAnnouncerPlugin,
};
use smallvec::SmallVec;
use std::path::Path;
use std::slice;
use std::time::{Duration, Instant};

use crate::host_app::session_of;
use crate::mock_connection;
use crate::support::{self, chats};

const OPERATOR: Uuid = Uuid::from_u128(0x0bad_cafe_0000_4000_8000_0000_0000_0001);

const STEVE: Uuid = uuid!("5627dd98-e6be-3c21-b8a8-e92344183641");
const GUEST: Uuid = uuid!("404198aa-cc64-3021-9fdf-8766c0d0096c");

fn server(host: Option<WorldHost>) -> App {
    let mut app = App::new();
    app.insert_resource(LoginMode::Offline);
    app.add_plugins(LoginPlugin::default());
    app.add_plugins(AccessPlugin::default());
    app.init_resource::<mcrs_minecraft_engine_connection::BridgeTelemetry>();
    app.init_resource::<mcrs_minecraft_engine_session::PlayerSessionCounter>();
    app.init_resource::<mcrs_minecraft_engine_session::SessionAnchors>();
    app.add_message::<InboundPlayerDespawn>();
    app.add_message::<OutboundPlayerPacket>();
    app.init_resource::<DimInputs>();
    app.init_resource::<RunningDimensions>();
    app.init_resource::<BridgeFrames>();
    app.init_resource::<mcrs_minecraft_engine_connection::TickWake>();
    app.init_resource::<PendingConnections>();
    app.register_required_components::<ServerSideConnection, OutboundQueue>();
    app.add_plugins(DisconnectProtocolPlugin);
    if let Some(host) = host {
        app.insert_resource(host);
    }
    app
}

fn server_tick(app: &mut App) {
    app.world_mut().resource_mut::<BirthClock>().0 += 1;
    app.update();
}

struct Client {
    connection: Entity,
    outgoing: OutboundReceiver,
    _inbound: InboundSender,
    decoder: PacketDecoder,
    compression: CompressionThreshold,
    switch_mode: SwitchMode,
    in_login: bool,
}

impl Client {
    fn received(&mut self, app: &mut App) -> Vec<PacketFrame> {
        run_pending_flush(app.world_mut());
        if let Some(mut con) = app
            .world_mut()
            .get_mut::<ServerSideConnection>(self.connection)
        {
            con.raw.flush().unwrap();
        }
        while let Ok(blob) = self.outgoing.try_recv() {
            self.decoder.queue_bytes(BytesMut::from(&blob[..]));
        }
        std::iter::from_fn(|| {
            let frame = self.decoder.try_next_packet(self.compression).unwrap()?;
            if !self.in_login {
                return Some(frame);
            }
            self.in_login = frame.id != ClientboundLoginFinished::ID;
            if frame.id == LoginCompression::ID && self.switch_mode == SwitchMode::Immediate {
                let packet = LoginCompression::decode(&mut &frame.body[..]).unwrap();
                self.compression = CompressionThreshold(packet.threshold.0);
            }
            Some(frame)
        })
        .collect()
    }
}

fn connect(app: &mut App) -> Client {
    connect_with(app, EndpointProfile::of(PROTOCOL_26_3).unwrap())
}

fn connect_from(app: &mut App, address: &str) -> Client {
    let client = connect(app);
    app.world_mut()
        .get_mut::<ServerSideConnection>(client.connection)
        .unwrap()
        .raw
        .set_peer(Peer::Known(address.parse().unwrap()));
    client
}

fn connect_with(app: &mut App, profile: &'static EndpointProfile) -> Client {
    connect_in(app, profile, ConnectionState::Login)
}

fn connect_in(app: &mut App, profile: &'static EndpointProfile, state: ConnectionState) -> Client {
    let (raw, mut outgoing, inbound) = mock_connection::make_mock_raw_connection_full();
    let mut raw = raw.with_profile(profile);
    mock_connection::bring_client_to(state, &mut raw, &mut outgoing);
    let connection = app
        .world_mut()
        .spawn((ServerSideConnection { raw: Box::new(raw) }, state))
        .id();
    Client {
        connection,
        outgoing,
        _inbound: inbound,
        decoder: PacketDecoder::new(),
        compression: CompressionThreshold::default(),
        switch_mode: profile.switch_mode(),
        in_login: state == ConnectionState::Login,
    }
}

fn enter_play(app: &mut App, client: &mut Client) {
    let mut connection = app.world_mut().entity_mut(client.connection);
    connection
        .get_mut::<ServerSideConnection>()
        .expect("the client is connected")
        .raw
        .writer(&mut ConnectionBuffers::default())
        .write_packet(&configuration::ClientboundFinishConfiguration);
    connection.insert(ConnectionState::Game);
    assert_eq!(
        ids(&client.received(app)),
        [configuration::ClientboundFinishConfiguration::ID]
    );
}

fn hello(app: &mut App, username: &str, profile_id: Uuid) -> GameProfile {
    let client = connect(app);
    send_hello(app, &client, username, profile_id);
    app.world()
        .get::<GameProfile>(client.connection)
        .expect("the hello is accepted")
        .clone()
}

fn send_hello(app: &mut App, client: &Client, username: &str, profile_id: Uuid) {
    send(
        app,
        client,
        &ServerboundHello {
            username: Bounded(username),
            profile_id,
        },
    );
}

fn send<P: Encode + Packet>(app: &mut App, client: &Client, packet: &P) {
    let mut data = Vec::new();
    packet.encode(&mut data).unwrap();
    let trigger = PacketDispatcher::serverbound()
        .with_play(mcrs_minecraft_engine_edge::GAME_SERVERBOUND)
        .dispatch_for(EndpointProfile::NATIVE, P::STATE, P::ID, &data)
        .unwrap()
        .unwrap();
    trigger.raise(app.world_mut().commands(), client.connection, data.into());
    app.world_mut().flush();
}

fn dimension(app: &mut App) -> Entity {
    let dim = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<DimInputs>().insert(dim);
    dim
}

fn last_despawn(app: &App, dim: Entity) -> Option<InboundPlayerDespawn> {
    app.world()
        .resource::<DimInputs>()
        .control(dim)
        .iter()
        .rev()
        .find_map(|message| match message {
            ToDim::Despawn(despawn) => Some(despawn.clone()),
            _ => None,
        })
}

fn anchor(app: &App, client: &Client) -> Entity {
    app.world()
        .get::<HostAnchorRef>(client.connection)
        .expect("the login is accepted")
        .0
}

fn sessions_under(app: &mut App, id: Uuid) -> Vec<Entity> {
    app.world_mut()
        .query::<(Entity, &GameProfile, &Session)>()
        .iter(app.world())
        .filter(|(_, profile, _)| profile.id == id)
        .map(|(anchor, ..)| anchor)
        .collect()
}

fn connected(app: &App, client: &Client) -> bool {
    app.world()
        .get::<ServerSideConnection>(client.connection)
        .is_some()
}

fn ids(frames: &[PacketFrame]) -> Vec<i32> {
    frames.iter().map(|frame| frame.id).collect()
}

fn duplicate_login() -> Text {
    Text::translate("multiplayer.disconnect.duplicate_login", Vec::new())
}

fn login_disconnect_reason(frames: &[PacketFrame]) -> serde_json::Value {
    let [frame] = frames else {
        panic!("{frames:?}");
    };
    assert_eq!(frame.id, ClientboundLoginDisconnect::ID);
    let packet = ClientboundLoginDisconnect::decode(&mut &frame.body[..]).unwrap();
    serde_json::from_str(packet.reason.0).unwrap()
}

#[test]
fn a_hello_plays_under_the_offline_id_of_its_name_whatever_id_it_carries() {
    let mut app = server(None);
    let claimed = hello(&mut app, "Steve", OPERATOR);
    let other = hello(&mut app, "Steve", Uuid::new_v4());
    assert_eq!(claimed.id, STEVE);
    assert_eq!(other.id, claimed.id);
    assert_ne!(claimed.id, OPERATOR);
    assert_eq!(claimed.username, "Steve");
}

#[test]
fn an_acknowledged_switch_login_compresses_only_after_the_acknowledgement() {
    let mut app = server(None);
    let mut client = connect_with(&mut app, EndpointProfile::NATIVE);
    send_hello(&mut app, &client, "Steve", Uuid::new_v4());
    let frames = client.received(&mut app);
    assert_eq!(
        ids(&frames),
        [LoginCompression::ID, ClientboundLoginFinished::ID]
    );
    let finished = ClientboundLoginFinished::decode(&mut &frames[1].body[..]).unwrap();
    assert_eq!(finished.options, OptionFlags::new().with_compression(true));

    send(&mut app, &client, &ServerboundLoginAcknowledged);
    let reason = "a".repeat(1000);
    let large = ClientboundLoginDisconnect {
        reason: Bounded(&reason),
    };
    let mut con = app
        .world_mut()
        .get_mut::<ServerSideConnection>(client.connection)
        .unwrap();
    con.raw
        .writer(&mut ConnectionBuffers::default())
        .write_packet(&large);
    con.raw.flush().unwrap();
    let mut wire = BytesMut::from(&client.outgoing.try_recv().unwrap()[..]);
    let frame = mcrs_minecraft_protocol::frame::split_frame(&mut wire).unwrap();
    let mut uncompressed = Vec::new();
    large.encode_with_id(&mut uncompressed).unwrap();
    assert_eq!(
        VarInt::decode(&mut &frame[..]).unwrap().0 as usize,
        uncompressed.len()
    );
}

#[test]
fn switch_login_timeout_after_login_finished_closes_without_packet() {
    let mut app = server(None);
    let mut client = connect_with(&mut app, EndpointProfile::NATIVE);
    send_hello(&mut app, &client, "Steve", Uuid::new_v4());
    client.received(&mut app);

    for _ in 0..=600 {
        server_tick(&mut app);
    }
    assert!(!connected(&app, &client));
    assert!(client.received(&mut app).is_empty());
}

#[test]
fn only_a_loopback_peer_plays_under_the_host_id() {
    let host = WorldHost {
        name: "Host".to_owned(),
        id: OPERATOR,
    };
    let mut app = server(Some(host.clone()));

    let owner = hello(&mut app, "hOST", Uuid::new_v4());
    assert_eq!((owner.id, owner.username.as_str()), (host.id, "Host"));

    let guest = hello(&mut app, "Guest", host.id);
    assert_eq!(guest.id, GUEST);

    for name in ["Host", "hOST"] {
        let mut remote = connect_from(&mut app, "192.168.1.20:40000");
        send_hello(&mut app, &remote, name, host.id);
        assert!(
            !connected(&app, &remote),
            "{name}: a remote peer never plays under the host name"
        );
        assert_eq!(
            login_disconnect_reason(&remote.received(&mut app)),
            serde_json::json!({"translate": "multiplayer.disconnect.unverified_username"}),
            "{name}"
        );
    }
}

#[test]
fn a_hello_under_a_name_the_game_refuses_is_disconnected_with_its_reason() {
    let mut app = server(None);
    for name in ["St eve", "Stеve", "Steve\n", "§cSteve"] {
        let mut client = connect(&mut app);
        send_hello(&mut app, &client, name, Uuid::new_v4());

        assert!(
            app.world().get_entity(client.connection).is_err(),
            "{name:?} is still connected"
        );
        let received = client.received(&mut app);
        let [frame] = received.as_slice() else {
            panic!("{name:?}: {received:?}");
        };
        assert_eq!(frame.id, ClientboundLoginDisconnect::ID, "{name:?}");
        let packet = ClientboundLoginDisconnect::decode(&mut &frame.body[..]).unwrap();
        let reason: serde_json::Value = serde_json::from_str(packet.reason.0).unwrap();
        assert_eq!(
            reason,
            serde_json::json!({
                "translate": "disconnect.genericReason",
                "with": [
                    "Internal Exception: java.lang.IllegalStateException: Invalid characters in username"
                ],
            }),
            "{name:?}"
        );
    }
}

#[test]
fn login_err_002_a_login_acknowledged_before_login_finished_is_disconnected() {
    let mut app = server(None);
    let mut client = connect(&mut app);
    send(&mut app, &client, &ServerboundLoginAcknowledged);

    assert!(!connected(&app, &client));
    let received = client.received(&mut app);
    let [frame] = received.as_slice() else {
        panic!("{received:?}");
    };
    assert_eq!(frame.id, ClientboundLoginDisconnect::ID);
    let packet = ClientboundLoginDisconnect::decode(&mut &frame.body[..]).unwrap();
    let reason: serde_json::Value = serde_json::from_str(packet.reason.0).unwrap();
    assert_eq!(
        reason,
        serde_json::json!({
            "translate": "disconnect.genericReason",
            "with": ["Internal Exception: unexpected login_acknowledged"],
        })
    );
}

#[test]
fn a_hello_under_an_empty_name_is_accepted_as_in_the_game() {
    let mut app = server(None);
    assert_eq!(hello(&mut app, "", Uuid::new_v4()).username, "");
}

#[test]
fn second_login_ends_first_session_and_plays_once_player_is_saved() {
    let mut app = server(None);
    let dim = dimension(&mut app);

    let mut first = connect(&mut app);
    send_hello(&mut app, &first, "Steve", Uuid::new_v4());
    assert_eq!(
        ids(&first.received(&mut app)),
        [LoginCompression::ID, ClientboundLoginFinished::ID]
    );
    let first_anchor = anchor(&app, &first);
    let first_session = session_of(&app, first_anchor).unwrap();
    enter_play(&mut app, &mut first);
    app.world_mut()
        .entity_mut(first_anchor)
        .insert(SessionPlacement::new(Place::InDim(dim)));

    let mut second = connect(&mut app);
    send_hello(&mut app, &second, "Steve", Uuid::new_v4());

    assert_eq!(
        mock_connection::play_disconnect_reason(&first.received(&mut app)),
        duplicate_login()
    );
    assert!(!connected(&app, &first));
    let Some(despawn) = last_despawn(&app, dim) else {
        panic!("the first player's dimension is not told to let it go");
    };
    assert_eq!(despawn.session, first_session);

    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        ids(&second.received(&mut app)),
        [LoginCompression::ID],
        "the second login finishes before the first player is saved"
    );
    assert_eq!(
        app.world().get::<LoginState>(second.connection),
        Some(&LoginState::AwaitingDeparture)
    );
    assert!(sessions_under(&mut app, STEVE).is_empty());

    forget_departures(app.world_mut(), |departing| {
        departing.dim == dim && departing.session == despawn.session
    });
    app.update();

    assert_eq!(
        ids(&second.received(&mut app)),
        [ClientboundLoginFinished::ID]
    );
    assert!(connected(&app, &second));
    assert_eq!(sessions_under(&mut app, STEVE), [anchor(&app, &second)]);
}

fn announced(app: &mut App) -> Vec<(PacketTarget, mcrs_minecraft_item::Text<Named>)> {
    app.world_mut()
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .drain()
        .filter_map(|packet| {
            let line = chats(slice::from_ref(&packet.data)).pop()?;
            Some((packet.target, line))
        })
        .collect()
}

fn greet_steve_and_hide_guest(mut join: On<JoinAnnouncement>, profiles: Query<&GameProfile>) {
    let Ok(profile) = profiles.get(join.entity) else {
        return;
    };
    if profile.id == STEVE {
        join.message = Some(Text::text("Welcome, Steve"));
        join.audience = PacketTarget::PlayerSet(SmallVec::new());
    } else if profile.id == GUEST {
        join.message = None;
    }
}

fn hide_guest_leave(mut leave: On<LeaveAnnouncement>) {
    if leave.profile.id == GUEST {
        leave.message = None;
    }
}

#[test]
fn an_observer_changes_or_removes_the_join_and_leave_messages() {
    let mut app = server(None);
    app.add_plugins((ConfigurationStatePlugin, PlayerPersistencePlugin));
    app.add_plugins((JoinAnnouncerPlugin, LeaveAnnouncerPlugin));
    app.add_observer(greet_steve_and_hide_guest);
    app.add_observer(hide_guest_leave);
    let dim = dimension(&mut app);
    let alex = Uuid::from_u128(7);
    let line = |key, name: &str, id| {
        let text = Text::translate(key, vec![support::player_display_name(name, id)])
            .styled(Style::new().color(Color::YELLOW));
        (PacketTarget::AllPlayers, text)
    };
    for (name, id, joined, left) in [
        (
            "Alex",
            alex,
            Some(line("multiplayer.player.joined", "Alex", alex)),
            Some(line("multiplayer.player.left", "Alex", alex)),
        ),
        (
            "Steve",
            STEVE,
            Some((
                PacketTarget::PlayerSet(SmallVec::new()),
                Text::text("Welcome, Steve"),
            )),
            Some(line("multiplayer.player.left", "Steve", STEVE)),
        ),
        ("Guest", GUEST, None, None),
    ] {
        let client = finish_configuration(&mut app, dim, name, id);
        send(&mut app, &client, &ServerboundFinishConfiguration);
        app.update();
        assert_eq!(announced(&mut app), Vec::from_iter(joined), "{name} joins");

        app.world_mut()
            .entity_mut(client.connection)
            .remove::<ServerSideConnection>();
        app.world_mut().flush();
        forget_departures(app.world_mut(), |departing| departing.dim == dim);
        assert_eq!(announced(&mut app), Vec::from_iter(left), "{name} leaves");
    }
}

#[test]
fn a_connection_silent_in_login_is_disconnected_after_six_hundred_ticks() {
    let mut app = server(None);
    let mut client = connect(&mut app);

    for _ in 0..600 {
        server_tick(&mut app);
    }
    assert!(connected(&app, &client));

    server_tick(&mut app);
    assert!(!connected(&app, &client));
    assert_eq!(
        login_disconnect_reason(&client.received(&mut app)),
        serde_json::json!({"translate": "multiplayer.disconnect.slow_login"})
    );
}

#[test]
fn shutdown_after_login_finished_disconnects_in_switched_protocol() {
    let mut app = server(None);
    app.add_plugins(ShutdownPlugin);
    let mut client = connect(&mut app);
    send_hello(&mut app, &client, "Steve", Uuid::new_v4());
    client.received(&mut app);

    app.world_mut().write_message(ShutdownRequest);
    app.update();

    let frames = client.received(&mut app);
    let [frame] = &frames[..] else {
        panic!("{frames:?}");
    };
    assert_eq!(frame.id, configuration::ClientboundDisconnect::ID);
    let packet = configuration::ClientboundDisconnect::decode(&mut &frame.body[..]).unwrap();
    assert_eq!(
        packet.reason.to_text().unwrap(),
        Text::translate("multiplayer.disconnect.server_shutdown", Vec::new())
    );
}

#[test]
fn a_login_that_times_out_leaves_the_next_one_waiting_for_the_same_save() {
    let mut app = server(None);
    let dim = dimension(&mut app);

    let mut first = connect(&mut app);
    send_hello(&mut app, &first, "Steve", Uuid::new_v4());
    first.received(&mut app);
    let first_anchor = anchor(&app, &first);
    enter_play(&mut app, &mut first);
    app.world_mut()
        .entity_mut(first_anchor)
        .insert(SessionPlacement::new(Place::InDim(dim)));

    let mut second = connect(&mut app);
    send_hello(&mut app, &second, "Steve", Uuid::new_v4());
    run_pending_flush(app.world_mut());
    assert!(last_despawn(&app, dim).is_some());

    for _ in 0..600 {
        server_tick(&mut app);
    }
    assert!(connected(&app, &second));
    assert_eq!(ids(&second.received(&mut app)), [LoginCompression::ID]);

    server_tick(&mut app);
    assert!(!connected(&app, &second));
    assert_eq!(
        login_disconnect_reason(&second.received(&mut app)),
        serde_json::json!({"translate": "multiplayer.disconnect.slow_login"})
    );

    let mut third = connect(&mut app);
    send_hello(&mut app, &third, "Steve", Uuid::new_v4());
    app.update();
    assert_eq!(ids(&third.received(&mut app)), [LoginCompression::ID]);

    app.add_message::<DimClosed>();
    app.world_mut().write_message(DimClosed { dim });
    receive_dim_lifecycle(app.world_mut());
    app.update();
    assert_eq!(
        ids(&third.received(&mut app)),
        [ClientboundLoginFinished::ID]
    );
    assert_eq!(sessions_under(&mut app, STEVE), [anchor(&app, &third)]);
}

#[test]
fn a_login_under_the_hosts_name_in_another_case_ends_the_hosts_session() {
    let host = WorldHost {
        name: "Host".to_owned(),
        id: OPERATOR,
    };
    let mut app = server(Some(host));

    let mut owner = connect(&mut app);
    send_hello(&mut app, &owner, "Host", Uuid::new_v4());
    assert_eq!(
        ids(&owner.received(&mut app)),
        [LoginCompression::ID, ClientboundLoginFinished::ID]
    );

    enter_play(&mut app, &mut owner);

    let mut guest = connect(&mut app);
    send_hello(&mut app, &guest, "hOST", Uuid::new_v4());

    assert_eq!(
        mock_connection::play_disconnect_reason(&owner.received(&mut app)),
        duplicate_login()
    );
    assert!(!connected(&app, &owner));

    app.update();
    assert_eq!(
        ids(&guest.received(&mut app)),
        [LoginCompression::ID, ClientboundLoginFinished::ID]
    );
    assert_eq!(sessions_under(&mut app, OPERATOR), [anchor(&app, &guest)]);
}

#[test]
fn a_second_login_under_a_name_leaves_a_session_that_is_not_yet_in_the_world() {
    let mut app = server(None);

    let mut first = connect(&mut app);
    send_hello(&mut app, &first, "Steve", Uuid::new_v4());
    first.received(&mut app);

    let mut second = connect(&mut app);
    send_hello(&mut app, &second, "Steve", Uuid::new_v4());

    assert!(first.received(&mut app).is_empty());
    assert!(connected(&app, &first));
    assert_eq!(
        ids(&second.received(&mut app)),
        [LoginCompression::ID, ClientboundLoginFinished::ID]
    );
}

fn finish_configuration(app: &mut App, dim: Entity, username: &str, id: Uuid) -> Client {
    let release = EndpointProfile::of(PROTOCOL_26_3).unwrap();
    let client = connect_in(app, release, ConnectionState::Configuration);
    app.world_mut().entity_mut(client.connection).insert((
        GameProfile {
            id,
            username: username.to_owned(),
            properties: ProfileProperties::default(),
        },
        LoginState::Accepted,
        ConfigurationStep::Preparing,
    ));
    app.world_mut().flush();
    let anchor = anchor(app, &client);
    app.world_mut()
        .get_mut::<SessionPlacement>(anchor)
        .unwrap()
        .set(Place::Preparing(dim));
    let session = session_of(app, anchor).unwrap();
    app.world_mut().write_message(JoinPrepared {
        dim,
        session,
        pose: JoinPose::At(Transform::IDENTITY),
    });
    app.update();
    client
}

#[test]
fn a_session_finishing_configuration_while_another_under_its_id_plays_is_refused() {
    let mut app = server(None);
    app.add_plugins((ConfigurationStatePlugin, PlayerPersistencePlugin));
    let dim = dimension(&mut app);
    let mut clients = [
        finish_configuration(&mut app, dim, "Steve", STEVE),
        finish_configuration(&mut app, dim, "Steve", STEVE),
    ];
    for client in &mut clients {
        assert_eq!(
            ids(&client.received(&mut app)),
            [configuration::ClientboundFinishConfiguration::ID]
        );
    }

    let playing = crate::host_app::session_of(&app, anchor(&app, &clients[0])).unwrap();
    send(&mut app, &clients[0], &ServerboundFinishConfiguration);
    send(&mut app, &clients[1], &ServerboundFinishConfiguration);

    assert_eq!(
        app.world().get::<ConnectionState>(clients[0].connection),
        Some(&ConnectionState::Game)
    );
    assert!(clients[0].received(&mut app).is_empty());
    assert!(app.world().get_entity(clients[1].connection).is_err());
    assert_eq!(
        mock_connection::play_disconnect_reason(&clients[1].received(&mut app)),
        duplicate_login()
    );
    app.update();
    let spawned: Vec<PlayerSession> = app
        .world()
        .resource::<DimInputs>()
        .control(dim)
        .iter()
        .filter_map(|message| match message {
            ToDim::Spawn(spawn) => Some(spawn.session),
            _ => None,
        })
        .collect();
    assert_eq!(spawned, [playing], "only the first client enters the world");
}

fn save_health(save: &Path, id: Uuid, health: f32) {
    let mut root = Compound::new();
    root.insert("Health", health);
    let dat = PlayerDat::new(VERSION.world_version, root);
    write_player_dat(save, id, &dat).unwrap();
}

fn finish_file_read(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(30);
    let woken = app.world().resource::<TickWake>().wait(deadline);
    assert_eq!(woken, Some(Woken::PreGame), "the player file is not read");
    app.update();
}

fn spawned_health(app: &App, dim: Entity, session: PlayerSession) -> Option<f32> {
    let snapshot = app
        .world()
        .resource::<DimInputs>()
        .control(dim)
        .iter()
        .find_map(|message| match message {
            ToDim::Spawn(spawn) if spawn.session == session => Some(&spawn.snapshot),
            _ => None,
        })?;
    match snapshot.get("Health")? {
        TagRef::Float(health) => Some(health),
        _ => None,
    }
}

#[test]
fn login_join_004_a_session_enters_with_the_file_that_a_session_before_it_saved() {
    let save = std::env::temp_dir().join(format!("mcrs-login-reread-{}", Uuid::new_v4()));
    save_health(&save, STEVE, 5.0);
    let mut app = server(None);
    app.add_plugins((ConfigurationStatePlugin, PlayerPersistencePlugin));
    app.insert_resource(WorldSave(save.clone()));
    let dim = dimension(&mut app);
    let [first, second] = [(); 2].map(|()| {
        let client = finish_configuration(&mut app, dim, "Steve", STEVE);
        finish_file_read(&mut app);
        client
    });
    let [first_session, second_session] =
        [&first, &second].map(|client| session_of(&app, anchor(&app, client)).unwrap());

    send(&mut app, &first, &ServerboundFinishConfiguration);
    app.update();
    assert_eq!(spawned_health(&app, dim, first_session), Some(5.0));

    app.world_mut().despawn(first.connection);
    app.update();
    save_health(&save, STEVE, 9.0);
    forget_departures(app.world_mut(), |departing| {
        departing.session == first_session
    });
    while app
        .world()
        .resource::<TickWake>()
        .wait(Instant::now() + Duration::from_millis(20))
        .is_some()
    {}
    send(&mut app, &second, &ServerboundFinishConfiguration);
    app.update();
    finish_file_read(&mut app);

    let entered = spawned_health(&app, dim, second_session);
    let _ = std::fs::remove_dir_all(save);
    assert_eq!(entered, Some(9.0));
}

#[test]
fn a_refusal_at_the_entry_reaches_a_client_without_the_tag_as_the_members() {
    let (tagged, members) = support::sand_as_tag_and_as_members();
    let mut app = server(None);
    app.add_plugins((ConfigurationStatePlugin, PlayerPersistencePlugin));
    app.insert_resource(SetForm::Members);
    app.insert_resource(CurrentRegistries::new(test_registries().clone()));
    app.insert_resource(test_item_table());
    app.add_observer(move |mut login: On<Login>| {
        login.refusal = Some(LoginRefusal {
            cause: DisconnectCause::Kicked,
            reason: tagged.clone(),
        });
    });
    let dim = dimension(&mut app);
    let mut client = finish_configuration(&mut app, dim, "Steve", STEVE);
    client.received(&mut app);

    send(&mut app, &client, &ServerboundFinishConfiguration);

    let frames = client.received(&mut app);
    let [frame] = &frames[..] else {
        panic!("{frames:?}");
    };
    let mut scratch = Vec::new();
    let expected = write_text(&members, &NoNames, &mut scratch).expect("the text encodes");
    assert_eq!(&frame.body[..], expected.as_bytes());
}

#[derive(Resource, Default)]
struct Logins(Vec<Entity>);

#[test]
fn a_configuration_acknowledgement_without_a_request_ends_the_session() {
    let mut app = server(None);
    app.add_plugins((ConfigurationStatePlugin, PlayerPersistencePlugin));
    app.init_resource::<Logins>();
    app.add_observer(|login: On<Login>, mut logins: ResMut<Logins>| logins.0.push(login.entity));
    let dim = dimension(&mut app);
    let mut client = finish_configuration(&mut app, dim, "Steve", STEVE);
    send(&mut app, &client, &ServerboundFinishConfiguration);
    client.received(&mut app);

    send(&mut app, &client, &ServerboundConfigurationAcknowledged);

    assert_eq!(
        mock_connection::play_disconnect_reason(&client.received(&mut app)),
        Text::translate("disconnect.packetError", Vec::new())
    );
    assert!(!connected(&app, &client));
    assert_eq!(app.world().resource::<Logins>().0, [client.connection]);
}

fn frame<P: Encode + Packet>(packet: &P) -> ReceivedPacket {
    let mut body = Vec::new();
    packet.encode(&mut body).unwrap();
    ReceivedPacket {
        timestamp: mcrs_minecraft_network::Instant::now(),
        id: P::ID,
        payload: body.into(),
        verdict: None,
        sources: 1,
    }
}

fn read_sockets(app: &mut App) {
    let mut system = IntoSystem::into_system(run_event_loop);
    system.initialize(app.world_mut());
    let _ = system.run((), app.world_mut());
    system.apply_deferred(app.world_mut());
}

#[test]
fn configuration_frames_sent_with_the_login_acknowledgement_count_no_decode_fault() {
    let mut app = server(None);
    app.insert_resource(
        PacketDispatcher::serverbound().with_play(mcrs_minecraft_engine_edge::GAME_SERVERBOUND),
    );
    let (raw, _outgoing, mut inbound) = mock_connection::make_mock_raw_connection_full();
    let connection = app
        .world_mut()
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            ConnectionState::Login,
        ))
        .id();

    let hello = ServerboundHello {
        username: Bounded("Steve"),
        profile_id: Uuid::new_v4(),
    };
    inbound.try_send(frame(&hello)).unwrap();
    read_sockets(&mut app);
    assert_eq!(
        app.world().get::<LoginState>(connection),
        Some(&LoginState::Accepted)
    );

    inbound
        .try_send(frame(&ServerboundLoginAcknowledged))
        .unwrap();
    inbound
        .try_send(frame(&ServerboundClientInformation(ClientInformation {
            locale: "en_us",
            view_distance: 12,
            chat_mode: ChatMode::Enabled,
            chat_colors: true,
            displayed_skin_parts: DisplayedSkinParts::from_bits(0x7f),
            main_arm: MainArm::Right,
            enable_text_filtering: false,
            allow_server_listings: true,
            particle_status: ParticleStatus::All,
        })))
        .unwrap();
    read_sockets(&mut app);
    read_sockets(&mut app);

    assert_eq!(
        app.world().get::<ConnectionState>(connection),
        Some(&ConnectionState::Configuration)
    );
    let mut socket = app
        .world_mut()
        .get_mut::<ServerSideConnection>(connection)
        .unwrap();
    assert!(matches!(socket.raw.try_recv(), Ok(None)));
    let counts = app.world().resource::<PacketDispatcher>();
    for state in [ConnectionState::Login, ConnectionState::Configuration] {
        let counts = counts.counts_for(EndpointProfile::NATIVE, state).unwrap();
        assert_eq!(
            (counts.failures_total(), counts.unknown()),
            (0, 0),
            "{state:?}"
        );
    }
}

fn bans(test: &str, file: &str) -> BanList {
    let dir = std::env::temp_dir().join(format!("mcrs-bans-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(test);
    std::fs::write(&path, file).unwrap();
    BanList::read(&path)
}

fn steve_ban(fields: &str) -> String {
    format!(r#"[{{"uuid": "{STEVE}", "name": "Steve"{fields}}}]"#)
}

fn refusal(app: &mut App, username: &str) -> serde_json::Value {
    let mut client = connect(app);
    send_hello(app, &client, username, Uuid::new_v4());
    let reason = login_disconnect_reason(&client.received(app));
    assert!(!connected(app, &client));
    reason
}

#[test]
fn ban_join_002_a_ban_refuses_with_its_reason_or_the_default_text() {
    for (test, fields, reason) in [
        (
            "ban_join_002_default",
            "",
            serde_json::json!({"translate": "multiplayer.disconnect.banned.reason.default"}),
        ),
        (
            "ban_join_002_reason",
            r#", "reason": "griefing the spawn""#,
            serde_json::json!("griefing the spawn"),
        ),
    ] {
        let mut app = server(None);
        app.insert_resource(bans(test, &steve_ban(fields)));
        assert_eq!(
            refusal(&mut app, "Steve"),
            serde_json::json!({
                "translate": "multiplayer.disconnect.banned.reason",
                "with": [reason],
            }),
            "{test}"
        );
    }
}

#[test]
fn ban_join_001_the_profile_id_decides_and_not_the_name() {
    let mut app = server(None);
    app.insert_resource(bans(
        "ban_join_001",
        &format!(
            r#"[{{"uuid": "{STEVE}", "name": "Other", "reason": "by id"}},
                {{"uuid": "{OPERATOR}", "name": "Guest"}}]"#
        ),
    ));
    assert_eq!(
        refusal(&mut app, "Steve")["with"],
        serde_json::json!(["by id"])
    );
    assert_eq!(hello(&mut app, "Guest", Uuid::new_v4()).id, GUEST);
}

#[test]
fn ban_join_003_a_ban_with_a_future_end_names_its_time() {
    let mut app = server(None);
    app.insert_resource(bans(
        "ban_join_003",
        &steve_ban(r#", "expires": "2099-01-01 05:00:00 +0500", "reason": "custom text""#),
    ));
    let reason = refusal(&mut app, "Steve");
    let extra = &reason["extra"][0];
    assert_eq!(
        extra["translate"],
        "multiplayer.disconnect.banned.expiration"
    );
    assert!(
        extra["with"][0]
            .as_str()
            .unwrap()
            .starts_with("2099-01-01 at ")
    );
}

#[test]
fn ban_join_004_an_operator_has_no_exception() {
    let mut app = server(None);
    app.insert_resource(OpList::new([OpListEntry {
        uuid: STEVE,
        name: "Steve".to_owned(),
        level: 4,
        bypasses_player_limit: false,
    }]));
    app.insert_resource(bans("ban_join_004", &steve_ban("")));
    assert_eq!(
        refusal(&mut app, "Steve")["translate"],
        "multiplayer.disconnect.banned.reason"
    );
}

#[test]
fn wl_join_005_a_ban_comes_before_the_whitelist() {
    let mut app = server(None);
    app.insert_resource(Whitelist::default().enabled(true));
    app.insert_resource(bans("wl_join_005", &steve_ban("")));
    assert_eq!(
        refusal(&mut app, "Steve")["translate"],
        "multiplayer.disconnect.banned.reason"
    );
}

#[test]
fn ban_exp_001_an_expired_ban_does_not_refuse_a_player() {
    let mut app = server(None);
    app.insert_resource(bans(
        "ban_exp_001",
        &steve_ban(r#", "expires": "2021-01-01 00:00:00 +0000""#),
    ));
    assert_eq!(hello(&mut app, "Steve", Uuid::new_v4()).id, STEVE);
}

fn assert_not_whitelisted(app: &mut App, username: &str) {
    let mut client = connect(app);
    send_hello(app, &client, username, Uuid::new_v4());
    assert_eq!(
        login_disconnect_reason(&client.received(app)),
        serde_json::json!({"translate": "multiplayer.disconnect.not_whitelisted"})
    );
    assert!(!connected(app, &client));
}

#[test]
fn wl_join_001_without_the_check_a_player_that_is_not_listed_joins() {
    let mut app = server(None);
    app.insert_resource(Whitelist::default());
    hello(&mut app, "Steve", Uuid::new_v4());
}

#[test]
fn wl_join_002_a_player_that_is_not_listed_is_refused() {
    let mut app = server(None);
    app.insert_resource(Whitelist::default().enabled(true));
    assert_not_whitelisted(&mut app, "Steve");
}

#[test]
fn loop_grant_003_a_loopback_join_that_the_whitelist_refuses_makes_no_operator() {
    let mut app = server(None);
    app.insert_resource(ServerProfile::Local);
    app.insert_resource(Whitelist::default().enabled(true));
    let mut client = connect_from(&mut app, "127.0.0.1:50000");
    send_hello(&mut app, &client, "Steve", Uuid::new_v4());
    assert_eq!(
        login_disconnect_reason(&client.received(&mut app)),
        serde_json::json!({"translate": "multiplayer.disconnect.not_whitelisted"})
    );
    assert!(!connected(&app, &client));
    assert!(
        app.world()
            .resource::<OpList>()
            .find_by_name("Steve")
            .is_none()
    );
}

#[test]
fn wl_join_003_the_profile_id_decides_and_not_the_name() {
    let mut app = server(None);
    app.insert_resource(
        Whitelist::new([
            WhitelistEntry {
                uuid: STEVE,
                name: "Other".to_owned(),
            },
            WhitelistEntry {
                uuid: Uuid::from_u128(1),
                name: "Guest".to_owned(),
            },
        ])
        .enabled(true),
    );
    hello(&mut app, "Steve", Uuid::new_v4());
    assert_not_whitelisted(&mut app, "Guest");
}

#[test]
fn wl_join_004_an_operator_that_is_not_listed_joins() {
    let mut app = server(None);
    app.insert_resource(Whitelist::default().enabled(true));
    app.insert_resource(OpList::new([OpListEntry {
        uuid: STEVE,
        name: "Steve".to_owned(),
        level: 4,
        bypasses_player_limit: false,
    }]));
    hello(&mut app, "Steve", Uuid::new_v4());
}

fn not_whitelisted() -> Text {
    Text::translate("multiplayer.disconnect.not_whitelisted", Vec::new())
}

fn in_play(app: &mut App, name: &str) -> Client {
    let mut client = connect(app);
    send_hello(app, &client, name, Uuid::new_v4());
    client.received(app);
    enter_play(app, &mut client);
    client
}

fn add_ban(app: &mut App, uuid: Uuid, name: &str, reason: Option<&str>) {
    app.world_mut().trigger(EditBans::Add(BanEntry::new(
        uuid,
        name.to_owned(),
        "tester".to_owned(),
        reason.map(str::to_owned),
    )));
    app.update();
    run_pending_flush(app.world_mut());
}

fn banned() -> Text {
    Text::translate("multiplayer.disconnect.banned", Vec::new())
}

#[test]
fn ban_cmd_004_a_ban_disconnects_only_that_player_and_the_key_has_no_reason() {
    let mut app = server(None);
    let mut steve = in_play(&mut app, "Steve");
    let mut guest = in_play(&mut app, "Guest");

    add_ban(&mut app, STEVE, "Steve", Some("griefing"));

    assert_eq!(
        mock_connection::play_disconnect_reason(&steve.received(&mut app)),
        banned()
    );
    assert!(!connected(&app, &steve));
    assert!(connected(&app, &guest));
    assert!(guest.received(&mut app).is_empty());
}

fn configuration_disconnect_reason(frames: &[PacketFrame]) -> Text {
    let [frame] = frames else {
        panic!("{frames:?}");
    };
    assert_eq!(frame.id, configuration::ClientboundDisconnect::ID);
    configuration::ClientboundDisconnect::decode(&mut &frame.body[..])
        .unwrap()
        .reason
        .to_text()
        .unwrap()
}

#[test]
fn ban_cmd_004_a_ban_disconnects_an_operator() {
    let mut app = server(None);
    app.insert_resource(OpList::new([OpListEntry {
        uuid: STEVE,
        name: "Steve".to_owned(),
        level: 4,
        bypasses_player_limit: false,
    }]));
    let mut steve = in_play(&mut app, "Steve");

    add_ban(&mut app, STEVE, "Steve", None);

    assert_eq!(
        mock_connection::play_disconnect_reason(&steve.received(&mut app)),
        banned()
    );
    assert!(!connected(&app, &steve));
}

#[test]
fn ban_cmd_004_a_player_after_the_login_finished_gets_the_packet_of_configuration() {
    let mut app = server(None);
    let mut client = connect(&mut app);
    send_hello(&mut app, &client, "Steve", Uuid::new_v4());
    client.received(&mut app);

    add_ban(&mut app, STEVE, "Steve", None);

    assert_eq!(
        configuration_disconnect_reason(&client.received(&mut app)),
        banned()
    );
}

#[test]
fn ban_exp_001_a_new_ban_does_not_disconnect_a_player_whose_ban_has_expired() {
    let mut app = server(None);
    app.insert_resource(bans(
        "ban_exp_001_online",
        &steve_ban(r#", "expires": "2021-01-01 00:00:00 +0000""#),
    ));
    let mut steve = in_play(&mut app, "Steve");
    app.update();

    add_ban(&mut app, GUEST, "Guest", None);

    assert!(connected(&app, &steve));
    assert!(steve.received(&mut app).is_empty());
}

fn turn_the_check_on(app: &mut App) {
    app.world_mut().trigger(EditWhitelist::SetEnabled(true));
    app.update();
    run_pending_flush(app.world_mut());
}

#[test]
fn wl_enf_001_without_enforcement_a_player_that_is_not_listed_stays() {
    let mut app = server(None);
    app.insert_resource(Whitelist::default());
    let mut client = in_play(&mut app, "Steve");

    turn_the_check_on(&mut app);

    assert!(connected(&app, &client));
    assert!(client.received(&mut app).is_empty());
}

#[test]
fn wl_enf_002_with_enforcement_only_a_player_that_is_not_listed_is_disconnected() {
    let mut app = server(None);
    app.insert_resource(
        Whitelist::new([WhitelistEntry {
            uuid: GUEST,
            name: "Guest".to_owned(),
        }])
        .enforced(true),
    );
    let mut steve = in_play(&mut app, "Steve");
    let mut guest = in_play(&mut app, "Guest");

    turn_the_check_on(&mut app);

    assert_eq!(
        mock_connection::play_disconnect_reason(&steve.received(&mut app)),
        not_whitelisted()
    );
    assert!(!connected(&app, &steve));
    assert!(connected(&app, &guest));
    assert!(guest.received(&mut app).is_empty());
}

#[test]
fn wl_enf_002_a_remove_disconnects_with_the_check_on_and_not_with_the_check_off() {
    for (enabled, stays) in [(true, false), (false, true)] {
        let mut app = server(None);
        app.insert_resource(
            Whitelist::new([WhitelistEntry {
                uuid: STEVE,
                name: "Steve".to_owned(),
            }])
            .enabled(enabled)
            .enforced(true),
        );
        let client = in_play(&mut app, "Steve");
        app.update();

        app.world_mut().trigger(EditWhitelist::Remove(STEVE));
        app.update();
        run_pending_flush(app.world_mut());

        assert_eq!(connected(&app, &client), stays, "{enabled}");
    }
}

#[test]
fn wl_enf_002_a_player_after_the_login_finished_gets_the_packet_of_configuration() {
    let mut app = server(None);
    app.insert_resource(Whitelist::default().enforced(true));
    let mut client = connect(&mut app);
    send_hello(&mut app, &client, "Steve", Uuid::new_v4());
    client.received(&mut app);

    turn_the_check_on(&mut app);

    assert_eq!(
        configuration_disconnect_reason(&client.received(&mut app)),
        not_whitelisted()
    );
}

#[test]
fn wl_enf_003_enforcement_also_disconnects_an_operator_that_is_not_listed() {
    let mut app = server(None);
    app.insert_resource(Whitelist::default().enforced(true));
    app.insert_resource(OpList::new([OpListEntry {
        uuid: STEVE,
        name: "Steve".to_owned(),
        level: 4,
        bypasses_player_limit: false,
    }]));
    let client = in_play(&mut app, "Steve");

    turn_the_check_on(&mut app);

    assert!(!connected(&app, &client));
}

#[test]
fn wl_enf_003_an_add_does_not_disconnect_an_operator_that_is_not_listed() {
    let mut app = server(None);
    app.insert_resource(Whitelist::default().enabled(true).enforced(true));
    app.insert_resource(OpList::new([OpListEntry {
        uuid: STEVE,
        name: "Steve".to_owned(),
        level: 4,
        bypasses_player_limit: false,
    }]));
    let client = in_play(&mut app, "Steve");

    app.world_mut()
        .trigger(EditWhitelist::Add(WhitelistEntry::offline("Guest")));
    app.update();

    assert!(connected(&app, &client));
}

fn owner_server() -> App {
    server(Some(WorldHost {
        name: "Steve".to_owned(),
        id: OPERATOR,
    }))
}

fn forwarding_server() -> App {
    let mut app = owner_server();
    app.insert_resource(LoginMode::Velocity(
        ForwardingSecret::new(crate::connection::proxy_forwarding::SECRET).unwrap(),
    ));
    app
}

fn bungeecord_server() -> App {
    let mut app = owner_server();
    app.insert_resource(LoginMode::BungeeCord(BungeeCordTrust::Unverified));
    app
}

fn connect_forwarded(app: &mut App) -> Client {
    let client = connect_from(app, "203.0.113.7:40000");
    app.world_mut()
        .entity_mut(client.connection)
        .insert(ForwardedIdentity {
            id: crate::connection::proxy_forwarding::FORWARDED_ID,
            properties: crate::connection::proxy_forwarding::forwarded_properties(),
        });
    client
}

fn send_answer(app: &mut App, client: &Client, message_id: i32, payload: Option<&[u8]>) {
    send(
        app,
        client,
        &ServerboundCustomQueryAnswer {
            message_id: VarInt(message_id),
            payload: payload.map(|bytes| Bounded(RawBytes(bytes))),
        },
    );
}

fn forwarded_hello(app: &mut App) -> (Client, i32) {
    let mut client = connect_from(app, "127.0.0.1:40000");
    send_hello(app, &client, "Steve", Uuid::nil());
    let frames = client.received(app);
    assert_eq!(ids(&frames), [CustomQuery::ID], "only the forwarding query");
    let query = CustomQuery::decode(&mut &frames[0].body[..]).unwrap();
    assert_eq!(query.channel.to_string(), "velocity:player_info");
    assert_eq!(query.data.0.0, [4]);
    (client, query.message_id.0)
}

#[test]
fn fwd_use_001_002_forwarded_login_takes_proxy_profile_and_address() {
    let mut app = forwarding_server();
    app.insert_resource(ServerProfile::Local);
    let (mut client, message_id) = forwarded_hello(&mut app);
    assert!(app.world().get::<GameProfile>(client.connection).is_none());

    let payload = crate::connection::proxy_forwarding::FORWARDED_PAYLOAD.to_vec();
    send_answer(&mut app, &client, message_id, Some(&payload));

    let profile = app
        .world()
        .get::<GameProfile>(client.connection)
        .expect("the forwarded login is accepted")
        .clone();
    assert_eq!(
        (profile.id, profile.username.as_str()),
        (crate::connection::proxy_forwarding::FORWARDED_ID, "Steve")
    );
    assert_eq!(
        profile.properties,
        crate::connection::proxy_forwarding::forwarded_properties()
    );
    let peer = app
        .world()
        .get::<ServerSideConnection>(client.connection)
        .unwrap()
        .peer();
    assert_eq!(peer, Peer::Known("203.0.113.7:40000".parse().unwrap()));
    assert!(
        app.world().resource::<OpList>().get(&profile.id).is_none(),
        "the forwarded address is not loopback"
    );
    assert_eq!(
        app.world().get::<LoginState>(client.connection),
        Some(&LoginState::Accepted)
    );
    assert_eq!(
        ids(&client.received(&mut app)),
        [LoginCompression::ID, ClientboundLoginFinished::ID]
    );
}

const LOOPBACK_FORWARDED_PAYLOAD: [u8; 81] = [
    0xb0, 0x1c, 0x0e, 0x10, 0xd6, 0x5b, 0xf9, 0x14, 0x5d, 0x96, 0x4f, 0xc6, 0x94, 0x2a, 0x32, 0x85,
    0x55, 0xfc, 0xfa, 0x26, 0xdc, 0x3c, 0xf9, 0x71, 0x6a, 0xad, 0x46, 0x2f, 0x0c, 0x3c, 0x4f, 0xdd,
    0x04, 0x09, 0x31, 0x32, 0x37, 0x2e, 0x30, 0x2e, 0x30, 0x2e, 0x31, 0x00, 0x11, 0x22, 0x33, 0x44,
    0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x05, 0x53, 0x74, 0x65, 0x76,
    0x65, 0x01, 0x08, 0x74, 0x65, 0x78, 0x74, 0x75, 0x72, 0x65, 0x73, 0x04, 0x65, 0x33, 0x30, 0x3d,
    0x00,
];

fn forwarded_op(profile: ServerProfile, payload: &[u8]) -> Option<OpListEntry> {
    let mut app = forwarding_server();
    app.insert_resource(profile);
    let (client, message_id) = forwarded_hello(&mut app);
    send_answer(&mut app, &client, message_id, Some(payload));
    let id = app
        .world()
        .get::<GameProfile>(client.connection)
        .expect("the forwarded login is accepted")
        .id;
    app.world().resource::<OpList>().get(&id).cloned()
}

#[test]
fn loop_addr_001_loop_grant_002_forwarded_loopback_makes_no_operator() {
    assert_eq!(
        forwarded_op(ServerProfile::Public, &LOOPBACK_FORWARDED_PAYLOAD),
        None
    );
    assert_eq!(
        forwarded_op(ServerProfile::Local, &LOOPBACK_FORWARDED_PAYLOAD).map(|op| op.level),
        Some(4),
        "the payload is accepted and its address is loopback"
    );
}

#[test]
fn fwd_chk_001_a_refused_forwarding_answer_ends_the_login_with_its_reason() {
    let payload = crate::connection::proxy_forwarding::FORWARDED_PAYLOAD.to_vec();
    let mut flipped = payload.clone();
    *flipped.last_mut().unwrap() ^= 1;
    let unexpected = serde_json::json!({
        "translate": "multiplayer.disconnect.unexpected_query_response"
    });
    let cases: [(Option<i32>, Option<&[u8]>, serde_json::Value); 3] = [
        (Some(1), Some(&payload), unexpected),
        (
            None,
            None,
            serde_json::to_value(Text::<ItemHover>::text(
                "This server requires you to connect with Velocity.",
            ))
            .unwrap(),
        ),
        (
            None,
            Some(&flipped),
            serde_json::to_value(Text::<ItemHover>::text("Unable to verify player details"))
                .unwrap(),
        ),
    ];
    for (message_id, payload, reason) in cases {
        let mut app = forwarding_server();
        let (mut client, sent_id) = forwarded_hello(&mut app);
        send_answer(&mut app, &client, message_id.unwrap_or(sent_id), payload);
        assert_eq!(login_disconnect_reason(&client.received(&mut app)), reason);
        assert!(!connected(&app, &client), "{reason}");
    }
}

#[test]
fn fwd_bc_006_a_bungeecord_login_takes_the_forwarded_identity_without_a_query() {
    for mut app in [owner_server(), bungeecord_server()] {
        let mut client = connect_forwarded(&mut app);
        send_hello(&mut app, &client, "Steve", STEVE);

        assert_eq!(
            app.world().get::<GameProfile>(client.connection),
            Some(&GameProfile {
                id: crate::connection::proxy_forwarding::FORWARDED_ID,
                username: "Steve".to_owned(),
                properties: crate::connection::proxy_forwarding::forwarded_properties(),
            })
        );
        assert_eq!(
            app.world()
                .get::<ServerSideConnection>(client.connection)
                .unwrap()
                .peer(),
            Peer::Known("203.0.113.7:40000".parse().unwrap())
        );
        assert_eq!(
            app.world().get::<ForwardedIdentity>(client.connection),
            None,
            "the session keeps the profile once"
        );
        assert_eq!(
            ids(&client.received(&mut app)),
            [LoginCompression::ID, ClientboundLoginFinished::ID]
        );
    }
}

#[test]
fn fwd_bc_006_a_bungeecord_login_refuses_a_query_answer_and_an_invalid_name() {
    let mut app = owner_server();
    let mut answering = connect_forwarded(&mut app);
    let payload = crate::connection::proxy_forwarding::FORWARDED_PAYLOAD;
    send_answer(&mut app, &answering, 0, Some(&payload));
    let mut unnamed = connect_forwarded(&mut app);
    send_hello(&mut app, &unnamed, "Ste ve", STEVE);

    for (client, key) in [
        (
            &mut answering,
            "multiplayer.disconnect.unexpected_query_response",
        ),
        (&mut unnamed, "disconnect.genericReason"),
    ] {
        assert_eq!(
            login_disconnect_reason(&client.received(&mut app))["translate"],
            key
        );
        assert!(!connected(&app, client), "{key}");
    }
}

#[test]
fn login_oth_002_a_custom_query_answer_without_forwarding_ends_the_login() {
    let mut app = server(None);
    let mut client = connect(&mut app);
    send_answer(&mut app, &client, 0, None);
    assert_eq!(
        login_disconnect_reason(&client.received(&mut app)),
        serde_json::json!({ "translate": "multiplayer.disconnect.unexpected_query_response" })
    );
    assert!(!connected(&app, &client));
}
