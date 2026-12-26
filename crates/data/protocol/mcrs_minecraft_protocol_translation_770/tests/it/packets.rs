use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::configuration_clientbound as configuration_target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::configuration_clientbound as configuration_source;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v770::play_serverbound as older;
use mcrs_minecraft_protocol_serverbound::packet_ids::v771::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_770::{HOP, State};
use mcrs_minecraft_protocol_translation_core::{
    Counters, Domain, Edits, Frame, HopContext, Phase, Records, Registry, Remap, Schema,
    SessionState, Settings, record_frames,
};
use mcrs_minecraft_protocol_translation_fixtures::translate_hop_down;
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx, direct_sound};
use serde::Deserialize;

use crate::hop::{encoded, holder, id, var};

const NEWER: i32 = 771;
const OLDER: i32 = 770;

type Sent = Vec<(i32, Vec<u8>)>;

struct Link {
    hop: HopContext,
    session: SessionState,
    state: State,
}

impl Link {
    fn new() -> Self {
        let (newer, older) = (Schema::of(NEWER).unwrap(), Schema::of(OLDER).unwrap());
        Self {
            hop: HopContext::new(newer, older).unwrap(),
            session: SessionState::new(Settings::default()),
            state: State::default(),
        }
    }

    fn run(&mut self, up: bool, phase: Phase, packet: i32, body: &[u8]) -> Sent {
        let mut buf = Vec::new();
        let (mut edits, mut rebuilt) = (Edits::default(), Vec::new());
        let mut ctx = Ctx::new(
            &self.hop,
            &mut self.session,
            &mut self.state,
            Records {
                buf: &mut buf,
                edits: &mut edits,
            },
            &mut rebuilt,
        );
        let frame = Frame { id: packet, body };
        let translated = if up {
            rules::up(&HOP, &mut ctx, phase, frame)
        } else {
            translate_hop_down(&HOP, &mut ctx, phase, frame)
        }
        .unwrap();
        if translated == Translated::Unchanged {
            return vec![(packet, body.to_vec())];
        }
        record_frames(&buf)
            .map(|record| record.unwrap())
            .map(|record| (record.id, record.body.to_vec()))
            .collect()
    }

    fn play(&mut self, packet: i32, body: &[u8]) -> Sent {
        self.run(false, Phase::Game, packet, body)
    }

    fn spawn(&mut self, kind: &str) -> Sent {
        let registry = Registry::named("minecraft:entity_type").unwrap();
        let native = Remap::new(self.hop.newer, Schema::native(), Domain::Registry(registry));
        let newer = u32::try_from(id(NEWER, "entity_type", kind)).unwrap();
        let native = native.unwrap().get(newer).unwrap();
        self.session.entities.insert(ENTITY, native);
        self.play(source::ADD_ENTITY, &spawn(NEWER, kind))
    }

    fn configure(&mut self, packet: i32, body: &[u8]) -> Sent {
        self.run(false, Phase::Configuration, packet, body)
    }

    fn counters(&self) -> Counters {
        self.session.counters
    }
}

fn compound<const N: usize>(entries: [(&str, NbtTag); N]) -> NbtTag {
    let mut compound = NbtCompound::new();
    for (name, value) in entries {
        compound.put(name, value);
    }
    NbtTag::Compound(compound)
}

fn string(value: &str) -> NbtTag {
    NbtTag::String(value.to_owned())
}

