use bevy_app::{App, Last, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, Query};
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_bridge::{SessionConnection, bridge_outbound, dispatch_encode};
use mcrs_minecraft_engine_bus::{
    OutboundPlayerPacket, PacketPayload, PacketTarget, announce_to, system_message, to,
};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_connection::server_side_connection_event::Join;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{GameProfile, HiddenEntity, Unlisted, player_display_name};
use mcrs_minecraft_engine_tab_list::{TabFooter, TabHeader, TabName, TabOrder, TabPing, TabPrefix};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_network::join::client_information;
use mcrs_minecraft_protocol::client_information::{ClientInformation, DisplayedSkinParts};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{ConnectionState, Packet};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundPlayerChat, ClientboundPlayerInfoRemove,
    ClientboundPlayerInfoUpdate, ClientboundRemoveEntities,
};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientInformation;
use mcrs_minecraft_replication::Listing;
use mcrs_minecraft_text::{Color, Style, Text};
use mcrs_minecraft_vanilla_chat::{ChatPlugin, JoinAnnouncerPlugin, LeaveAnnouncerPlugin};
use mcrs_minecraft_wire::Decode;

use crate::command::chat::line;
use crate::host_app::{self, PlayServer, sent_to};
use crate::mock_connection;

pub(super) const FAR: Uuid = Uuid::from_u128(1);
pub(super) const NEAR: Uuid = Uuid::from_u128(2);
pub(super) const JOINER: Uuid = Uuid::from_u128(3);

#[derive(Default)]
struct Crowd;

#[derive(Debug, PartialEq)]
enum Seen {
    Message(Text),
    Entries {
        every_action: bool,
        uuids: Vec<Uuid>,
    },
    Profile(Uuid),
    Unlisted(Uuid),
    GameMode(Uuid, GameMode),
    Latency(Vec<Uuid>),
    Chat(Uuid),
    Hat(Uuid, bool),
    Removed(Vec<Uuid>),
    Added(Uuid),
    EntitiesRemoved,
}

fn seen(packets: Vec<PacketPayload>) -> Vec<Seen> {
    let mut out = Vec::new();
    for packet in packets {
        match &packet {
            PacketPayload::SystemChat { content, .. } => {
                out.push(Seen::Message(content.clone()));
            }
            PacketPayload::PlayerInfo(_) => {
                for (id, body) in host_app::player_info(std::slice::from_ref(&packet)) {
                    out.push(list_packet(id, &body));
                }
            }
            PacketPayload::Replication(_) => {
                for (id, body) in host_app::replicated(std::slice::from_ref(&packet)) {
                    out.extend(replicated_packet(id, &body));
                }
            }
            _ => {}
        }
    }
    out
}

fn replicated_packet(id: i32, body: &[u8]) -> Option<Seen> {
    match id {
        ClientboundAddEntity::ID => {
            let add = ClientboundAddEntity::decode(&mut &body[..]).unwrap();
            Some(Seen::Added(add.uuid))
        }
        ClientboundRemoveEntities::ID => Some(Seen::EntitiesRemoved),
        ClientboundPlayerInfoUpdate::ID => Some(list_packet(id, body)),
        _ => None,
    }
}

fn received(session: PlayerSession, packets: Vec<OutboundPlayerPacket>) -> Vec<Seen> {
    let mut bridge = mock_connection::build_bridge_world();
    let (connection, mut outgoing) = mock_connection::spawn_mock_connection(&mut bridge);
    bridge.entity_mut(connection).insert(ConnectionState::Game);
    mock_connection::register_session(&mut bridge, session, connection);
    for packet in sent_to(session, packets) {
        bridge.write_message(to(session, packet));
    }
    mock_connection::run_system(&mut bridge, bridge_outbound);
    mock_connection::run_system(&mut bridge, dispatch_encode);
    outgoing
        .frames()
        .unwrap()
        .iter()
        .filter_map(|frame| match frame.id {
            ClientboundPlayerInfoRemove::ID => Some(list_packet(frame.id, &frame.body)),
            ClientboundPlayerChat::ID => {
                let chat = ClientboundPlayerChat::decode(&mut &frame.body[..]).unwrap();
                Some(Seen::Chat(chat.body.sender))
            }
            id => replicated_packet(id, &frame.body),
        })
        .collect()
}

