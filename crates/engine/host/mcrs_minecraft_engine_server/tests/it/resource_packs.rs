use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Query, Res};
use mcrs_minecraft_engine_bridge::HostAnchorRef;
use mcrs_minecraft_engine_bus::{
    DisconnectCause, OutboundPlayerPacket, PacketPayload, PacketTarget, to, to_target,
};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_connection::server_side_connection_event::{
    NotOffered, OfferResourcePacks, ResourcePackAnswered, ResourcePackNotOffered, ResourcePackOffer,
};
use mcrs_minecraft_engine_login::ResourcePackCommandsExt;
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, ServerNetworkPlugin};
use mcrs_minecraft_engine_session::Session;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_network::join::{Configuration, VanillaPack};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::common::{
    ResourcePack, ResourcePackPop, ResourcePackPush, ResourcePackStatus,
};
use mcrs_minecraft_protocol::configuration::{self, ServerboundFinishConfiguration};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, ConnectionState, Decode, Packet, WritePacket};
use mcrs_minecraft_protocol_clientbound::clientbound;
use mcrs_minecraft_protocol_serverbound::serverbound;
use mcrs_minecraft_text::Text;
use tokio::net::TcpStream;

use crate::pre_game_pass::logged_in;
use crate::server::{RunningServer, server_app};

const TIMEOUT: Duration = Duration::from_secs(60);
const QUIET: Duration = Duration::from_millis(300);

const TERRAIN: Uuid = Uuid::from_u128(1);
const SOUNDS: Uuid = Uuid::from_u128(2);
const SEASON: Uuid = Uuid::from_u128(3);
const UNKNOWN: Uuid = Uuid::from_u128(4);

type Answer = (Uuid, ResourcePackStatus, ConnectionState);
type Failure = (Uuid, NotOffered);

fn pack(id: Uuid, url: &str) -> ResourcePackPush {
    ResourcePackPush {
        id,
        url: url.to_owned(),
        hash: Bounded("0123456789abcdef0123456789abcdef01234567".to_owned()),
        required: true,
        prompt: Some(Text::text("Please take the pack")),
    }
}

fn unencodable() -> ResourcePackPush {
    ResourcePackPush {
        hash: Bounded("0".repeat(41)),
        ..pack(UNKNOWN, "https://example.com/hash.zip")
    }
}

fn record_answers(answers: Sender<Answer>) -> impl Fn(On<ResourcePackAnswered>) {
    move |event: On<ResourcePackAnswered>| {
        answers.send((event.id, event.status, event.state)).unwrap();
    }
}

fn record_failures(failures: Sender<Failure>) -> impl Fn(On<ResourcePackNotOffered>) {
    move |event: On<ResourcePackNotOffered>| {
        failures.send((event.id, event.reason)).unwrap();
    }
}

fn at(priority: i32, pack: ResourcePackPush) -> ResourcePackOffer {
    ResourcePackOffer { priority, pack }
}

fn refuse_a_decline(
    event: On<ResourcePackAnswered>,
    mut connections: Query<&mut ServerSideConnection>,
    mut commands: Commands,
) {
    if event.status == ResourcePackStatus::Declined
        && let Ok(mut connection) = connections.get_mut(event.entity)
    {
        connection.kick(
            commands.entity(event.entity),
            DisconnectCause::RefusedByPlugin,
            Text::text("The pack is required"),
        );
    }
}

struct Client {
    io: PacketIo<TcpStream>,
    configuration: Configuration,
}

#[derive(Debug, PartialEq)]
enum Configured {
    Push(ResourcePackPush),
    Disconnect(Text),
    Finished,
}

impl Client {
    async fn join(address: SocketAddr, name: &str) -> Self {
        Self {
            io: logged_in(address, name).await.unwrap(),
            configuration: Configuration::default(),
        }
    }

