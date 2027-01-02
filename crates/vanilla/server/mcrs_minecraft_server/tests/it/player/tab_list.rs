use std::cmp::Reverse;
use std::collections::BTreeMap;

use bevy_ecs::children;
use bevy_ecs::entity::Entity;
use bevy_ecs::hierarchy::Children;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, World};
use bytes::Bytes;
use mcrs_minecraft_dimension_job_fixtures::JobAnswer;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{Hidden, Sees};
use mcrs_minecraft_engine_tab_list::{
    DefaultTabList, OnlyFor, TabColumn, TabFooter, TabGameMode, TabHeader, TabLimit, TabList,
    TabName, TabOrder, TabPlayer, TabPlayers, TabPrefix, TabSkin, TabText, ViewsList,
};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_item_registries::registry_names::SetForm;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_profile::{ProfileProperties, Property};
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundPlayerInfoRemove, ClientboundPlayerInfoUpdate,
};
use mcrs_minecraft_text::{RawText, Text};
use mcrs_minecraft_wire::Decode;

use super::player_list::{FAR, JOINER, Lobby, NEAR};
use crate::host_app::{self, PlayServer, sent_to};
use crate::support::sand_as_tag_and_as_members;

const PROFILE: u8 = 0x01;
const GAME_MODE: u8 = 0x04;
const LISTED: u8 = 0x08;
const PING: u8 = 0x10;
const NAME: u8 = 0x20;
const ORDER: u8 = 0x40;

#[derive(Clone, Debug, PartialEq)]
struct Table {
    header: Text,
    footer: Text,
    columns: Vec<Vec<Text>>,
}

impl Table {
    fn of(rows: &[&'static str]) -> Self {
        Self {
            header: Text::plain(""),
            footer: Text::plain(""),
            columns: vec![rows.iter().map(|&row| Text::plain(row)).collect()],
        }
    }
}

#[derive(Debug, PartialEq)]
struct Known {
    table: Table,
    players: Vec<String>,
    spawned: Vec<String>,
}

impl Known {
    fn of(table: Table, players: &[&str], spawned: &[&str]) -> Self {
        let owned = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
        Self {
            table,
            players: owned(players),
            spawned: owned(spawned),
        }
    }
}

#[derive(Default)]
struct Crowd;

#[derive(Clone, Debug, Default, PartialEq)]
struct Entry {
    username: String,
    listed: bool,
    game_mode: GameMode,
    ping: i32,
    name: Option<Text>,
    order: i32,
    textures: Option<String>,
}

struct Client {
    session: PlayerSession,
    entries: BTreeMap<Uuid, Entry>,
    table: Table,
    touched: Vec<Uuid>,
    spawned: Vec<String>,
}

impl Client {
    fn new(session: PlayerSession) -> Self {
        Self {
            session,
            entries: BTreeMap::new(),
            table: Table::of(&[]),
            touched: Vec::new(),
            spawned: Vec::new(),
        }
    }

    fn known(&self) -> Known {
        let players = self.entries.values().map(|entry| entry.username.clone());
        let mut players: Vec<String> = players.filter(|name| !name.is_empty()).collect();
        players.sort_unstable();
        Known {
            table: self.table.clone(),
            players,
            spawned: self.spawned.clone(),
        }
    }

    fn read(&mut self, packets: &[OutboundPlayerPacket]) -> Table {
        self.touched.clear();
        self.spawned.clear();
        for packet in sent_to(self.session, packets.to_vec()) {
            if let PacketPayload::TabList(list) = &packet {
                self.table.header = list.header.to_text().unwrap();
                self.table.footer = list.footer.to_text().unwrap();
            }
            for (id, body) in host_app::replicated(std::slice::from_ref(&packet)) {
                if id == ClientboundAddEntity::ID {
                    let add = ClientboundAddEntity::decode(&mut &body[..]).unwrap();
                    let entry = self.entries.get(&add.uuid);
                    let entry = entry.expect("PLIST-JOIN-004: the entry comes before the spawn");
                    self.spawned.push(entry.username.clone());
                }
            }
            for (id, body) in host_app::player_info(&[packet]) {
                if id == ClientboundPlayerInfoRemove::ID {
                    let remove = ClientboundPlayerInfoRemove::decode(&mut &body[..]).unwrap();
                    for uuid in remove.players {
                        self.entries.remove(&uuid);
                        self.touched.push(uuid);
                    }
                } else {
                    let update = ClientboundPlayerInfoUpdate::decode(&mut &body[..]).unwrap();
                    self.update(&update);
                }
            }
        }
        self.table.columns = self.columns();
        self.table.clone()
    }