fn list_packet(id: i32, body: &[u8]) -> Seen {
    if id == ClientboundPlayerInfoRemove::ID {
        let remove = ClientboundPlayerInfoRemove::decode(&mut &body[..]).unwrap();
        return Seen::Removed(remove.players);
    }
    assert_eq!(id, ClientboundPlayerInfoUpdate::ID);
    let update = ClientboundPlayerInfoUpdate::decode(&mut &body[..]).unwrap();
    let entry = &update.entries[0];
    match update.actions.into_bits() {
        0x01 => return Seen::Profile(entry.player_uuid),
        0x04 => return Seen::GameMode(entry.player_uuid, entry.game_mode),
        0x0c => {
            assert_eq!(
                (entry.game_mode, entry.listed),
                (GameMode::Survival, false),
                "PLIST-UNL-004"
            );
            return Seen::Unlisted(entry.player_uuid);
        }
        0x10 => {
            let uuids = update.entries.iter().map(|entry| entry.player_uuid);
            return Seen::Latency(uuids.collect());
        }
        0x80 => return Seen::Hat(entry.player_uuid, entry.show_hat),
        _ => {}
    }
    let every_action = update.actions.into_bits() == u8::MAX;
    assert!(
        update.entries.iter().all(|entry| entry.listed
            && entry.list_order == 0
            && entry.display_name.is_none()
            && entry.chat_session.is_none()),
        "PLIST-ENT-001: listed, order 0, no display name and no chat session"
    );
    let mut uuids: Vec<Uuid> = update
        .entries
        .iter()
        .map(|entry| entry.player_uuid)
        .collect();
    uuids.sort();
    Seen::Entries {
        every_action,
        uuids,
    }
}

fn joiner_message(key: &'static str) -> Seen {
    let name = player_display_name("Joiner", JOINER);
    Seen::Message(Text::translate(key, vec![name]).styled(Style::new().color(Color::YELLOW)))
}

fn entries(uuids: &[Uuid]) -> Seen {
    Seen::Entries {
        every_action: true,
        uuids: uuids.to_vec(),
    }
}

pub(super) struct Lobby {
    pub(super) server: PlayServer,
    pub(super) far: Entity,
    pub(super) near: Entity,
}

impl Lobby {
    pub(super) fn start() -> Self {
        Self::start_with(|_| {})
    }

    fn start_with(setup: impl FnOnce(&mut App)) -> Self {
        let mut app = host_app::make_host_app();
        setup(&mut app);
        app.add_plugins((ChatPlugin, JoinAnnouncerPlugin, LeaveAnnouncerPlugin));
        let mut server = PlayServer::start_in(
            app,
            &[
                ("minecraft:overworld", "minecraft:overworld"),
                ("minecraft:the_end", "minecraft:the_end"),
            ],
            &[],
            0,
        );
        let end = host_app::label_of(&server.app, "minecraft:the_end");
        let far = server.admit(end, FAR, "Far");
        server.ticks_all(3);
        let overworld = server.dim;
        let near = server.admit(overworld, NEAR, "Near");
        server.ticks_all(3);
        Self { server, far, near }
    }

    pub(super) fn session(&self, anchor: Entity) -> PlayerSession {
        self.server.session_of(anchor).unwrap()
    }

    pub(super) fn join(&mut self) -> (Entity, Vec<OutboundPlayerPacket>) {
        let overworld = self.server.dim;
        let joiner = self.server.admit(overworld, JOINER, "Joiner");
        let world = self.server.app.world_mut();
        let connection = world.get::<SessionConnection>(joiner).unwrap().entity();
        let profile = world.get::<GameProfile>(joiner).unwrap().clone();
        world.entity_mut(connection).insert(profile);
        world.trigger(Join { entity: connection });
        (joiner, self.server.ticks_all(3))
    }

    fn mark(&mut self, anchor: Entity, listing: Listing) {
        self.server.on_player(anchor, move |world, player| {
            let mut player = world.entity_mut(player);
            match listing {
                Listing::Listed => player.remove::<Unlisted<Crowd>>(),
                Listing::Unlisted => player.insert(Unlisted(Crowd)),
            };
        });
    }

    fn move_to_the_end(&mut self, anchor: Entity) -> Vec<OutboundPlayerPacket> {
        self.request_the_end(anchor);
        self.server.ticks_all(5)
    }