#[test]
fn a_dialog_that_waits_becomes_a_disconnect_and_one_that_does_not_is_dropped() {
    let button = |kind: &str, id: &str| {
        compound([(
            "action",
            compound([("type", string(kind)), ("id", string(id))]),
        )])
    };
    let confirmation = |yes| compound([("type", string("minecraft:confirmation")), ("yes", yes)]);
    let cases = [
        (
            confirmation(button(
                "minecraft:dynamic/custom",
                "mcrs:code_of_conduct/accept",
            )),
            Some(
                "This server has rules that your version cannot show. \
                 Join with version 1.21.6 or later.",
            ),
        ),
        (
            compound([("type", string("custom"))]),
            Some(
                "This server asks a question that your version cannot show. \
                 Join with version 1.21.6 or later.",
            ),
        ),
        (confirmation(button("minecraft:open_url", "a")), None),
    ];
    for (dialog, text) in cases {
        let mut link = Link::new();
        let sent = link.configure(configuration_source::SHOW_DIALOG, &encoded(&dialog));
        let expected: Sent = text
            .map(|text| (configuration_target::DISCONNECT, encoded(string(text))))
            .into_iter()
            .collect();
        assert_eq!((sent, link.counters().dropped), (expected, 1));
    }
}

#[test]
fn the_dialog_registry_is_not_sent_and_a_song_holds_its_new_sound_directly() {
    let mut link = Link::new();
    let song = |sound| {
        [
            encoded("minecraft:jukebox_song"),
            var(1),
            encoded("minecraft:tears"),
            vec![1],
            encoded(compound([("sound_event", sound)])),
        ]
        .concat()
    };
    let dialog = [encoded("minecraft:dialog"), var(0)].concat();
    assert_eq!(
        link.configure(configuration_source::REGISTRY_DATA, &dialog),
        []
    );
    let body = song(string("minecraft:music_disc.tears"));
    assert_eq!(
        link.configure(configuration_source::REGISTRY_DATA, &body),
        [(
            configuration_target::REGISTRY_DATA,
            song(direct_sound("minecraft:music_disc.tears".to_owned()))
        )]
    );
    assert_eq!(link.counters().pruned, 1);
}

fn clicked_text(click: Option<&str>) -> NbtTag {
    match click {
        Some(action) => compound([
            ("click_event", compound([("action", string(action))])),
            ("text", string("minecraft:dried_ghast")),
        ]),
        None => compound([("text", string("minecraft:dried_ghast"))]),
    }
}

#[test]
fn each_text_field_of_a_block_entity_loses_a_click_that_the_older_client_lacks() {
    fn list(text: NbtTag) -> NbtTag {
        NbtTag::List(vec![text])
    }
    fn side(side: &str, field: &str, text: NbtTag) -> NbtTag {
        compound([(side, compound([(field, list(text))]))])
    }
    fn spawned(data: &str, field: &str, text: NbtTag) -> NbtTag {
        compound([(data, compound([("entity", compound([(field, text)]))]))])
    }
    fn ridden(data: &str, field: &str, text: NbtTag) -> NbtTag {
        let passengers = list(compound([(field, text)]));
        spawned(data, "Passengers", passengers)
    }
    type Field = fn(NbtTag) -> NbtTag;
    let rows: [(&str, Field); 18] = [
        ("sign", |text| side("front_text", "messages", text)),
        ("sign", |text| side("back_text", "filtered_messages", text)),
        ("hanging_sign", |text| side("back_text", "messages", text)),
        ("banner", |text| compound([("CustomName", text)])),
        ("beacon", |text| compound([("CustomName", text)])),
        ("command_block", |text| compound([("CustomName", text)])),
        ("skull", |text| compound([("custom_name", text)])),
        ("command_block", |text| compound([("LastOutput", text)])),
        ("test_instance_block", |text| {
            compound([("data", compound([("error_message", text)]))])
        }),
        ("mob_spawner", |text| {
            spawned("SpawnData", "CustomName", text)
        }),
        ("mob_spawner", |text| spawned("SpawnData", "text", text)),
        ("mob_spawner", |text| {
            ridden("SpawnData", "CustomName", text)
        }),
        ("mob_spawner", |text| ridden("SpawnData", "text", text)),
        ("trial_spawner", |text| {
            spawned("spawn_data", "CustomName", text)
        }),
        ("trial_spawner", |text| spawned("spawn_data", "text", text)),
        ("trial_spawner", |text| {
            ridden("spawn_data", "CustomName", text)
        }),
        ("trial_spawner", |text| ridden("spawn_data", "text", text)),
        ("banner", |text| {
            compound([("components", compound([("minecraft:custom_name", text)]))])
        }),
    ];
    for (row, (kind, field)) in rows.into_iter().enumerate() {
        let body = |click| {
            [
                vec![0; 8],
                var(id(NEWER, "block_entity_type", kind)),
                encoded(field(clicked_text(click))),
            ]
            .concat()
        };
        let mut link = Link::new();
        let sent = link.play(source::BLOCK_ENTITY_DATA, &body(Some("custom")));
        assert_eq!(
            (sent, link.counters().degraded),
            (vec![(target::BLOCK_ENTITY_DATA, body(None))], 1),
            "row {row} of {kind}"
        );
    }
}