    async fn configured(&mut self) -> Configured {
        loop {
            let (id, body) = self.io.recv_frame().await.unwrap();
            if id == configuration::ClientboundResourcePackPush::ID {
                assert!(
                    !self.configuration.tags.is_empty(),
                    "RPO-CFG-001: the step starts after `update_tags`"
                );
                let push = configuration::ClientboundResourcePackPush::decode(&mut &body[..]);
                return Configured::Push(push.unwrap().0);
            }
            if id == configuration::ClientboundDisconnect::ID {
                let packet = configuration::ClientboundDisconnect::decode(&mut &body[..]);
                return Configured::Disconnect(packet.unwrap().reason);
            }
            let finished = self
                .configuration
                .read(id, &body, VanillaPack::Held, &mut self.io)
                .unwrap();
            self.io.flush().await.unwrap();
            if finished.is_some() {
                return Configured::Finished;
            }
        }
    }

    async fn answer(&mut self, id: Uuid, status: ResourcePackStatus) {
        let answer = ResourcePack { id, status };
        self.io
            .send_packet(&configuration::ServerboundResourcePack(answer))
            .await
            .unwrap();
    }

    async fn answer_at_once(&mut self, answers: [(Uuid, ResourcePackStatus); 2]) {
        for (id, status) in answers {
            let answer = configuration::ServerboundResourcePack(ResourcePack { id, status });
            self.io.write_packet_fallible(&answer).unwrap();
        }
        self.io.flush().await.unwrap();
    }

    async fn is_quiet(&mut self) -> bool {
        tokio::time::timeout(QUIET, self.configured())
            .await
            .is_err()
    }

    async fn game_packet<P: Packet>(&mut self) -> Vec<u8> {
        loop {
            let (id, body) = self.io.recv_frame().await.unwrap();
            if id == P::ID {
                return body.to_vec();
            }
        }
    }
}

fn app() -> App {
    server_app(
        DimensionWorldsPlugin::default(),
        ServerNetworkPlugin::embedded(),
    )
}

fn with_client(app: App, test: impl AsyncFnOnce(SocketAddr)) {
    let server = RunningServer::start_app(app);
    let address = server.address;
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        tokio::time::timeout(TIMEOUT, test(address))
            .await
            .expect("the client ends within the timeout");
    });
    server.stop();
}

#[test]
fn rpo_cfg_002_a_player_enters_after_a_final_result_for_each_pack() {
    use ResourcePackStatus::{
        Accepted, Declined, Discarded, Downloaded, FailedReload, SuccessfullyLoaded,
    };
    let mut app = app();
    app.add_observer(|mut offer: On<OfferResourcePacks>| {
        offer.packs.extend([
            at(1, pack(TERRAIN, "https://example.com/terrain.zip")),
            pack(SEASON, "https://example.com/season.zip").into(),
            unencodable().into(),
            pack(SOUNDS, "https://example.com/sounds.zip").into(),
            at(-1, pack(TERRAIN, "https://example.com/old.zip")),
        ]);
    });
    let (sender, answers) = channel();
    app.add_observer(record_answers(sender));
    let (sender, failures) = channel();
    app.add_observer(record_failures(sender));
    app.add_observer(
        |failure: On<ResourcePackNotOffered>, mut commands: Commands| {
            commands
                .entity(failure.entity)
                .stop_awaiting_resource_pack(failure.id);
        },
    );

    with_client(app, async |address| {
        let mut client = Client::join(address, "packs").await;
        let pushed = [
            client.configured().await,
            client.configured().await,
            client.configured().await,
        ];
        assert_eq!(
            pushed,
            [
                pack(SOUNDS, "https://example.com/sounds.zip"),
                pack(SEASON, "https://example.com/season.zip"),
                pack(TERRAIN, "https://example.com/terrain.zip"),
            ]
            .map(Configured::Push),
            "RPO-CFG-001: by priority and then by id, one push for each id"
        );
        assert_eq!(
            failures.try_iter().collect::<Vec<_>>(),
            [
                (TERRAIN, NotOffered::SameId),
                (UNKNOWN, NotOffered::Invalid)
            ],
            "RPO-SRV-003"
        );

        let mut sent = vec![
            (TERRAIN, Accepted),
            (TERRAIN, Downloaded),
            (SOUNDS, FailedReload),
            (SEASON, SuccessfullyLoaded),
            (UNKNOWN, Discarded),
            (SOUNDS, Declined),
        ];
        for &(id, status) in &sent {
            client.answer(id, status).await;
        }
        assert!(
            client.is_quiet().await,
            "a pending pack holds the configuration"
        );

        client.answer(TERRAIN, SuccessfullyLoaded).await;
        sent.push((TERRAIN, SuccessfullyLoaded));
        assert_eq!(client.configured().await, Configured::Finished);

        let sent: Vec<Answer> = sent
            .into_iter()
            .map(|(id, status)| (id, status, ConnectionState::Configuration))
            .collect();
        let reported: Vec<Answer> = answers.try_iter().collect();
        assert_eq!(reported, sent, "RPO-SRV-001: one event for each answer");
    });
}