    pub(super) fn request_the_end(&mut self, anchor: Entity) {
        self.server.on_player(anchor, |world, player| {
            let transform = *world.get::<Transform>(player).unwrap();
            host_app::travel(world, player, "minecraft:the_end", transform);
        });
    }

    pub(super) fn disconnect(&mut self, anchor: Entity) -> Vec<OutboundPlayerPacket> {
        let world = self.server.app.world_mut();
        let connection = world.get::<SessionConnection>(anchor).unwrap().entity();
        let (raw, _frames) = mock_connection::make_mock_raw_connection();
        world
            .entity_mut(connection)
            .insert(ServerSideConnection { raw: Box::new(raw) })
            .remove::<ServerSideConnection>();
        self.server.ticks_all(5)
    }
}

#[test]
fn a_join_reaches_every_dimension_and_each_entry_comes_before_its_spawn() {
    let mut lobby = Lobby::start();
    let (far, near) = (lobby.session(lobby.far), lobby.session(lobby.near));
    let (joiner, packets) = lobby.join();
    let joiner = lobby.session(joiner);
    let joined = joiner_message("multiplayer.player.joined");
    let cases = [
        (
            "PLIST-SCP-001, PLIST-JOIN-001: a receiver in another dimension",
            far,
            vec![joined, entries(&[JOINER])],
        ),
        (
            "PLIST-JOIN-001: a receiver in range gets the entry before the spawn",
            near,
            vec![
                joiner_message("multiplayer.player.joined"),
                entries(&[JOINER]),
                Seen::Added(JOINER),
            ],
        ),
        (
            "PLIST-JOIN-002: the joiner gets every entry, its own included, before any spawn",
            joiner,
            vec![entries(&[FAR, NEAR, JOINER]), Seen::Added(NEAR)],
        ),
    ];
    for (rule, session, expected) in cases {
        let mut packets = sent_to(session, packets.clone());
        if session == joiner {
            let login = packets
                .iter()
                .position(|packet| matches!(packet, PacketPayload::PlayerLogin(_)))
                .unwrap();
            packets.drain(..login);
        }
        assert_eq!(seen(packets), expected, "{rule}");
    }
}

#[test]
fn a_departure_reaches_every_dimension_and_removes_the_entity_and_the_entry_once() {
    let mut lobby = Lobby::start();
    let (joiner, _) = lobby.join();
    let (far, near) = (lobby.session(lobby.far), lobby.session(lobby.near));
    let end = host_app::label_of(&lobby.server.app, "minecraft:the_end");
    let last_line = Text::plain("The last line of the player");
    for receiver in [far, near] {
        let line = system_message(receiver, &last_line);
        lobby.server.at_tick_start_in(end, move |world| {
            world
                .resource_mut::<Messages<OutboundPlayerPacket>>()
                .write(line);
        });
    }
    let packets = lobby.disconnect(joiner);
    let line = || Seen::Message(last_line.clone());
    let left = || joiner_message("multiplayer.player.left");
    let cases = [
        (
            "PLIST-DEP-001: a receiver in another dimension gets no remove_entities",
            far,
            vec![line(), left(), Seen::Removed(vec![JOINER])],
        ),
        (
            "PLIST-DEP-001: a receiver that tracks the player gets both removals, in either order",
            near,
            vec![
                line(),
                left(),
                Seen::Removed(vec![JOINER]),
                Seen::EntitiesRemoved,
            ],
        ),
    ];
    for (rule, session, expected) in cases {
        let mut seen = seen(sent_to(session, packets.clone()));
        seen.sort_by_key(|seen| *seen == Seen::EntitiesRemoved);
        assert_eq!(seen, expected, "{rule}");
    }
}