#[test]
fn a_text_of_a_registry_loses_a_click_that_the_older_client_lacks() {
    let entry = |registry: &str, element: NbtTag| {
        [
            encoded(format!("minecraft:{registry}").as_str()),
            var(1),
            encoded("mcrs:a"),
            vec![1],
            encoded(&element),
        ]
        .concat()
    };
    let song = |click| {
        entry(
            "jukebox_song",
            compound([("description", clicked_text(click))]),
        )
    };
    let painting = |click| {
        let texts = compound([
            ("title", clicked_text(click)),
            ("author", clicked_text(click)),
        ]);
        entry("painting_variant", texts)
    };
    let registries = |click| [song(click), painting(click)];
    let mut link = Link::new();
    for (body, expected) in registries(Some("show_dialog"))
        .into_iter()
        .zip(registries(None))
    {
        assert_eq!(
            link.configure(configuration_source::REGISTRY_DATA, &body),
            [(configuration_target::REGISTRY_DATA, expected)]
        );
    }
    assert_eq!(link.counters().degraded, 3);
}

#[test]
fn the_desert_tag_is_added_and_a_dialog_tag_is_not_sent() {
    let tag = |name: &str, ids: &[i32]| {
        let mut out = encoded(name);
        out.extend(var(i32::try_from(ids.len()).unwrap()));
        out.extend(ids.iter().flat_map(|id| var(*id)));
        out
    };
    let source_tag = "minecraft:triggers_ambient_desert_dry_vegetation_block_sounds";
    let body = [
        var(2),
        encoded("minecraft:dialog"),
        var(1),
        tag("minecraft:pause_screen_additions", &[0]),
        encoded("minecraft:block"),
        var(1),
        tag(
            source_tag,
            &[
                id(NEWER, "block", "sand"),
                id(NEWER, "block", "dried_ghast"),
            ],
        ),
    ]
    .concat();
    let sand = [id(OLDER, "block", "sand")];
    let expected = [
        var(1),
        encoded("minecraft:block"),
        var(2),
        tag(source_tag, &sand),
        tag("minecraft:plays_ambient_desert_block_sounds", &sand),
    ]
    .concat();
    let sent = Link::new().configure(configuration_source::UPDATE_TAGS, &body);
    assert_eq!(sent, [(configuration_target::UPDATE_TAGS, expected)]);
}

#[derive(Deserialize)]
struct Blocks {
    blocks: Vec<Block>,
}

#[derive(Deserialize)]
struct Block {
    name: String,
    first_state: i32,
    properties: Vec<Property>,
}

#[derive(Deserialize)]
struct Property {
    name: String,
    values: Vec<String>,
}

fn state(protocol: i32, block: &str, chosen: &[(&str, &str)]) -> i32 {
    let path = format!("../../../../assets/mcrs/protocol_translation/{protocol}/blocks.json");
    let file: Blocks = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let block = format!("minecraft:{block}");
    let row = file.blocks.iter().find(|row| row.name == block).unwrap();
    let offset = row.properties.iter().fold(0, |offset, property| {
        let value = chosen
            .iter()
            .find(|(name, _)| property.name == *name)
            .map_or(0, |(_, value)| {
                let values = &property.values;
                values.iter().position(|other| other == value).unwrap()
            });
        offset * property.values.len() + value
    });
    row.first_state + i32::try_from(offset).unwrap()
}