#[test]
fn rpo_srv_001_a_plugin_refuses_a_player_before_the_entry() {
    let mut app = app();
    app.add_observer(
        |mut offer: On<OfferResourcePacks>, profiles: Query<&GameProfile>| {
            if profiles.get(offer.entity).unwrap().username != "packless" {
                offer
                    .packs
                    .push(pack(TERRAIN, "https://example.com/t.zip").into());
            }
        },
    );
    app.add_observer(refuse_a_decline);
    let (sender, answers) = channel();
    app.add_observer(record_answers(sender));

    with_client(app, async |address| {
        let mut client = Client::join(address, "packless").await;
        assert_eq!(
            client.configured().await,
            Configured::Finished,
            "RPO-CFG-001: the list belongs to one connection"
        );

        let mut client = Client::join(address, "declines").await;
        let push = Configured::Push(pack(TERRAIN, "https://example.com/t.zip"));
        assert_eq!(client.configured().await, push);
        let declined = ResourcePackStatus::Declined;
        client
            .answer_at_once([(TERRAIN, declined), (SOUNDS, declined)])
            .await;
        assert_eq!(
            client.configured().await,
            Configured::Disconnect(Text::text("The pack is required"))
        );
    });
    let declined = (
        TERRAIN,
        ResourcePackStatus::Declined,
        ConnectionState::Configuration,
    );
    assert_eq!(
        answers.try_iter().collect::<Vec<_>>(),
        [declined],
        "RPO-SRV-001: no event names a closed connection"
    );
}