#[test]
fn only_a_change_of_the_hat_bit_sends_a_hat_update_to_every_player() {
    let mut lobby = Lobby::start();
    let far = lobby.session(lobby.far);
    let information = |parts: DisplayedSkinParts| {
        ServerboundClientInformation(ClientInformation {
            displayed_skin_parts: parts,
            ..client_information(2)
        })
    };
    let mut hats = Vec::new();
    for parts in [
        DisplayedSkinParts::new(),
        DisplayedSkinParts::new().with_hat(true),
        DisplayedSkinParts::new().with_hat(true).with_cape(true),
        DisplayedSkinParts::new(),
    ] {
        lobby.server.queue(lobby.near, &information(parts));
        hats.extend(seen(sent_to(far, lobby.server.ticks_all(1))));
    }
    assert_eq!(
        hats,
        [Seen::Hat(NEAR, true), Seen::Hat(NEAR, false)],
        "PLIST-UPD-002"
    );

    let overworld = lobby.server.dim;
    let joiner = lobby.server.admit(overworld, JOINER, "Joiner");
    let hat = information(DisplayedSkinParts::new().with_hat(true));
    lobby.server.queue(joiner, &hat);
    assert_eq!(
        seen(sent_to(far, lobby.server.ticks_all(3))),
        [entries(&[JOINER])],
        "the entry of the join brings the hat, and no update repeats it"
    );
    lobby
        .server
        .queue(joiner, &information(DisplayedSkinParts::new()));
    assert_eq!(
        seen(sent_to(far, lobby.server.ticks_all(1))),
        [Seen::Hat(JOINER, false)],
        "the entry held the hat"
    );
}

fn unlist_strangers(added: On<Add<Player>>, profiles: Query<&GameProfile>, mut commands: Commands) {
    if profiles
        .get(added.entity)
        .is_ok_and(|profile| profile.id.as_u128() >= JOINER.as_u128())
    {
        commands.entity(added.entity).insert(Unlisted(Crowd));
    }
}

#[test]
fn a_player_that_is_unlisted_from_its_first_tick_gives_the_others_no_entry() {
    let mut lobby = Lobby::start();
    lobby.server.at_tick_start(|world| {
        world.add_observer(unlist_strangers);
    });
    let (far, near) = (lobby.session(lobby.far), lobby.session(lobby.near));
    let (anchor, packets) = lobby.join();
    let joiner = lobby.session(anchor);

    assert_eq!(
        seen(sent_to(far, packets.clone())),
        [joiner_message("multiplayer.player.joined")],
        "PLIST-UNL-002: a receiver out of range gets only the join message"
    );
    assert_eq!(
        received(near, packets.clone()),
        [Seen::Profile(JOINER), Seen::Added(JOINER)],
        "PLIST-UNL-003"
    );
    assert_eq!(
        received(joiner, packets),
        [entries(&[FAR, NEAR, JOINER]), Seen::Added(NEAR)],
        "PLIST-UNL-002: its own client lists it"
    );
}

#[test]
fn a_change_of_the_reasons_reaches_the_others_and_not_its_own_client() {
    let mut lobby = Lobby::start();
    let (anchor, _) = lobby.join();
    let sessions = [
        lobby.session(lobby.far),
        lobby.session(lobby.near),
        lobby.session(anchor),
    ];
    let cases = [
        (Listing::Unlisted, vec![Seen::Unlisted(JOINER)]),
        (Listing::Unlisted, Vec::new()),
        (Listing::Listed, vec![entries(&[JOINER])]),
        (Listing::Listed, Vec::new()),
    ];
    for (listing, expected) in cases {
        lobby.mark(anchor, listing);
        let packets = lobby.server.ticks_all(3);
        for (session, expected) in sessions.iter().zip([&expected, &expected, &Vec::new()]) {
            assert_eq!(
                &received(*session, packets.clone()),
                expected,
                "PLIST-UNL-004: {listing:?}"
            );
        }
    }
}

#[test]
fn a_relisted_player_has_its_entry_before_its_chat_and_its_spawn() {
    let mut lobby = Lobby::start();
    lobby.server.at_tick_start(|world| {
        world.add_observer(unlist_strangers);
    });
    let near = lobby.session(lobby.near);
    let (anchor, _) = lobby.join();

    lobby.server.on_player(anchor, |world, player| {
        world.entity_mut(player).insert(HiddenEntity(Crowd));
    });
    let hidden = lobby.server.ticks_all(3);
    assert_eq!(received(near, hidden), [Seen::EntitiesRemoved]);

    lobby.server.on_player(anchor, |world, player| {
        world
            .entity_mut(player)
            .remove::<(HiddenEntity<Crowd>, Unlisted<Crowd>)>();
    });
    lobby.server.queue(anchor, &line("hello"));
    let packets = lobby.server.ticks_all(3);
    let received = received(near, packets);
    assert_eq!(received[0], entries(&[JOINER]), "PLIST-UNL-004");
    assert_eq!(received.len(), 3, "{received:?}");
    assert!(received.contains(&Seen::Chat(JOINER)), "{received:?}");
    assert!(received.contains(&Seen::Added(JOINER)), "{received:?}");
}