#[test]
fn a_dried_ghast_in_a_chunk_is_a_sniffer_egg_that_keeps_its_stage() {
    let chunk = |block: i32| {
        let section = [vec![0, 1, 0], var(block), vec![0, 0]].concat();
        [
            encoded(1i32),
            encoded(2i32),
            var(0),
            var(i32::try_from(section.len()).unwrap()),
            section,
            var(0),
            vec![0; 6],
        ]
        .concat()
    };
    let dried = [
        ("facing", "west"),
        ("hydration", "3"),
        ("waterlogged", "false"),
    ];
    let egg = state(OLDER, "sniffer_egg", &[("hatch", "2")]);
    let sent = Link::new().play(
        source::LEVEL_CHUNK_WITH_LIGHT,
        &chunk(state(NEWER, "dried_ghast", &dried)),
    );
    assert_eq!(sent, [(target::LEVEL_CHUNK_WITH_LIGHT, chunk(egg))]);
}

#[test]
fn the_state_of_one_block_keeps_its_block_and_its_properties() {
    let update = |state: i32| [vec![7; 8], var(state)].concat();
    let dried = [("facing", "west"), ("hydration", "3")];
    let rows: [(i32, i32); 3] = [
        (state(NEWER, "stone", &[]), state(OLDER, "stone", &[])),
        (
            state(NEWER, "dried_ghast", &dried),
            state(OLDER, "sniffer_egg", &[("hatch", "2")]),
        ),
        (
            state(NEWER, "bubble_coral", &[("waterlogged", "false")]),
            state(OLDER, "bubble_coral", &[("waterlogged", "false")]),
        ),
    ];
    for (newer, older) in rows {
        let sent = Link::new().play(source::BLOCK_UPDATE, &update(newer));
        assert_eq!(sent, [(target::BLOCK_UPDATE, update(older))], "{newer}");
    }
}

const ENTITY: i32 = 7;

fn spawn(protocol: i32, kind: &str) -> Vec<u8> {
    [
        var(ENTITY),
        vec![3; 16],
        var(id(protocol, "entity_type", kind)),
        vec![0; 24],
        vec![0; 3],
        var(0),
        vec![0; 6],
    ]
    .concat()
}

fn data(entries: &[&[u8]]) -> Vec<u8> {
    [var(ENTITY), entries.concat(), vec![0xff]].concat()
}

fn attributes(protocol: i32, entries: &[(&str, f64, &[u8])]) -> Vec<u8> {
    let mut out = [var(ENTITY), var(i32::try_from(entries.len()).unwrap())].concat();
    for (attribute, value, modifiers) in entries {
        out.extend(var(id(protocol, "attribute", attribute)));
        out.extend(encoded(value));
        out.extend_from_slice(modifiers);
    }
    out
}

#[test]
fn a_ghastling_is_a_ghast_at_the_scale_of_a_baby() {
    let mut link = Link::new();
    assert_eq!(
        link.spawn("happy_ghast"),
        [(target::ADD_ENTITY, spawn(OLDER, "ghast"))]
    );
    let flags: &[u8] = &[0, 0, 0x20];
    let baby: &[u8] = &[16, 8, 1];
    assert_eq!(
        link.play(source::SET_ENTITY_DATA, &data(&[flags, baby])),
        [
            (target::SET_ENTITY_DATA, data(&[flags])),
            (
                target::UPDATE_ATTRIBUTES,
                attributes(OLDER, &[("scale", 0.2375, &[0])])
            ),
        ]
    );
    let modifier = [var(1), encoded("minecraft:m"), encoded(0.5f64), vec![0]].concat();
    let body = attributes(
        NEWER,
        &[("camera_distance", 8.0, &[0]), ("scale", 2.0, &modifier)],
    );
    assert_eq!(
        link.play(source::UPDATE_ATTRIBUTES, &body),
        [(
            target::UPDATE_ATTRIBUTES,
            attributes(OLDER, &[("scale", 0.475, &modifier)])
        )]
    );
    let only = attributes(NEWER, &[("waypoint_receive_range", 1.0, &[0])]);
    assert_eq!(link.play(source::UPDATE_ATTRIBUTES, &only), []);
    let counters = link.counters();
    assert_eq!((counters.degraded, counters.dropped), (1, 1));
}