#[test]
fn rpo_play_001_a_plugin_pushes_and_pops_a_pack_in_play_and_gets_the_answer() {
    let mut app = app();
    let (sender, answers) = channel();
    app.add_observer(record_answers(sender));
    app.add_observer(
        |answer: On<ResourcePackAnswered>,
         connections: Query<&HostAnchorRef>,
         sessions: Query<&Session>,
         mut packets: MessageWriter<OutboundPlayerPacket>,
         mut commands: Commands| {
            if answer.id == SEASON {
                let &HostAnchorRef(anchor) = connections.get(answer.entity).unwrap();
                let &Session(session) = sessions.get(anchor).unwrap();
                let pop =
                    clientbound::ClientboundResourcePackPop(ResourcePackPop { id: Some(SEASON) });
                packets.write(to(session, PacketPayload::ResourcePackPop(pop)));
                commands
                    .entity(answer.entity)
                    .offer_resource_pack(pack(SOUNDS, "https://example.com/mirror"));
            }
        },
    );
    let change_packs = Arc::new(AtomicBool::new(false));
    let requested = change_packs.clone();
    app.add_systems(
        Update,
        move |mut packets: MessageWriter<OutboundPlayerPacket>| {
            if requested.swap(false, Ordering::Relaxed) {
                let pop = clientbound::ClientboundResourcePackPop(ResourcePackPop { id: None });
                let push =
                    clientbound::ClientboundResourcePackPush(pack(SEASON, "https://example.com/s"));
                packets.write_batch(
                    [
                        PacketPayload::ResourcePackPop(pop),
                        PacketPayload::ResourcePackPush(push),
                    ]
                    .map(|packet| to_target(PacketTarget::AllPlayers, packet)),
                );
            }
        },
    );

    with_client(app, async |address| {
        let mut client = Client::join(address, "plays").await;
        assert_eq!(
            client.configured().await,
            Configured::Finished,
            "RPO-SRV-002: no plugin gives a pack, and the server sends none"
        );
        client
            .io
            .send_packet(&ServerboundFinishConfiguration)
            .await
            .unwrap();
        client.game_packet::<clientbound::ClientboundLogin>().await;

        change_packs.store(true, Ordering::Relaxed);
        let pop = client
            .game_packet::<clientbound::ClientboundResourcePackPop>()
            .await;
        assert_eq!(pop, [0], "RPO-WIRE-003: no id removes each pack");
        let push = client
            .game_packet::<clientbound::ClientboundResourcePackPush>()
            .await;
        assert_eq!(
            clientbound::ClientboundResourcePackPush::decode(&mut &push[..])
                .unwrap()
                .0,
            pack(SEASON, "https://example.com/s")
        );

        client
            .io
            .send_packet(&serverbound::ServerboundResourcePack(ResourcePack {
                id: SEASON,
                status: ResourcePackStatus::Declined,
            }))
            .await
            .unwrap();
        assert_eq!(
            answers.recv_timeout(TIMEOUT),
            Ok((SEASON, ResourcePackStatus::Declined, ConnectionState::Game))
        );
        let pop = client
            .game_packet::<clientbound::ClientboundResourcePackPop>()
            .await;
        assert_eq!(pop, [&[1][..], SEASON.as_bytes()].concat());
        let push = client
            .game_packet::<clientbound::ClientboundResourcePackPush>()
            .await;
        assert_eq!(
            clientbound::ClientboundResourcePackPush::decode(&mut &push[..])
                .unwrap()
                .0,
            pack(SOUNDS, "https://example.com/mirror"),
            "RPO-CFG-005: the same command offers a pack in the game"
        );
    });
}

#[derive(Resource)]
struct Requests(Mutex<Receiver<Request>>);

enum Request {
    Offer(ResourcePackPush),
    StopAwaiting(Uuid),
}

fn serve_requests(
    requests: Res<Requests>,
    connections: Query<Entity, With<ServerSideConnection>>,
    mut commands: Commands,
) {
    for request in requests.0.lock().unwrap().try_iter() {
        let mut connection = commands.entity(connections.single().unwrap());
        match request {
            Request::Offer(pack) => connection.offer_resource_pack(pack),
            Request::StopAwaiting(id) => connection.stop_awaiting_resource_pack(id),
        };
    }
}

#[test]
fn rpo_cfg_005_a_plugin_offers_a_pack_after_the_start_of_the_step() {
    let mut app = app();
    app.add_observer(|mut offer: On<OfferResourcePacks>| {
        offer.awaited.extend([TERRAIN, SOUNDS]);
    });
    app.add_observer(|answer: On<ResourcePackAnswered>, mut commands: Commands| {
        if answer.status == ResourcePackStatus::FailedDownload {
            commands
                .entity(answer.entity)
                .offer_resource_pack(pack(answer.id, "https://example.com/mirror"));
        }
    });
    let (requests, receiver) = channel();
    app.insert_resource(Requests(Mutex::new(receiver)));
    app.add_systems(Update, serve_requests);

    with_client(app, async |address| {
        let mut client = Client::join(address, "waits").await;
        assert!(client.is_quiet().await, "the step waits for the two packs");
        let loaded = ResourcePackStatus::SuccessfullyLoaded;
        client
            .answer_at_once([(TERRAIN, loaded), (SOUNDS, loaded)])
            .await;
        assert!(
            client.is_quiet().await,
            "RPO-CFG-004: an answer does not end the wait for a pack that has no push"
        );

        let late = pack(TERRAIN, "https://example.com/l");
        requests.send(Request::Offer(late.clone())).unwrap();
        assert_eq!(client.configured().await, Configured::Push(late));
        client
            .answer(TERRAIN, ResourcePackStatus::FailedDownload)
            .await;
        let mirror = Configured::Push(pack(TERRAIN, "https://example.com/mirror"));
        assert_eq!(client.configured().await, mirror);
        for id in [SOUNDS, TERRAIN] {
            requests.send(Request::StopAwaiting(id)).unwrap();
        }
        assert!(
            client.is_quiet().await,
            "only a final result ends the wait for a pushed pack"
        );
        client.answer(TERRAIN, loaded).await;
        assert_eq!(client.configured().await, Configured::Finished);
    });
}