    fn update(&mut self, update: &ClientboundPlayerInfoUpdate<'_>) {
        let has = |field| update.actions.into_bits() & field != 0;
        for new in update.entries.iter() {
            self.touched.push(new.player_uuid);
            if has(PROFILE) {
                let entry = self.entries.entry(new.player_uuid).or_default();
                entry.username = new.username.to_string();
                entry.textures = new.properties.first().map(|skin| skin.value.clone());
            }
            let entry = self.entries.get_mut(&new.player_uuid).unwrap();
            if has(GAME_MODE) {
                entry.game_mode = new.game_mode;
            }
            if has(LISTED) {
                entry.listed = new.listed;
            }
            if has(PING) {
                entry.ping = new.ping;
            }
            if has(NAME) {
                let name = new.display_name.as_ref();
                entry.name = name.map(|name| name.to_text().unwrap());
            }
            if has(ORDER) {
                entry.order = new.list_order;
            }
        }
    }

    fn columns(&self) -> Vec<Vec<Text>> {
        let mut listed: Vec<&Entry> = self.entries.values().filter(|entry| entry.listed).collect();
        listed.sort_by_key(|entry| (Reverse(entry.order), &entry.username));
        let columns = listed.len().div_ceil(20).max(1);
        let height = listed.len().div_ceil(columns).max(1);
        let blank = Text::plain("");
        listed
            .chunks(height)
            .map(|column| {
                let mut texts: Vec<Text> = column
                    .iter()
                    .map(|entry| {
                        let username = || Text::plain(entry.username.clone());
                        entry.name.clone().unwrap_or_else(username)
                    })
                    .collect();
                while texts.last() == Some(&blank) {
                    texts.pop();
                }
                texts
            })
            .collect()
    }
}

struct Watched {
    lobby: Lobby,
    joiner: Entity,
    far: Client,
    near: Client,
    joined: Client,
}

impl Watched {
    fn start() -> Self {
        Self::join(Lobby::start())
    }

    fn join(mut lobby: Lobby) -> Self {
        let [mut far, mut near] = [lobby.far, lobby.near].map(|anchor| {
            let mut client = Client::new(lobby.session(anchor));
            for (uuid, username) in [(FAR, "Far"), (NEAR, "Near")] {
                let entry = Entry {
                    username: username.to_owned(),
                    listed: true,
                    ..Entry::default()
                };
                client.entries.insert(uuid, entry);
            }
            client
        });
        let (joiner, packets) = lobby.join();
        let mut joined = Client::new(lobby.session(joiner));
        for client in [&mut far, &mut near, &mut joined] {
            client.read(&packets);
        }
        Self {
            lobby,
            joiner,
            far,
            near,
            joined,
        }
    }

    fn known(&self) -> [Known; 3] {
        [&self.far, &self.near, &self.joined].map(Client::known)
    }

    fn tables(&mut self) -> [Table; 3] {
        let packets = self.lobby.server.ticks_all(3);
        [&mut self.far, &mut self.near, &mut self.joined].map(|client| client.read(&packets))
    }

    fn tables_to<R: Send + 'static>(
        &mut self,
        job: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> ([Table; 3], R) {
        let (packets, answer) = self.lobby.server.ticks_all_to(3, job);
        let clients = [&mut self.far, &mut self.near, &mut self.joined];
        (clients.map(|client| client.read(&packets)), answer)
    }