#[test]
fn a_frame_loses_its_direction_and_shifts_the_rest_down() {
    let mut link = Link::new();
    link.spawn("item_frame");
    let direction: &[u8] = &[8, 12, 1];
    let rotation: &[u8] = &[10, 1, 3];
    assert_eq!(
        link.play(source::SET_ENTITY_DATA, &data(&[direction, rotation])),
        [(target::SET_ENTITY_DATA, data(&[&[9, 1, 3]]))]
    );
    assert_eq!(link.play(source::SET_ENTITY_DATA, &data(&[direction])), []);
    assert_eq!(link.counters().dropped, 0);
}

#[test]
fn a_painting_keeps_its_variant_at_the_index_before() {
    let registered = var(24);
    let inline = [
        var(0),
        var(2),
        var(1),
        encoded("mcrs:a"),
        encoded(Some(string("title"))),
        encoded(None::<NbtTag>),
    ]
    .concat();
    for variant in [registered, inline] {
        let mut link = Link::new();
        link.spawn("painting");
        let direction: &[u8] = &[8, 12, 2];
        assert_eq!(
            link.play(
                source::SET_ENTITY_DATA,
                &data(&[direction, &[9, 30], &variant])
            ),
            [(
                target::SET_ENTITY_DATA,
                data(&[&[8, 30], variant.as_slice()])
            )]
        );
    }
}

#[test]
fn a_new_sound_takes_its_substitute_and_the_ui_source_is_master() {
    let sound = |name: Vec<u8>, source: i32| [name, var(source), vec![0; 28]].concat();
    let direct = |key: &str| [var(0), encoded(key), vec![0]].concat();
    let cases = [
        (
            direct("minecraft:entity.happy_ghast.ambient"),
            direct("minecraft:entity.ghast.ambient"),
        ),
        (
            holder(NEWER, "entity.happy_ghast.ambient"),
            holder(OLDER, "entity.ghast.ambient"),
        ),
    ];
    for (newer, older) in cases {
        let sent = Link::new().play(source::SOUND, &sound(newer, 10));
        assert_eq!(sent, [(target::SOUND, sound(older, 0))]);
    }
}

#[test]
fn a_command_of_a_new_argument_type_asks_the_server() {
    let root = [vec![0], var(2), var(1), var(2), vec![]].concat();
    let node = |flags: u8, name: &str, argument: Vec<u8>| {
        [vec![flags], var(0), encoded(name), argument].concat()
    };
    let tree = |nodes: [Vec<u8>; 2]| [var(3), root.clone(), nodes.concat(), var(0)].concat();
    let ask = encoded("minecraft:ask_server");
    let body = tree([node(0x06, "color", var(17)), node(0x26, "dialog", var(55))]);
    let expected = tree([
        node(0x16, "color", [var(5), var(0), ask.clone()].concat()),
        node(0x16, "dialog", [var(35), ask].concat()),
    ]);
    let sent = Link::new().play(source::COMMANDS, &body);
    assert_eq!(sent, [(target::COMMANDS, expected)]);
}

#[test]
fn a_sneak_command_is_not_sent_and_the_other_actions_move_down() {
    let command = |action| [var(ENTITY), var(action), var(0)].concat();
    let cases = [
        (0, Vec::new()),
        (1, Vec::new()),
        (3, vec![(newer::PLAYER_COMMAND, command(1))]),
    ];
    for (action, expected) in cases {
        let mut link = Link::new();
        let sent = link.run(true, Phase::Game, older::PLAYER_COMMAND, &command(action));
        assert_eq!((sent, link.counters().dropped), (expected, 0));
    }
}