#[test]
fn a_hidden_listed_player_stays_in_the_list() {
    let mut lobby = Lobby::start();
    lobby.server.on_player(lobby.near, |world, near| {
        world.entity_mut(near).insert(HiddenEntity(Crowd));
    });
    let far = lobby.session(lobby.far);
    let packets = lobby.server.ticks_all(3);
    assert_eq!(received(far, packets), []);

    let (joiner, packets) = lobby.join();
    let joiner = lobby.session(joiner);
    assert_eq!(received(joiner, packets), [entries(&[FAR, NEAR, JOINER])]);
}

#[test]
fn an_update_of_an_unlisted_player_goes_to_its_own_client_and_its_removal_to_all() {
    let mut lobby = Lobby::start();
    let (far, near) = (lobby.session(lobby.far), lobby.session(lobby.near));
    lobby.mark(lobby.near, Listing::Unlisted);
    lobby.server.ticks_all(1);

    lobby.server.on_player(lobby.near, |world, player| {
        world.get_mut::<PlayerGameMode>(player).unwrap().0 = GameMode::Spectator;
    });
    let hat = ServerboundClientInformation(ClientInformation {
        displayed_skin_parts: DisplayedSkinParts::new().with_hat(true),
        ..client_information(2)
    });
    lobby.server.queue(lobby.near, &hat);
    let packets = lobby.server.ticks_all(3);
    assert_eq!(received(far, packets.clone()), [], "PLIST-UNL-002");
    let own = received(near, packets);
    assert_eq!(own.len(), 2, "{own:?}");
    assert!(own.contains(&Seen::GameMode(NEAR, GameMode::Spectator)));
    assert!(own.contains(&Seen::Hat(NEAR, true)));

    for anchor in [lobby.far, lobby.near] {
        lobby.server.measure(anchor, 30);
    }
    let packets = lobby.server.ticks_all(600);
    assert_eq!(
        received(far, packets.clone()),
        [Seen::Latency(vec![FAR])],
        "PLIST-UNL-002"
    );
    assert_eq!(
        received(near, packets),
        [Seen::Latency(vec![FAR]), Seen::Latency(vec![NEAR])]
    );

    let packets = lobby.disconnect(lobby.near);
    assert_eq!(
        received(far, packets),
        [Seen::Removed(vec![NEAR])],
        "PLIST-UNL-005"
    );
}

#[test]
fn an_unlisted_player_stays_unlisted_in_another_dimension() {
    let mut lobby = Lobby::start();
    let far = lobby.session(lobby.far);
    lobby.mark(lobby.near, Listing::Unlisted);
    lobby.server.ticks_all(1);

    let packets = lobby.move_to_the_end(lobby.near);
    assert_eq!(
        received(far, packets),
        [Seen::Profile(NEAR), Seen::Added(NEAR)],
        "PLIST-UNL-001, PLIST-UNL-003"
    );
}

#[test]
fn a_joiner_gets_the_listed_players_of_a_crowd_and_itself() {
    let mut server = PlayServer::start(host_app::make_host_app(), &[], 0);
    fn unlist_after_twenty(
        added: On<Add<Player>>,
        profiles: Query<&GameProfile>,
        mut commands: Commands,
    ) {
        if profiles
            .get(added.entity)
            .is_ok_and(|profile| (21..=200).contains(&profile.id.as_u128()))
        {
            commands.entity(added.entity).insert(Unlisted(Crowd));
        }
    }
    server.at_tick_start(move |world| {
        world.add_observer(unlist_after_twenty);
    });
    let dim = server.dim;
    for number in 1..=200 {
        server.admit(dim, Uuid::from_u128(number), &format!("Player{number}"));
    }
    server.ticks_all(3);
    let joiner = Uuid::from_u128(201);
    let anchor = server.admit(dim, joiner, "Player201");
    let session = server.session_of(anchor).unwrap();
    let packets = server.ticks_all(3);

    let lists: Vec<Seen> = received(session, packets)
        .into_iter()
        .filter(|seen| matches!(seen, Seen::Entries { .. }))
        .collect();
    let expected: Vec<Uuid> = (1..=20).map(Uuid::from_u128).chain([joiner]).collect();
    assert_eq!(lists, [entries(&expected)], "PLIST-JOIN-002, PLIST-UNL-002");
}