#[test]
fn rpo_srv_003_a_plugin_replaces_a_late_pack_that_does_not_encode() {
    let mut app = app();
    app.add_observer(|mut offer: On<OfferResourcePacks>| offer.awaited.push(UNKNOWN));
    app.add_observer(
        |failure: On<ResourcePackNotOffered>, mut commands: Commands| {
            if failure.reason == NotOffered::Invalid {
                commands
                    .entity(failure.entity)
                    .stop_awaiting_resource_pack(failure.id)
                    .offer_resource_pack(pack(SOUNDS, "https://example.com/mirror"));
            }
        },
    );
    let (requests, receiver) = channel();
    app.insert_resource(Requests(Mutex::new(receiver)));
    app.add_systems(Update, serve_requests);

    with_client(app, async |address| {
        let mut client = Client::join(address, "replaces").await;
        assert!(client.is_quiet().await, "the step waits for the pack");
        requests.send(Request::Offer(unencodable())).unwrap();
        let mirror = Configured::Push(pack(SOUNDS, "https://example.com/mirror"));
        assert_eq!(client.configured().await, mirror);
        client
            .answer(SOUNDS, ResourcePackStatus::SuccessfullyLoaded)
            .await;
        assert_eq!(client.configured().await, Configured::Finished);
    });
}

#[test]
fn rpo_cfg_004_an_answer_outside_the_step_changes_nothing() {
    let mut app = app();
    app.add_observer(|mut offer: On<OfferResourcePacks>| {
        offer.packs.push(unencodable().into());
    });
    app.add_observer(|answer: On<ResourcePackAnswered>, mut commands: Commands| {
        commands
            .entity(answer.entity)
            .offer_resource_pack(pack(SEASON, "https://example.com/s"));
    });
    let (sender, answers) = channel();
    app.add_observer(record_answers(sender));
    let (sender, failures) = channel();
    app.add_observer(record_failures(sender));

    with_client(app, async |address| {
        let mut client = Client::join(address, "stale").await;
        client.answer(SOUNDS, ResourcePackStatus::Discarded).await;
        assert_eq!(
            client.configured().await,
            Configured::Finished,
            "a list with no valid pack ends the step at once"
        );
        client.answer(TERRAIN, ResourcePackStatus::Discarded).await;
        client
            .io
            .send_packet(&ServerboundFinishConfiguration)
            .await
            .unwrap();
        client.game_packet::<clientbound::ClientboundLogin>().await;

        let configuration = ConnectionState::Configuration;
        assert_eq!(
            answers.try_iter().collect::<Vec<_>>(),
            [SOUNDS, TERRAIN].map(|id| (id, ResourcePackStatus::Discarded, configuration)),
            "before `select_known_packs` and after `finish_configuration`"
        );
        assert_eq!(
            failures.try_iter().collect::<Vec<_>>(),
            [
                (SEASON, NotOffered::NoOpenStep),
                (UNKNOWN, NotOffered::Invalid),
                (SEASON, NotOffered::NoOpenStep),
            ]
        );
    });
}