    fn view(&mut self, anchor: Entity, list: Entity) {
        self.lobby.server.on_player(anchor, move |world, player| {
            world.entity_mut(player).insert(ViewsList(list));
        });
    }
}

fn set_mode(server: &PlayServer, anchor: Entity, mode: GameMode) {
    server.on_player(anchor, move |world, player| {
        world.get_mut::<PlayerGameMode>(player).unwrap().0 = mode;
    });
}

fn arena_of_strangers(lobby: &mut Lobby) -> JobAnswer<Entity> {
    lobby.server.at_tick_start(|world| {
        let arena = (TabList, children![row("Arena"), TabPlayers::Viewers]);
        let arena = world.spawn(arena).id();
        world.add_observer(move |added: On<Add<Player>>, mut commands: Commands| {
            commands.entity(added.entity).insert(ViewsList(arena));
        });
        arena
    })
}

fn row(text: &'static str) -> TabText {
    TabText(Text::plain(text))
}

fn vanilla() -> Table {
    Table::of(&["Far", "Joiner", "Near"])
}

#[test]
fn a_default_list_gives_the_columns_and_the_header_of_its_author() {
    let mut watched = Watched::start();
    watched
        .lobby
        .server
        .on_player(watched.lobby.near, |world, near| {
            world
                .entity_mut(near)
                .insert(TabHeader(Text::plain("Near only")));
        });
    let star = Text::plain("* ");
    watched.lobby.server.app.world_mut().spawn((
        TabList,
        DefaultTabList,
        TabHeader(Text::plain("Server")),
        TabFooter(Text::plain("mc.example.org")),
        children![
            (TabColumn, children![row("Players"), TabPlayers::Everyone]),
            (
                TabColumn,
                children![
                    row("Stars"),
                    (TabPlayers::Everyone, TabPrefix(star.clone()))
                ]
            ),
            (TabColumn, children![row("Rules"), row("Be kind")]),
        ],
    ));

    let texts = |rows: &[&'static str]| rows.iter().map(|&row| Text::plain(row)).collect();
    let starred = |name| Text::plain("").child(star.clone()).child(Text::plain(name));
    let table = Table {
        header: Text::plain("Server"),
        footer: Text::plain("mc.example.org"),
        columns: vec![
            texts(&["Players", "Far", "Joiner", "Near"]),
            vec![
                Text::plain("Stars"),
                starred("Far"),
                starred("Joiner"),
                starred("Near"),
            ],
            texts(&["Rules", "Be kind"]),
        ],
    };
    let of_near = Table {
        header: Text::plain("Near only"),
        ..table.clone()
    };
    assert_eq!(watched.tables(), [table.clone(), of_near, table]);
}

#[test]
fn a_header_that_does_not_encode_shows_the_header_of_the_list() {
    let mut watched = Watched::start();
    watched
        .lobby
        .server
        .on_player(watched.lobby.near, |world, near| {
            world
                .entity_mut(near)
                .insert(TabHeader(Text::plain("a".repeat(70_000))));
        });
    watched.lobby.server.app.world_mut().spawn((
        TabList,
        DefaultTabList,
        TabHeader(Text::plain("Server")),
        children![(TabColumn, children![row("Players"), TabPlayers::Everyone])],
    ));

    let headers: Vec<_> = watched
        .tables()
        .into_iter()
        .map(|table| table.header)
        .collect();
    assert_eq!(headers, vec![Text::plain("Server"); 3]);
}

#[test]
fn a_list_of_an_arena_shows_its_viewers_until_its_despawn() {
    let mut watched = Watched::start();
    let arena = watched
        .lobby
        .server
        .on_player(watched.lobby.near, |world, near| {
            let arena = (TabList, children![row("Arena"), TabPlayers::Viewers]);
            let arena = world.spawn(arena).id();
            world.entity_mut(near).insert(ViewsList(arena));
            arena
        });
    assert_eq!(
        watched.tables(),
        [vanilla(), Table::of(&["Arena", "Near"]), vanilla()]
    );

    let arena = arena.take().expect("the dimension ran its tick");
    watched.view(watched.joiner, arena);
    let both = Table::of(&["Arena", "Joiner", "Near"]);
    assert_eq!(watched.tables(), [vanilla(), both.clone(), both]);

    watched.lobby.server.at_tick_start(move |world| {
        world.despawn(arena);
    });
    assert_eq!(watched.tables(), [vanilla(), vanilla(), vanilla()]);
}

#[test]
fn a_viewer_of_a_list_gets_the_list_of_the_next_dimension_in_one_step() {
    let mut watched = Watched::start();
    let end = host_app::label_of(&watched.lobby.server.app, "minecraft:the_end");
    for (dimension, name) in [(watched.lobby.server.dim, "Overworld"), (end, "End")] {
        watched
            .lobby
            .server
            .at_tick_start_in(dimension, move |world| {
                world.spawn((
                    TabList,
                    DefaultTabList,
                    children![row(name), TabPlayers::Dimension],
                ));
            });
    }
    let near = watched.lobby.near;
    watched.lobby.server.on_player(near, |world, near| {
        let arena = world.spawn((TabList, children![row("Arena")])).id();
        world.entity_mut(near).insert(ViewsList(arena));
    });
    assert_eq!(
        watched.tables(),
        [
            Table::of(&["End", "Far"]),
            Table::of(&["Arena"]),
            Table::of(&["Overworld", "Joiner", "Near"]),
        ]
    );

    watched.lobby.request_the_end(near);
    let mut seen: Vec<Table> = (0..5)
        .map(|_| {
            let packets = watched.lobby.server.ticks_all(1);
            watched.near.read(&packets)
        })
        .collect();
    seen.dedup();
    assert_eq!(
        seen,
        [Table::of(&["Arena"]), Table::of(&["End", "Far", "Near"])]
    );
}

#[test]
fn a_new_child_between_two_children_changes_only_its_own_entry() {
    let mut watched = Watched::start();
    let list = watched.lobby.server.at_tick_start(|world| {
        world
            .spawn((
                TabList,
                DefaultTabList,
                children![row("first"), row("last"), TabPlayers::Everyone],
            ))
            .id()
    });
    watched.tables();
    let list = list.take().expect("the dimension ran its tick");
    watched.lobby.server.at_tick_start(move |world| {
        let middle = world.spawn(row("middle")).id();
        world.entity_mut(list).insert_children(1, &[middle]);
    });

    let table = Table::of(&["first", "middle", "last", "Far", "Joiner", "Near"]);
    assert_eq!(watched.tables(), [vanilla(), table.clone(), table]);
    for client in [&watched.near, &watched.joined] {
        assert_eq!(client.touched.len(), 1, "{:?}", client.touched);
    }
}

#[test]
fn a_client_holds_the_players_that_its_list_does_not_show() {
    let all = ["Far", "Joiner", "Near"];
    let mut lobby = Lobby::start();
    let quiet = lobby.server.on_player(lobby.near, |world, near| {
        let quiet = world.spawn((TabList, children![row("Quiet")])).id();
        world.entity_mut(near).insert(ViewsList(quiet));
        quiet
    });
    let arena = arena_of_strangers(&mut lobby);

    let mut watched = Watched::join(lobby);
    let in_arena = Table::of(&["Arena", "Joiner"]);
    assert_eq!(
        watched.known(),
        [
            Known::of(vanilla(), &all, &[]),
            Known::of(Table::of(&["Quiet"]), &all, &["Joiner"]),
            Known::of(in_arena, &all, &["Near"]),
        ]
    );

    set_mode(
        &watched.lobby.server,
        watched.lobby.near,
        GameMode::Spectator,
    );
    watched.tables();
    let touched = [&watched.far, &watched.near, &watched.joined].map(|client| &client.touched[..]);
    assert_eq!(
        touched,
        [&[NEAR][..], &[NEAR], &[]],
        "its own client and the clients that list it"
    );

    let packets = watched.lobby.disconnect(watched.lobby.far);
    watched.near.read(&packets);
    watched.joined.read(&packets);
    let [arena, quiet] =
        [arena, quiet].map(|list| list.take().expect("the dimension ran its tick"));
    watched.lobby.server.at_tick_start(move |world| {
        world.despawn(arena);
        world.despawn(quiet);
    });
    watched.tables();
    let [_, near, joined] = watched.known();
    let known = || Known::of(Table::of(&["Joiner", "Near"]), &["Joiner", "Near"], &[]);
    assert_eq!([near, joined], [known(), known()]);
}

#[test]
fn a_client_keeps_its_own_game_mode_when_its_list_does_not_show_it() {
    use GameMode::{Creative, Spectator, Survival};
    let mut watched = Watched::start();
    let near = watched.lobby.near;
    let modes = |watched: &mut Watched| {
        watched.tables();
        [&watched.far, &watched.near, &watched.joined].map(|client| client.entries[&NEAR].game_mode)
    };
    set_mode(&watched.lobby.server, near, Spectator);
    assert_eq!(modes(&mut watched), [Spectator; 3]);

    let quiet = watched.lobby.server.at_tick_start(|world| {
        let quiet = (TabList, DefaultTabList, children![row("Quiet")]);
        world.spawn(quiet).id()
    });
    assert_eq!(modes(&mut watched), [Spectator, Spectator, Survival]);
    assert_eq!(watched.near.table, Table::of(&["Quiet"]));

    set_mode(&watched.lobby.server, near, Creative);
    assert_eq!(modes(&mut watched), [Creative, Creative, Survival]);

    let quiet = quiet.take().expect("the dimension ran its tick");
    watched.lobby.server.at_tick_start(move |world| {
        world.despawn(quiet);
    });
    assert_eq!(modes(&mut watched), [Creative; 3]);
}

#[test]
fn a_player_that_is_not_hidden_any_more_comes_unlisted_to_a_list_without_it() {
    let all = ["Far", "Joiner", "Near"];
    let mut lobby = Lobby::start();
    let near = lobby.near;
    lobby.server.on_player(near, |world, near| {
        world.entity_mut(near).insert(Hidden(Crowd));
    });
    lobby.server.ticks_all(1);
    arena_of_strangers(&mut lobby);

    let mut watched = Watched::join(lobby);
    let in_arena = || Table::of(&["Arena", "Joiner"]);
    let [_, _, joined] = watched.known();
    assert_eq!(joined, Known::of(in_arena(), &["Far", "Joiner"], &[]));

    watched.lobby.server.on_player(near, |world, near| {
        world.entity_mut(near).remove::<Hidden<Crowd>>();
    });
    watched.tables();
    assert_eq!(
        watched.known(),
        [
            Known::of(vanilla(), &all, &[]),
            Known::of(vanilla(), &all, &[]),
            Known::of(in_arena(), &all, &["Near"]),
        ]
    );
}

#[test]
fn a_vanished_player_has_a_row_only_for_itself_and_for_a_viewer_that_sees_its_reason() {
    let mut watched = Watched::start();
    watched
        .lobby
        .server
        .on_player(watched.lobby.near, |world, near| {
            world.entity_mut(near).insert(Hidden(Crowd));
        });
    let others = || Table::of(&["Far", "Joiner"]);
    assert_eq!(watched.tables(), [others(), vanilla(), others()]);

    watched
        .lobby
        .server
        .on_player(watched.joiner, |world, moderator| {
            world.entity_mut(moderator).insert(Sees(Crowd));
        });
    assert_eq!(watched.tables(), [others(), vanilla(), vanilla()]);

    watched.lobby.request_the_end(watched.joiner);
    for _ in 0..5 {
        let packets = watched.lobby.server.ticks_all(1);
        let clients = [&mut watched.far, &mut watched.near, &mut watched.joined];
        let tables = clients.map(|client| client.read(&packets));
        assert_eq!(tables, [others(), vanilla(), vanilla()]);
    }

    let end = host_app::label_of(&watched.lobby.server.app, "minecraft:the_end");
    watched
        .lobby
        .server
        .on_player_in(end, watched.joiner, |world, moderator| {
            world.entity_mut(moderator).remove::<Sees<Crowd>>();
        });
    assert_eq!(watched.tables(), [others(), vanilla(), others()]);
}

#[test]
fn a_cell_for_one_viewer_keeps_the_columns_of_all_viewers_in_line() {
    let mut watched = Watched::start();
    let first = watched
        .lobby
        .server
        .on_player(watched.lobby.near, |world, near| {
            let coins = world.spawn((row("100 coins"), OnlyFor(near))).id();
            let first = (TabColumn, children![row("Lobby"), row("Rules")]);
            let first = world.spawn(first).insert_children(1, &[coins]).id();
            let second = (TabColumn, children![row("Players"), TabPlayers::Everyone]);
            let second = world.spawn(second).id();
            let mut list = world.spawn((TabList, DefaultTabList));
            list.add_children(&[first, second]);
            first
        });

    let table = |first: &[&'static str]| Table {
        columns: [first, &["Players", "Far", "Joiner", "Near"]]
            .map(|column| column.iter().map(|&row| Text::plain(row)).collect())
            .into(),
        ..Table::of(&[])
    };
    let of_near = table(&["Lobby", "100 coins", "Rules"]);
    let of_joiner = table(&["Lobby", "Rules"]);
    assert_eq!(watched.tables(), [vanilla(), of_near, of_joiner.clone()]);

    watched.lobby.request_the_end(watched.lobby.near);
    watched.tables();
    let first = first.take().expect("the dimension ran its tick");
    let ([_, near, joined], cells) =
        watched.tables_to(move |world| world.get::<Children>(first).unwrap().len());
    assert_eq!([near, joined], [vanilla(), of_joiner]);
    assert_eq!(cells, 2);
}

#[test]
fn a_skin_and_a_game_mode_of_the_tab_list_leave_the_entry_of_the_entity() {
    let mut watched = Watched::start();
    let near = watched.lobby.near;
    let near_entries = |watched: &mut Watched| {
        assert_eq!(watched.tables(), [vanilla(), vanilla(), vanilla()]);
        [&watched.far, &watched.near, &watched.joined].map(|client| {
            let made = client.entries.iter();
            let made = made.filter(|(uuid, _)| ![FAR, NEAR, JOINER].contains(uuid));
            let made: Vec<Entry> = made
                .map(|(_, entry)| Entry {
                    order: 0,
                    ..entry.clone()
                })
                .collect();
            (client.entries[&NEAR].clone(), made)
        })
    };
    let adventure = GameMode::Adventure;
    set_mode(&watched.lobby.server, near, adventure);
    let before = near_entries(&mut watched);
    let skin = ProfileProperties::encode(&[Property {
        name: "textures".to_owned(),
        value: "skin".to_owned(),
        signature: Some("signature".to_owned()),
    }]);
    let look = (TabSkin(skin.unwrap()), TabGameMode(GameMode::Spectator));
    watched.lobby.server.on_player(near, move |world, near| {
        world.entity_mut(near).insert(look);
    });

    let expected = [GameMode::Survival, adventure, GameMode::Survival].map(|game_mode| {
        let row = Entry {
            username: String::new(),
            listed: true,
            game_mode: GameMode::Spectator,
            ping: 0,
            name: Some(Text::plain("Near")),
            order: 0,
            textures: Some("skin".to_owned()),
        };
        let body = Entry {
            listed: false,
            game_mode,
            ..before[0].0.clone()
        };
        (body, vec![row])
    });
    assert_eq!(near_entries(&mut watched), expected);

    watched.lobby.server.on_player(near, |world, near| {
        world.entity_mut(near).remove::<(TabSkin, TabGameMode)>();
    });
    assert_eq!(near_entries(&mut watched), before);
}

#[test]
fn a_limit_keeps_the_first_players_that_each_viewer_can_see() {
    let mut watched = Watched::start();
    let near = watched.lobby.near;
    watched.lobby.server.on_player(near, |world, near| {
        world.entity_mut(near).insert(TabOrder(5));
    });
    let offline = [Uuid::from_u128(8), Uuid::from_u128(9)].map(TabPlayer);
    watched.lobby.server.app.world_mut().spawn((
        TabList,
        DefaultTabList,
        children![
            offline[0],
            (offline[1], TabName(Text::plain("Friend"))),
            (TabPlayers::Everyone, TabLimit(2)),
        ],
    ));
    let table = Table::of(&["Friend", "Near", "Far"]);
    assert_eq!(watched.tables(), [table.clone(), table.clone(), table]);

    watched.lobby.server.on_player(near, |world, near| {
        world.entity_mut(near).insert(Hidden(Crowd));
    });
    let others = Table::of(&["Friend", "Far", "Joiner"]);
    let of_near = Table::of(&["Friend", "Near", "Far", "Joiner"]);
    assert_eq!(watched.tables(), [others.clone(), of_near, others]);
}

#[test]
fn the_names_order_the_rows_across_the_joins_and_a_leave() {
    let mut watched = Watched::start();
    let world = watched.lobby.server.app.world_mut();
    let first_names = (TabPlayers::Everyone, TabLimit(2));
    world.spawn((TabList, DefaultTabList, children![first_names]));
    watched.tables();
    let dim = watched.lobby.server.dim;
    let admit = |watched: &mut Watched, batch: [(u128, &str); 3]| {
        let anchors = batch.map(|(uuid, name)| {
            let server = &mut watched.lobby.server;
            server.admit(dim, Uuid::from_u128(uuid), name)
        });
        let [table, ..] = watched.tables();
        (anchors, table)
    };

    let (_, first) = admit(&mut watched, [(30, "bob"), (20, "Abe"), (50, "zed")]);
    assert_eq!(first, Table::of(&["Abe", "bob"]));
    let (anchors, second) = admit(&mut watched, [(10, "abe"), (40, "ABE"), (60, "Cid")]);
    assert_eq!(second, Table::of(&["Abe", "abe"]));

    let packets = watched.lobby.disconnect(anchors[0]);
    for client in [&mut watched.far, &mut watched.near, &mut watched.joined] {
        assert_eq!(client.read(&packets), Table::of(&["ABE", "Abe"]));
    }
}

fn list_packets(client: &Client, packets: &[OutboundPlayerPacket]) -> Vec<Bytes> {
    sent_to(client.session, packets.to_vec())
        .into_iter()
        .filter_map(|packet| match packet {
            PacketPayload::PlayerInfo(bytes) => Some(bytes),
            _ => None,
        })
        .collect()
}

#[test]
fn a_crowd_that_joins_in_the_tick_of_a_leave_shares_its_list_packets() {
    let mut watched = Watched::start();
    let world = watched.lobby.server.app.world_mut();
    let first_names = (TabPlayers::Everyone, TabLimit(4));
    world.spawn((TabList, DefaultTabList, children![first_names]));
    watched.tables();

    let dim = watched.lobby.server.dim;
    let names = ["zoe", "Abe", "ivy", "adam", "Bob", "Mia"];
    let anchors = names.map(|name| {
        let uuid = Uuid::from_u128(1000 - u128::from(name.as_bytes()[0]));
        let uuid = Uuid::from_u128(uuid.as_u128() * 1000 + u128::from(name.as_bytes()[1]));
        watched.lobby.server.admit(dim, uuid, name)
    });
    let near = watched.lobby.near;
    let packets = watched.lobby.disconnect(near);

    let mut crowd = anchors.map(|anchor| Client::new(watched.lobby.session(anchor)));
    let old = [&mut watched.far, &mut watched.joined];
    let sent_to_old = old.map(|client| {
        client.read(&packets);
        list_packets(client, &packets)
    });
    let greetings = crowd.each_mut().map(|client| {
        client.read(&packets);
        list_packets(client, &packets)[0].clone()
    });

    let mut players = vec!["Far", "Joiner"];
    players.extend(names);
    players.sort_unstable();
    let clients = [&watched.far, &watched.joined].into_iter().chain(&crowd);
    for client in clients {
        let known = client.known();
        assert_eq!(known.players, players);
        assert_eq!(known.table, Table::of(&["Abe", "Bob", "Far", "adam"]));
    }
    let buffer = |packet: &Bytes| (packet.as_ptr(), packet.len());
    let shared = greetings
        .iter()
        .all(|greeting| buffer(greeting) == buffer(&greetings[0]));
    assert!(shared, "each joiner of a tick takes one encoded list");
    let adds = sent_to_old.map(|packets| {
        let of_joiners = packets.iter().filter(|packet| {
            let packets = [PacketPayload::PlayerInfo((*packet).clone())];
            host_app::player_info(&packets).iter().any(|(id, body)| {
                *id == ClientboundPlayerInfoUpdate::ID
                    && ClientboundPlayerInfoUpdate::decode(&mut &body[..])
                        .unwrap()
                        .actions
                        .into_bits()
                        & PROFILE
                        != 0
            })
        });
        of_joiners.count()
    });
    assert_eq!(
        adds,
        [2, 2],
        "one packet adds the joiners that the list shows and one adds the others"
    );
}

#[test]
fn a_change_of_the_tree_moves_each_viewer_to_its_table() {
    struct Case {
        name: &'static str,
        change: fn(&mut Watched),
        expected: [Table; 3],
    }

    let cases = [
        Case {
            name: "a reorder of the children",
            change: |watched| {
                let spawned = watched.lobby.server.at_tick_start(|world| {
                    let last = world.spawn(row("last")).id();
                    let first = (TabList, DefaultTabList, children![row("first")]);
                    (world.spawn(first).add_child(last).id(), last)
                });
                watched.tables();
                let (list, last) = spawned.take().expect("the dimension ran its tick");
                watched.lobby.server.at_tick_start(move |world| {
                    world.entity_mut(list).insert_children(0, &[last]);
                });
            },
            expected: [
                vanilla(),
                Table::of(&["last", "first"]),
                Table::of(&["last", "first"]),
            ],
        },
        Case {
            name: "a second default with a lower index",
            change: |watched| {
                let default = |name| (TabList, DefaultTabList, children![row(name)]);
                let second = watched.lobby.server.at_tick_start(move |world| {
                    let mut lists = [(); 2].map(|()| world.spawn_empty().id());
                    lists.sort_by_key(|list| Reverse(list.index()));
                    let [higher, lower] = lists;
                    world.entity_mut(higher).insert(default("higher"));
                    lower
                });
                watched.tables();
                let lower = second.take().expect("the dimension ran its tick");
                watched.lobby.server.at_tick_start(move |world| {
                    world.entity_mut(lower).insert(default("lower"));
                });
                watched.tables();
            },
            expected: [vanilla(), Table::of(&["lower"]), Table::of(&["lower"])],
        },
        Case {
            name: "the dimension of the list closes",
            change: |watched| {
                let end = host_app::label_of(&watched.lobby.server.app, "minecraft:the_end");
                watched.lobby.server.at_tick_start_in(end, |world| {
                    world.spawn((TabList, DefaultTabList, children![row("End")]));
                });
                watched.tables();
                assert_eq!(watched.far.table, Table::of(&["End"]));
                watched.lobby.server.app.world_mut().despawn(end);
                watched.tables();
            },
            expected: [vanilla(), vanilla(), vanilla()],
        },
    ];
    for Case {
        name,
        change,
        expected,
    } in cases
    {
        let mut watched = Watched::start();
        change(&mut watched);
        assert_eq!(watched.tables(), expected, "{name}");
    }
}

#[test]
fn the_latencies_of_a_crowd_go_out_over_the_period_and_a_late_client_gets_what_the_others_show() {
    struct Case {
        crowd: u128,
        measured: fn(u128) -> i32,
        sent: fn(u128) -> bool,
    }

    let cases = [
        Case {
            crowd: 100,
            measured: |number| if number < 80 { 40 } else { 20 },
            sent: |number| number < 80,
        },
        Case {
            crowd: 260,
            measured: |number| if number % 2 == 0 { 150 } else { 149 },
            sent: |number| number % 2 == 0,
        },
    ];
    for Case {
        crowd,
        measured,
        sent,
    } in cases
    {
        let mut watched = Watched::start();
        let dim = watched.lobby.server.dim;
        let uuid = |number| Uuid::from_u128(1000 + number);
        let anchors: Vec<Entity> = (0..crowd)
            .map(|number| {
                let server = &mut watched.lobby.server;
                let anchor = server.admit(dim, uuid(number), &format!("Player{number}"));
                if number >= 20 {
                    server.measure(anchor, 20);
                }
                anchor
            })
            .collect();
        watched.tables();
        for (number, &anchor) in (0..).zip(&anchors) {
            watched.lobby.server.measure(anchor, measured(number));
        }

        let mut rows: Vec<(Uuid, i32)> = Vec::new();
        for tick in 0..600 {
            let packets = watched.lobby.server.ticks_all(1);
            let client = &mut watched.joined;
            client.read(&packets);
            let touched = client.touched.len();
            assert!(touched <= 20, "{touched} rows in the tick {tick}");
            let sent = client.touched.iter();
            rows.extend(sent.map(|uuid| (*uuid, client.entries[uuid].ping)));
        }
        rows.sort_unstable();
        let changed = (0..crowd).filter(|&number| sent(number));
        let changed: Vec<(Uuid, i32)> = changed
            .map(|number| (uuid(number), measured(number)))
            .collect();
        assert_eq!(rows, changed, "{crowd} players");

        for &anchor in &anchors {
            watched.lobby.server.measure(anchor, 900);
        }
        let late = Uuid::from_u128(5000);
        let late = watched.lobby.server.admit(dim, late, "Late");
        let mut late = Client::new(watched.lobby.session(late));
        let packets = watched.lobby.server.ticks_all(3);
        late.read(&packets);
        watched.joined.read(&packets);
        assert_eq!(late.entries, watched.joined.entries, "{crowd} players");
        let live = late.entries.values().filter(|entry| entry.ping == 900);
        assert!(live.count() < 20, "the joiner gets the shown latencies");
    }
}

#[test]
fn a_tab_name_and_a_header_reach_a_client_without_the_tag_as_the_members() {
    let mut watched = Watched::start();
    let world = watched.lobby.server.app.world_mut();
    world.insert_resource(SetForm::Members);
    let (tagged, members) = sand_as_tag_and_as_members();
    let offline = TabPlayer(Uuid::from_u128(8));
    world.spawn((
        TabList,
        DefaultTabList,
        TabHeader(tagged.clone()),
        children![(offline, TabName(tagged))],
    ));
    let packets = watched.lobby.server.ticks_all(3);

    let mut sent = Vec::new();
    for packet in sent_to(watched.near.session, packets) {
        if let PacketPayload::TabList(list) = &packet {
            sent.push(list.header.clone().into_owned());
        }
        for (id, body) in host_app::player_info(&[packet]) {
            if id != ClientboundPlayerInfoUpdate::ID {
                continue;
            }
            let update = ClientboundPlayerInfoUpdate::decode(&mut &body[..]).unwrap();
            sent.extend(
                update
                    .entries
                    .iter()
                    .filter_map(|entry| entry.display_name.clone())
                    .map(RawText::into_owned),
            );
        }
    }

    let mut scratch = Vec::new();
    let expected = write_text(&members, &NoNames, &mut scratch).expect("the text encodes");
    assert_eq!(sent, [expected.clone(), expected]);
}