#[derive(Clone)]
struct ChatAfterLogin;

impl Plugin for ChatAfterLogin {
    fn build(&self, app: &mut App) {
        app.add_systems(Last, chat_to_all_after_login);
    }
}

fn chat_to_all_after_login(mut packets: ResMut<Messages<OutboundPlayerPacket>>) {
    let logged_in = packets
        .iter_current_update_messages()
        .any(|packet| matches!(packet.data, PacketPayload::PlayerLogin(_)));
    if logged_in {
        packets.write(announce_to(
            PacketTarget::AllPlayers,
            &Text::plain("to all"),
        ));
    }
}

#[test]
fn a_chat_to_all_after_a_login_reaches_the_joiner_after_its_list() {
    let mut lobby = Lobby::start_with(|app| {
        app.add_dimension_plugin(ChatAfterLogin);
    });
    let (anchor, packets) = lobby.join();
    let joiner = lobby.session(anchor);
    let mut packets = sent_to(joiner, packets);
    let login = packets
        .iter()
        .position(|packet| matches!(packet, PacketPayload::PlayerLogin(_)))
        .unwrap();
    packets.drain(..login);
    assert_eq!(
        seen(packets),
        [
            entries(&[FAR, NEAR, JOINER]),
            Seen::Message(Text::plain("to all")),
            Seen::Added(NEAR),
        ],
        "PLIST-JOIN-002"
    );
}

#[test]
fn a_uuid_that_leaves_and_joins_again_as_unlisted_is_seen_as_unlisted() {
    let mut lobby = Lobby::start();
    let near = lobby.session(lobby.near);
    let (anchor, first) = lobby.join();
    let mut wire = first;
    wire.extend(lobby.disconnect(anchor));
    lobby.server.at_tick_start(|world| {
        world.add_observer(unlist_strangers);
    });
    let (_, second) = lobby.join();
    wire.extend(second);

    let received = received(near, wire);
    assert_eq!(
        received.first(),
        Some(&entries(&[JOINER])),
        "PLIST-JOIN-001: the first join lists the player"
    );
    let rejoin = &received[received.len() - 2..];
    assert_eq!(
        rejoin,
        [Seen::Profile(JOINER), Seen::Added(JOINER)],
        "PLIST-UNL-003"
    );
    let between = &received[..received.len() - 2];
    assert!(
        between.contains(&Seen::Removed(vec![JOINER])),
        "{between:?}"
    );
    assert!(!between[1..].contains(&entries(&[JOINER])), "{between:?}");
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    uuid: Uuid,
    name: Option<Text>,
    order: i32,
    ping: i32,
}

const PING: u8 = 0x10;
const NAME: u8 = 0x20;
const ORDER: u8 = 0x40;
const EVERY_FIELD: u8 = u8::MAX;

fn rows(session: PlayerSession, packets: &[OutboundPlayerPacket]) -> Vec<(u8, Vec<Row>)> {
    host_app::player_info(&sent_to(session, packets.to_vec()))
        .into_iter()
        .map(|(id, body)| {
            assert_eq!(id, ClientboundPlayerInfoUpdate::ID);
            let update = ClientboundPlayerInfoUpdate::decode(&mut &body[..]).unwrap();
            let mut rows: Vec<Row> = update
                .entries
                .iter()
                .map(|entry| Row {
                    uuid: entry.player_uuid,
                    name: entry
                        .display_name
                        .as_ref()
                        .map(|name| name.to_text().unwrap()),
                    order: entry.list_order,
                    ping: entry.ping,
                })
                .collect();
            rows.sort_by_key(|row| row.uuid);
            (update.actions.into_bits(), rows)
        })
        .collect()
}

fn headers(session: PlayerSession, packets: &[OutboundPlayerPacket]) -> Vec<(Text, Text)> {
    sent_to(session, packets.to_vec())
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::TabList(list) => Some((
                list.header.to_text().unwrap(),
                list.footer.to_text().unwrap(),
            )),
            _ => None,
        })
        .collect()
}

fn vanilla_row(uuid: Uuid) -> Row {
    Row {
        uuid,
        name: None,
        order: 0,
        ping: 0,
    }
}

