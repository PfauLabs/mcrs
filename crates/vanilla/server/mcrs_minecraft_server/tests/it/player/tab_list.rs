use std::cmp::Reverse;
use std::collections::BTreeMap;

use bevy_ecs::children;
use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_tab_list::{
    DefaultTabList, TabColumn, TabFooter, TabHeader, TabList, TabPlayers, TabPrefix, TabText,
    ViewsList,
};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Decode, Packet};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundPlayerInfoRemove, ClientboundPlayerInfoUpdate,
};
use mcrs_minecraft_text::{IntoText, Text};

use super::player_list::Lobby;
use crate::host_app::{self, sent_to};

const PROFILE: u8 = 0x01;
const LISTED: u8 = 0x08;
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
            header: Text::text(""),
            footer: Text::text(""),
            columns: vec![rows.iter().map(|&row| Text::text(row)).collect()],
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Entry {
    username: String,
    listed: bool,
    name: Option<Text>,
    order: i32,
}

struct Client {
    session: PlayerSession,
    entries: BTreeMap<Uuid, Entry>,
    table: Table,
    touched: Vec<Uuid>,
}

impl Client {
    fn new(session: PlayerSession) -> Self {
        Self {
            session,
            entries: BTreeMap::new(),
            table: Table::of(&[]),
            touched: Vec::new(),
        }
    }

    fn read(&mut self, packets: &[OutboundPlayerPacket]) -> Table {
        self.touched.clear();
        for packet in sent_to(self.session, packets.to_vec()) {
            if let PacketPayload::TabList(list) = &packet {
                self.table.header = list.header.to_text().unwrap();
                self.table.footer = list.footer.to_text().unwrap();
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
                self.entries.entry(new.player_uuid).or_default().username =
                    new.username.to_string();
            }
            let entry = self.entries.get_mut(&new.player_uuid).unwrap();
            if has(LISTED) {
                entry.listed = new.listed;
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
        let blank = Text::text("");
        listed
            .chunks(height)
            .map(|column| {
                let mut texts: Vec<Text> = column
                    .iter()
                    .map(|entry| {
                        let username = || Text::text(entry.username.clone());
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
        let mut lobby = Lobby::start();
        let (joiner, packets) = lobby.join();
        let mut far = Client::new(lobby.session(lobby.far));
        let mut near = Client::new(lobby.session(lobby.near));
        let mut joined = Client::new(lobby.session(joiner));
        joined.read(&packets);
        for client in [&mut far, &mut near] {
            client.entries.clone_from(&joined.entries);
        }
        Self {
            lobby,
            joiner,
            far,
            near,
            joined,
        }
    }

    fn tables(&mut self) -> [Table; 3] {
        let packets = self.lobby.server.ticks_all(3);
        [&mut self.far, &mut self.near, &mut self.joined].map(|client| client.read(&packets))
    }

    fn view(&mut self, anchor: Entity, list: Entity) {
        let player = self.lobby.server.player(anchor);
        let world = self.lobby.server.world();
        world.entity_mut(player).insert(ViewsList(list));
    }
}

fn row(text: &'static str) -> TabText {
    TabText(Text::text(text))
}

fn vanilla() -> Table {
    Table::of(&["Far", "Joiner", "Near"])
}

#[test]
fn a_default_list_gives_the_columns_and_the_header_of_its_author() {
    let mut watched = Watched::start();
    let near = watched.lobby.near;
    let near = watched.lobby.server.player(near);
    let world = watched.lobby.server.world();
    world
        .entity_mut(near)
        .insert(TabHeader(Text::text("Near only")));
    let star = Text::text("* ");
    watched.lobby.server.app.world_mut().spawn((
        TabList,
        DefaultTabList,
        TabHeader(Text::text("Server")),
        TabFooter(Text::text("mc.example.org")),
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

    let texts = |rows: &[&'static str]| rows.iter().map(|&row| Text::text(row)).collect();
    let starred = |name| {
        Text::text("")
            .add_child(star.clone())
            .add_child(Text::text(name))
    };
    let table = Table {
        header: Text::text("Server"),
        footer: Text::text("mc.example.org"),
        columns: vec![
            texts(&["Players", "Far", "Joiner", "Near"]),
            vec![
                Text::text("Stars"),
                starred("Far"),
                starred("Near"),
                starred("Joiner"),
            ],
            texts(&["Rules", "Be kind"]),
        ],
    };
    let of_near = Table {
        header: Text::text("Near only"),
        ..table.clone()
    };
    assert_eq!(watched.tables(), [table.clone(), of_near, table]);
}

#[test]
fn a_list_of_an_arena_shows_its_viewers_until_its_despawn() {
    let mut watched = Watched::start();
    let world = watched.lobby.server.world();
    let arena = world
        .spawn((TabList, children![row("Arena"), TabPlayers::Viewers]))
        .id();
    let near = watched.lobby.near;
    watched.view(near, arena);
    assert_eq!(
        watched.tables(),
        [vanilla(), Table::of(&["Arena", "Near"]), vanilla()]
    );

    watched.view(watched.joiner, arena);
    let both = Table::of(&["Arena", "Joiner", "Near"]);
    assert_eq!(watched.tables(), [vanilla(), both.clone(), both]);

    watched.lobby.server.world().despawn(arena);
    assert_eq!(watched.tables(), [vanilla(), vanilla(), vanilla()]);
}

#[test]
fn a_viewer_of_a_list_gets_the_list_of_the_next_dimension_in_one_step() {
    let mut watched = Watched::start();
    let end = host_app::label_of(&watched.lobby.server.app, "minecraft:the_end");
    for (dimension, name) in [(watched.lobby.server.dim, "Overworld"), (end, "End")] {
        watched.lobby.server.world_in(dimension).spawn((
            TabList,
            DefaultTabList,
            children![row(name), TabPlayers::Dimension],
        ));
    }
    let world = watched.lobby.server.world();
    let arena = world.spawn((TabList, children![row("Arena")])).id();
    let near = watched.lobby.near;
    watched.view(near, arena);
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
    let world = watched.lobby.server.world();
    let list = world
        .spawn((
            TabList,
            DefaultTabList,
            children![row("first"), row("last"), TabPlayers::Everyone],
        ))
        .id();
    watched.tables();
    let world = watched.lobby.server.world();
    let middle = world.spawn(row("middle")).id();
    world.entity_mut(list).insert_children(1, &[middle]);

    let table = Table::of(&["first", "middle", "last", "Far", "Joiner", "Near"]);
    assert_eq!(watched.tables(), [vanilla(), table.clone(), table]);
    for client in [&watched.near, &watched.joined] {
        assert_eq!(client.touched.len(), 1, "{:?}", client.touched);
    }
}