#[test]
fn a_tab_look_reaches_every_client_and_goes_with_the_player_until_its_removal() {
    let mut lobby = Lobby::start();
    let (far, near) = (lobby.session(lobby.far), lobby.session(lobby.near));
    let red = Text::plain("[A] ").styled(Style::new().color(Color::RED));
    let look = (
        TabPrefix(red.clone()),
        TabName(Text::plain("Neo")),
        TabOrder(5),
        TabHeader(Text::plain("top")),
    );
    lobby.server.on_player(lobby.near, move |world, player| {
        world.entity_mut(player).insert(look);
    });
    let packets = lobby.server.ticks_all(3);
    let far_rows = rows(far, &packets);
    let [(fields, changed)] = &far_rows[..] else {
        panic!("one update of one row: {far_rows:?}");
    };
    assert_eq!(*fields, NAME | ORDER);
    let shown = changed[0].clone();
    assert!(shown.order > 0, "above the players without an order");
    assert_eq!(
        *changed,
        [Row {
            name: Some(Text::plain("").child(red).child(Text::plain("Neo"))),
            order: shown.order,
            ..vanilla_row(NEAR)
        }]
    );
    assert_eq!(rows(near, &packets), far_rows);
    assert_eq!(
        headers(near, &packets),
        [(Text::plain("top"), Text::plain(""))]
    );
    assert_eq!(headers(far, &packets), []);

    let packets = lobby.move_to_the_end(lobby.near);
    for session in [far, near] {
        assert_eq!(rows(session, &packets), [], "the row did not change");
        assert_eq!(headers(session, &packets), []);
    }
    let (joiner, packets) = lobby.join();
    let joined = rows(lobby.session(joiner), &packets);
    assert_eq!(
        joined,
        [(
            EVERY_FIELD,
            vec![vanilla_row(FAR), shown, vanilla_row(JOINER)]
        )]
    );

    let end = host_app::label_of(&lobby.server.app, "minecraft:the_end");
    lobby.server.on_player_in(end, lobby.near, |world, player| {
        world
            .entity_mut(player)
            .remove::<(TabPrefix, TabName, TabOrder, TabHeader)>();
    });
    let packets = lobby.server.ticks_all(3);
    assert_eq!(
        rows(far, &packets),
        [(NAME | ORDER, vec![vanilla_row(NEAR)])]
    );
    assert_eq!(
        headers(near, &packets),
        [(Text::plain(""), Text::plain(""))]
    );
}

#[test]
fn a_look_of_an_unlisted_player_reaches_the_others_only_with_its_new_entry() {
    let mut lobby = Lobby::start();
    let (far, near) = (lobby.session(lobby.far), lobby.session(lobby.near));
    lobby.mark(lobby.near, Listing::Unlisted);
    lobby.server.ticks_all(1);

    let name = Text::plain("Neo");
    let look = (
        TabName(name.clone()),
        TabPing(77),
        TabFooter(Text::plain("bottom")),
    );
    lobby.server.on_player(lobby.near, move |world, player| {
        world.entity_mut(player).insert(look);
    });
    let packets = lobby.server.ticks_all(3);
    let shown = Row {
        name: Some(name),
        ping: 77,
        ..vanilla_row(NEAR)
    };
    assert_eq!(rows(far, &packets), []);
    assert_eq!(rows(near, &packets), [(PING | NAME, vec![shown.clone()])]);

    for anchor in [lobby.far, lobby.near] {
        lobby.server.measure(anchor, 30);
    }
    let packets = lobby.server.ticks_all(600);
    let measured = Row {
        ping: 30,
        ..vanilla_row(FAR)
    };
    for session in [far, near] {
        assert_eq!(
            rows(session, &packets),
            [(PING, vec![measured.clone()])],
            "the period sends only a measured ping"
        );
    }

    lobby.mark(lobby.near, Listing::Listed);
    let packets = lobby.server.ticks_all(3);
    assert_eq!(rows(far, &packets), [(EVERY_FIELD, vec![shown])]);
    assert_eq!(rows(near, &packets), []);

    lobby.disconnect(lobby.near);
    let overworld = lobby.server.dim;
    lobby.near = lobby.server.admit(overworld, NEAR, "Near");
    let packets = lobby.server.ticks_all(3);
    assert_eq!(
        rows(far, &packets),
        [(EVERY_FIELD, vec![vanilla_row(NEAR)])],
        "a look ends with the visit"
    );
}
