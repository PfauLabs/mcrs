use std::collections::BTreeMap;

use crate::driver::down;
use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_translation_core::{
    Counters, Frame, HopContext, Phase, Records, Schema, SessionState, Settings,
};

use mcrs_minecraft_resource::ResourceLocation;

use crate::capture::{Record, records, split};

const TRANSLATED: [&str; 10] = [
    "minecraft:add_entity",
    "minecraft:block_event",
    "minecraft:commands",
    "minecraft:explode",
    "minecraft:level_event",
    "minecraft:level_particles",
    "minecraft:login",
    "minecraft:set_player_team",
    "minecraft:sound",
    "minecraft:update_attributes",
];
const PLAYER: i32 = 5;
const PROFILE: [u8; 8] = [0; 8];
const BLOCK_UPDATES: [&str; 2] = ["minecraft:block_update", "minecraft:section_blocks_update"];

fn json<T: serde::de::DeserializeOwned>(protocol: i32, file: &str) -> T {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/{file}",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn play_names(protocol: i32) -> Vec<String> {
    json::<BTreeMap<String, Vec<String>>>(protocol, "packets.json")
        .remove("play/clientbound")
        .unwrap()
}

pub(crate) fn id(protocol: i32, registry: &str, key: &str) -> i32 {
    let registries: BTreeMap<String, Vec<String>> = json(protocol, "registries.json");
    let at = registries[registry].iter().position(|other| other == key);
    i32::try_from(at.unwrap()).unwrap()
}

pub(crate) fn var_int(value: i32) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(value).encode(&mut bytes).unwrap();
    bytes
}

fn string(text: &str) -> Vec<u8> {
    [var_int(text.len() as i32), text.as_bytes().to_vec()].concat()
}

fn text(content: &str) -> Vec<u8> {
    [
        vec![8],
        (content.len() as u16).to_be_bytes().to_vec(),
        content.as_bytes().to_vec(),
    ]
    .concat()
}

struct Run {
    translated: Translated,
    records: Vec<(i32, Vec<u8>)>,
    counters: Counters,
}

fn run(state: &mut SessionState, hop: &HopContext, phase: Phase, id: i32, body: &[u8]) -> Run {
    let mut buf = Vec::new();
    let translated = down(
        hop,
        state,
        phase,
        Frame { id, body },
        &mut Records { buf: &mut buf },
    )
    .unwrap();
    let mut records = Vec::new();
    let mut rest = buf.as_slice();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let (packet, tail) = tail
            .split_at_checked(u32::from_be_bytes(*length) as usize)
            .unwrap();
        records.push(split(packet));
        rest = tail;
    }
    Run {
        translated,
        records,
        counters: state.counters,
    }
}

fn lost(dropped: u64, degraded: u64) -> Counters {
    Counters {
        dropped,
        degraded,
        ..Counters::default()
    }
}

fn session() -> (HopContext, SessionState) {
    let schema = |protocol| Schema::of(protocol).unwrap();
    let hop = HopContext::new(schema(776), schema(775)).unwrap();
    let mut state = SessionState::new(Settings::default(), schema(776), schema(775)).unwrap();
    state.player = Some(PLAYER);
    (hop, state)
}

fn translate(id: i32, body: &[u8]) -> Run {
    translate_in(Phase::Game, id, body)
}

fn translate_in(phase: Phase, id: i32, body: &[u8]) -> Run {
    let (hop, mut state) = session();
    run(&mut state, &hop, phase, id, body)
}

#[test]
fn each_clientbound_play_record_of_a_26_2_session_takes_its_26_1_packet() {
    let source = play_names(776);
    let target = play_names(775);
    let (hop, mut state) = session();
    let plan = hop.plans.down(Phase::Game).unwrap();
    let mut written = 0;
    for Record { phase, id, body } in records("776-play-clientbound.cap") {
        assert_eq!(phase, Phase::Game);
        let name = &source[id as usize];
        let run = run(&mut state, &hop, Phase::Game, id, &body);
        if run.translated == Translated::Unchanged {
            assert!(!TRANSLATED.contains(&name.as_str()), "{name}");
            assert_eq!(&target[plan.renumber(id).unwrap() as usize], name);
        }
        for (index, (out, out_body)) in run.records.iter().enumerate() {
            let out_name = &target[*out as usize];
            let bed_entity = index > 0
                && out_name == "minecraft:block_entity_data"
                && BLOCK_UPDATES.contains(&name.as_str());
            assert!(out_name == name || bed_entity, "{name}: {out_name}");
            if name == "minecraft:login" {
                assert_eq!(out_body.len() + 1, body.len());
            }
            written += 1;
        }
    }
    assert!(written > 90, "{written}");
}

type Case = (&'static str, i32, Vec<u8>, Vec<(i32, Vec<u8>)>, Counters);

fn check(cases: Vec<Case>) {
    for (name, source, body, expected, counters) in cases {
        let run = translate(source, &body);
        assert_eq!(run.records, expected, "{name}");
        assert_eq!(run.counters, counters, "{name}");
    }
}

#[test]
fn fields_of_changed_layouts_take_the_26_1_form() {
    let particle = |key: &str| id(776, "minecraft:particle_type", key);
    let particle_775 = |key: &str| id(775, "minecraft:particle_type", key);
    let head = vec![0; 46];
    let team = |colour: Vec<u8>| {
        [
            string("t"),
            vec![0],
            text("d"),
            text("p"),
            text("s"),
            var_int(2),
            var_int(3),
            colour,
            vec![1],
            var_int(0),
        ]
        .concat()
    };
    let team_775 = |colour: i32| {
        [
            string("t"),
            vec![0],
            text("d"),
            vec![1],
            var_int(2),
            var_int(3),
            var_int(colour),
            text("p"),
            text("s"),
            var_int(0),
        ]
        .concat()
    };
    let level_event = |event: i32| {
        [
            event.to_be_bytes().to_vec(),
            vec![0; 8],
            9i32.to_be_bytes().to_vec(),
            vec![0],
        ]
        .concat()
    };
    check(vec![
        (
            "a team colour loses its presence flag",
            clientbound_v776::play_clientbound::SET_PLAYER_TEAM,
            team(vec![1, 5]),
            vec![(
                clientbound_v775::play_clientbound::SET_PLAYER_TEAM,
                team_775(5),
            )],
            lost(0, 0),
        ),
        (
            "an absent team colour becomes reset",
            clientbound_v776::play_clientbound::SET_PLAYER_TEAM,
            team(vec![0]),
            vec![(
                clientbound_v775::play_clientbound::SET_PLAYER_TEAM,
                team_775(21),
            )],
            lost(0, 0),
        ),
        (
            "a geyser loses its water blocks",
            clientbound_v776::play_clientbound::LEVEL_PARTICLES,
            [
                head.clone(),
                var_int(particle("minecraft:geyser")),
                3i32.to_be_bytes().to_vec(),
            ]
            .concat(),
            vec![(
                clientbound_v775::play_clientbound::LEVEL_PARTICLES,
                [head.clone(), var_int(particle_775("minecraft:splash"))].concat(),
            )],
            lost(0, 0),
        ),
        (
            "a geyser poof loses its water blocks and its impulse",
            clientbound_v776::play_clientbound::LEVEL_PARTICLES,
            [
                head.clone(),
                var_int(particle("minecraft:geyser_poof")),
                7i32.to_be_bytes().to_vec(),
                1.5f32.to_be_bytes().to_vec(),
            ]
            .concat(),
            vec![(
                clientbound_v775::play_clientbound::LEVEL_PARTICLES,
                [head.clone(), var_int(particle_775("minecraft:poof"))].concat(),
            )],
            lost(0, 0),
        ),
        (
            "a landed sulfur spike is a landed pointed dripstone",
            clientbound_v776::play_clientbound::LEVEL_EVENT,
            level_event(1052),
            vec![(
                clientbound_v775::play_clientbound::LEVEL_EVENT,
                level_event(1045),
            )],
            lost(0, 0),
        ),
    ]);
}

#[test]
fn item_stacks_of_particles_and_entity_data_take_the_26_1_ids() {
    let particle = |key: &str| id(776, "minecraft:particle_type", key);
    let particle_775 = |key: &str| id(775, "minecraft:particle_type", key);
    let head = vec![0; 46];
    let stack = |protocol| {
        let item = id(protocol, "minecraft:item", "minecraft:diamond");
        [var_int(1), var_int(item), var_int(0), var_int(0)].concat()
    };
    let entity_data = |value: Vec<u8>| {
        let serializer = if value == PROFILE { 41 } else { 7 };
        [
            var_int(PLAYER),
            vec![8],
            var_int(serializer),
            value,
            vec![0xFF],
        ]
        .concat()
    };
    check(vec![
        (
            "an item particle maps its stack",
            clientbound_v776::play_clientbound::LEVEL_PARTICLES,
            [
                head.clone(),
                var_int(particle("minecraft:item")),
                stack(776),
            ]
            .concat(),
            vec![(
                clientbound_v775::play_clientbound::LEVEL_PARTICLES,
                [
                    head.clone(),
                    var_int(particle_775("minecraft:item")),
                    stack(775),
                ]
                .concat(),
            )],
            lost(0, 0),
        ),
        (
            "a profile value of entity data stays",
            clientbound_v776::play_clientbound::SET_ENTITY_DATA,
            entity_data(PROFILE.to_vec()),
            vec![(
                clientbound_v775::play_clientbound::SET_ENTITY_DATA,
                entity_data(PROFILE.to_vec()),
            )],
            lost(0, 0),
        ),
        (
            "an item stack value of entity data maps its stack",
            clientbound_v776::play_clientbound::SET_ENTITY_DATA,
            entity_data(stack(776)),
            vec![(
                clientbound_v775::play_clientbound::SET_ENTITY_DATA,
                entity_data(stack(775)),
            )],
            lost(0, 0),
        ),
    ]);
}

fn attributes(entries: &[i32]) -> Vec<u8> {
    let mut body = [var_int(7), var_int(entries.len() as i32)].concat();
    for entry in entries {
        body.extend([var_int(*entry), 1.0f64.to_be_bytes().to_vec(), var_int(0)].concat());
    }
    body
}

fn resource_node(parser: Vec<u8>) -> Vec<u8> {
    [var_int(1), vec![2, 0], string("x"), parser, var_int(0)].concat()
}

fn attribute_cases() -> Vec<Case> {
    let attribute = |protocol, key: &str| id(protocol, "minecraft:attribute", key);
    let max_health = attribute(776, "minecraft:max_health");
    let bounciness = attribute(776, "minecraft:bounciness");
    vec![
        (
            "a source-only attribute entry is removed",
            clientbound_v776::play_clientbound::UPDATE_ATTRIBUTES,
            attributes(&[max_health, bounciness]),
            vec![(
                clientbound_v775::play_clientbound::UPDATE_ATTRIBUTES,
                attributes(&[attribute(775, "minecraft:max_health")]),
            )],
            lost(0, 1),
        ),
        (
            "a packet of source-only attributes is dropped",
            clientbound_v776::play_clientbound::UPDATE_ATTRIBUTES,
            attributes(&[bounciness]),
            vec![],
            lost(1, 0),
        ),
    ]
}

fn argument_cases() -> Vec<Case> {
    let two_resources = [
        var_int(2),
        vec![2, 0],
        string("x"),
        var_int(46),
        string("minecraft:item"),
        vec![2, 0],
        string("y"),
        var_int(46),
        string("minecraft:block"),
        var_int(0),
    ]
    .concat();
    vec![
        (
            "a resource argument of the sulfur cube archetypes becomes a resource location",
            clientbound_v776::play_clientbound::COMMANDS,
            resource_node([var_int(46), string("minecraft:sulfur_cube_archetype")].concat()),
            vec![(
                clientbound_v775::play_clientbound::COMMANDS,
                resource_node(var_int(36)),
            )],
            lost(0, 0),
        ),
        (
            "a resource argument of another registry passes its registry through",
            clientbound_v776::play_clientbound::COMMANDS,
            two_resources.clone(),
            vec![(clientbound_v775::play_clientbound::COMMANDS, two_resources)],
            lost(0, 0),
        ),
        (
            "the team colour argument keeps its id",
            clientbound_v776::play_clientbound::COMMANDS,
            resource_node(var_int(16)),
            vec![(
                clientbound_v775::play_clientbound::COMMANDS,
                resource_node(var_int(16)),
            )],
            lost(0, 0),
        ),
    ]
}

fn statistic_cases() -> Vec<Case> {
    let block = |protocol, key: &str| id(protocol, "minecraft:block", key);
    let mined = |entries: &[(i32, i32)]| {
        let mut body = var_int(entries.len() as i32);
        for (block, amount) in entries {
            body.extend([var_int(0), var_int(*block), var_int(*amount)].concat());
        }
        body
    };
    vec![(
        "statistics of two blocks with one substitute are summed",
        clientbound_v776::play_clientbound::AWARD_STATS,
        mined(&[
            (block(776, "minecraft:sulfur"), 2),
            (block(776, "minecraft:potent_sulfur"), 3),
        ]),
        vec![(
            clientbound_v775::play_clientbound::AWARD_STATS,
            mined(&[(block(775, "minecraft:dripstone_block"), 5)]),
        )],
        lost(0, 0),
    )]
}

#[test]
fn packets_without_a_26_1_form_lose_their_entries_take_a_substitute_or_are_dropped() {
    for cases in [
        attribute_cases(),
        argument_cases(),
        statistic_cases(),
        debug_cases(),
    ] {
        check(cases);
    }
}

fn debug_cases() -> Vec<Case> {
    [
        (
            "a debug block value is dropped",
            clientbound_v776::play_clientbound::DEBUG_BLOCK_VALUE,
        ),
        (
            "a debug chunk value is dropped",
            clientbound_v776::play_clientbound::DEBUG_CHUNK_VALUE,
        ),
        (
            "a debug entity value is dropped",
            clientbound_v776::play_clientbound::DEBUG_ENTITY_VALUE,
        ),
        (
            "a debug event is dropped",
            clientbound_v776::play_clientbound::DEBUG_EVENT,
        ),
    ]
    .into_iter()
    .map(|(name, source)| (name, source, vec![], vec![], lost(1, 0)))
    .collect()
}

fn nbt(tag: &NbtTag) -> Vec<u8> {
    let mut out = Vec::new();
    tag.encode(&mut out).unwrap();
    out
}

fn hovered(action: &str, fields: &[(&str, NbtTag)]) -> NbtTag {
    let mut hover = NbtCompound::new();
    hover.put_string("action", action.to_string());
    for (name, field) in fields {
        hover.put(name, field.clone());
    }
    let mut compound = NbtCompound::new();
    compound.put_string("text", "x".to_string());
    compound.put("hover_event", NbtTag::Compound(hover));
    NbtTag::Compound(compound)
}

fn style(entity_id: &str) -> NbtTag {
    match entity(entity_id) {
        NbtTag::Compound(mut style) => {
            style.child_tags.retain(|(key, _)| key != "text");
            style.put_string("color", "red".to_string());
            NbtTag::Compound(style)
        }
        text => text,
    }
}

fn item(id: &str, components: &[&str]) -> NbtTag {
    let mut compound = NbtCompound::new();
    for key in components {
        compound.put(key, NbtTag::Compound(NbtCompound::new()));
    }
    hovered(
        "show_item",
        &[
            ("id", NbtTag::from(id)),
            ("components", NbtTag::Compound(compound)),
        ],
    )
}

fn entity(id: &str) -> NbtTag {
    hovered(
        "show_entity",
        &[
            ("id", NbtTag::from(id)),
            ("uuid", NbtTag::IntArray(vec![1, 2, 3, 4])),
        ],
    )
}

fn chat(text: &NbtTag) -> Vec<u8> {
    [nbt(text), vec![0]].concat()
}

fn named(text: &NbtTag) -> Vec<u8> {
    [
        var_int(PLAYER),
        vec![2],
        var_int(6),
        vec![1],
        nbt(text),
        vec![0xFF],
    ]
    .concat()
}

fn team(suffix: &NbtTag) -> Vec<u8> {
    [
        string("t"),
        vec![0],
        text("d"),
        text("p"),
        nbt(suffix),
        var_int(2),
        var_int(3),
        vec![0],
        vec![1],
        var_int(0),
    ]
    .concat()
}

fn team_775(suffix: &NbtTag) -> Vec<u8> {
    [
        string("t"),
        vec![0],
        text("d"),
        vec![1],
        var_int(2),
        var_int(3),
        var_int(21),
        text("p"),
        nbt(suffix),
        var_int(0),
    ]
    .concat()
}

fn named_stack(protocol: i32, text: &NbtTag) -> Vec<u8> {
    let item = id(protocol, "minecraft:item", "minecraft:stone");
    let name = id(
        protocol,
        "minecraft:data_component_type",
        "minecraft:custom_name",
    );
    let head = [var_int(1), var_int(item), var_int(1), var_int(0)];
    [head.concat(), var_int(name), nbt(text)].concat()
}

fn book_stack(protocol: i32, page: &NbtTag) -> Vec<u8> {
    let item = id(protocol, "minecraft:item", "minecraft:written_book");
    let book = id(
        protocol,
        "minecraft:data_component_type",
        "minecraft:written_book_content",
    );
    let head = [var_int(1), var_int(item), var_int(1), var_int(0)];
    let fields = [string("t"), vec![0], string("a"), var_int(0), var_int(1)];
    [
        head.concat(),
        var_int(book),
        fields.concat(),
        nbt(page),
        vec![0, 0],
    ]
    .concat()
}

fn dialog(entity_id: &str, item_id: &str) -> NbtTag {
    let mut stack = NbtCompound::new();
    stack.put_string("id", item_id.to_string());
    let mut element = NbtCompound::new();
    element.put_string("type", "minecraft:item".to_string());
    element.put("item", NbtTag::Compound(stack));
    let mut dialog = NbtCompound::new();
    dialog.put_string("type", "minecraft:notice".to_string());
    dialog.put("title", entity(entity_id));
    dialog.put("body", NbtTag::List(vec![NbtTag::Compound(element)]));
    NbtTag::Compound(dialog)
}

fn clicked(entity_id: &str, item_id: &str) -> NbtTag {
    let mut click = NbtCompound::new();
    click.put_string("action", "show_dialog".to_string());
    click.put("dialog", dialog(entity_id, item_id));
    let mut text = NbtCompound::new();
    text.put_string("text", "x".to_string());
    text.put("click_event", NbtTag::Compound(click));
    NbtTag::Compound(text)
}

fn player_entry() -> Vec<u8> {
    [
        vec![2; 16],
        string("p"),
        var_int(1),
        string("textures"),
        string("v"),
        vec![1],
        string("s"),
        vec![1],
        vec![3; 16],
        vec![0; 8],
        var_int(2),
        vec![4; 2],
        var_int(3),
        vec![5; 3],
        var_int(1),
        vec![1],
        var_int(40),
    ]
    .concat()
}

fn both(before: &[Vec<u8>], after: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>) {
    let around = |name| [before.concat(), nbt(&entity(name)), after.concat()].concat();
    (around("minecraft:sulfur_cube"), around("minecraft:slime"))
}

type LayoutRow = (Phase, i32, i32, (Vec<u8>, Vec<u8>));

fn dialog_cases() -> [Case; 2] {
    [
        (
            "a removed component type without a default of the item is not counted",
            clientbound_v776::play_clientbound::SYSTEM_CHAT,
            chat(&item(
                "minecraft:stone",
                &["!minecraft:sulfur_cube_content"],
            )),
            vec![(
                clientbound_v775::play_clientbound::SYSTEM_CHAT,
                chat(&item("minecraft:stone", &[])),
            )],
            lost(0, 0),
        ),
        (
            "a dialog of a click event maps its texts and items",
            clientbound_v776::play_clientbound::SYSTEM_CHAT,
            chat(&clicked(
                "minecraft:sulfur_cube",
                "minecraft:sulfur_cube_bucket",
            )),
            vec![(
                clientbound_v775::play_clientbound::SYSTEM_CHAT,
                chat(&clicked("minecraft:slime", "minecraft:tadpole_bucket")),
            )],
            lost(0, 0),
        ),
    ]
}

fn layout_rows() -> [LayoutRow; 6] {
    let entry = player_entry();
    let decoration = [
        var_int(id(
            776,
            "minecraft:map_decoration_type",
            "minecraft:player_off_map",
        )),
        vec![1, 2, 3],
    ]
    .concat();
    let inline_chat = [
        var_int(0),
        string("chat.type.text"),
        var_int(2),
        var_int(0),
        var_int(1),
        text("t"),
        string("chat.type.text.narrate"),
        var_int(0),
    ]
    .concat();
    let shown =
        |entity_id: &str, item_id: &str| [var_int(0), nbt(&dialog(entity_id, item_id))].concat();
    [
        (
            Phase::Game,
            clientbound_v776::play_clientbound::PLAYER_INFO_UPDATE,
            clientbound_v775::play_clientbound::PLAYER_INFO_UPDATE,
            both(
                &[vec![0xFF, 2], entry.clone(), vec![0, 1, 0], entry, vec![1]],
                &[var_int(1), vec![0]],
            ),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::COMMAND_SUGGESTIONS,
            clientbound_v775::play_clientbound::COMMAND_SUGGESTIONS,
            both(
                &[vec![1, 2, 3, 2], string("a"), vec![0], string("b"), vec![1]],
                &[],
            ),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::SERVER_LINKS,
            clientbound_v775::play_clientbound::SERVER_LINKS,
            both(
                &[
                    var_int(2),
                    vec![1],
                    var_int(9),
                    string("https://a"),
                    vec![0],
                ],
                &[string("https://b")],
            ),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::MAP_ITEM_DATA,
            clientbound_v775::play_clientbound::MAP_ITEM_DATA,
            both(
                &[
                    vec![5, 0, 0, 1, 2],
                    decoration.clone(),
                    vec![0],
                    decoration,
                    vec![1],
                ],
                &[vec![0]],
            ),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::DISGUISED_CHAT,
            clientbound_v775::play_clientbound::DISGUISED_CHAT,
            both(&[text("t"), inline_chat], &[text("t"), vec![0]]),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::SHOW_DIALOG,
            clientbound_v775::play_clientbound::SHOW_DIALOG,
            (
                shown("minecraft:sulfur_cube", "minecraft:sulfur_cube_bucket"),
                shown("minecraft:slime", "minecraft:tadpole_bucket"),
            ),
        ),
    ]
}
fn status_rows() -> [LayoutRow; 10] {
    let bar = vec![7; 16];
    let pack = [
        vec![7; 16],
        string("https://p"),
        string("h"),
        vec![0],
        vec![1],
    ]
    .concat();
    let score = [string("b"), string("o"), var_int(300)].concat();
    let objective = [
        string("o"),
        vec![2],
        text("O"),
        var_int(1),
        vec![1],
        var_int(1),
    ]
    .concat();
    [
        (
            Phase::Game,
            clientbound_v776::play_clientbound::BOSS_EVENT,
            clientbound_v775::play_clientbound::BOSS_EVENT,
            both(&[bar.clone(), var_int(0)], &[vec![0; 4], vec![6, 0, 0]]),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::BOSS_EVENT,
            clientbound_v775::play_clientbound::BOSS_EVENT,
            both(&[bar, var_int(3)], &[]),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::SET_OBJECTIVE,
            clientbound_v775::play_clientbound::SET_OBJECTIVE,
            both(&[string("o"), vec![0]], &[var_int(0), vec![0]]),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::SET_OBJECTIVE,
            clientbound_v775::play_clientbound::SET_OBJECTIVE,
            (
                [&objective[..], &nbt(&style("minecraft:sulfur_cube"))].concat(),
                [&objective[..], &nbt(&style("minecraft:slime"))].concat(),
            ),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::SET_SCORE,
            clientbound_v775::play_clientbound::SET_SCORE,
            both(&[score.clone(), vec![1]], &[vec![1], var_int(2), text("G")]),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::SET_SCORE,
            clientbound_v775::play_clientbound::SET_SCORE,
            both(&[score, vec![0, 1], var_int(2)], &[]),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::SERVER_DATA,
            clientbound_v775::play_clientbound::SERVER_DATA,
            both(&[], &[vec![1], var_int(3), vec![1, 2, 3]]),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::TEST_INSTANCE_BLOCK_STATUS,
            clientbound_v775::play_clientbound::TEST_INSTANCE_BLOCK_STATUS,
            both(&[], &[vec![1], var_int(300), var_int(-1), var_int(5)]),
        ),
        (
            Phase::Game,
            clientbound_v776::play_clientbound::RESOURCE_PACK_PUSH,
            clientbound_v775::play_clientbound::RESOURCE_PACK_PUSH,
            both(std::slice::from_ref(&pack), &[]),
        ),
        (
            Phase::Configuration,
            clientbound_v776::configuration_clientbound::RESOURCE_PACK_PUSH,
            clientbound_v775::configuration_clientbound::RESOURCE_PACK_PUSH,
            both(&[pack], &[]),
        ),
    ]
}

fn configuration_rows() -> [LayoutRow; 3] {
    [
        (
            Phase::Configuration,
            clientbound_v776::configuration_clientbound::SHOW_DIALOG,
            clientbound_v775::configuration_clientbound::SHOW_DIALOG,
            (
                nbt(&dialog(
                    "minecraft:sulfur_cube",
                    "minecraft:sulfur_cube_bucket",
                )),
                nbt(&dialog("minecraft:slime", "minecraft:tadpole_bucket")),
            ),
        ),
        (
            Phase::Configuration,
            clientbound_v776::configuration_clientbound::DISCONNECT,
            clientbound_v775::configuration_clientbound::DISCONNECT,
            both(&[], &[]),
        ),
        (
            Phase::Configuration,
            clientbound_v776::configuration_clientbound::SERVER_LINKS,
            clientbound_v775::configuration_clientbound::SERVER_LINKS,
            both(&[var_int(1), vec![0]], &[string("https://b")]),
        ),
    ]
}

#[test]
fn a_hover_maps_its_item_and_entity_keys_by_field() {
    let system = |text: &NbtTag| {
        (
            clientbound_v776::play_clientbound::SYSTEM_CHAT,
            chat(text),
            vec![(clientbound_v775::play_clientbound::SYSTEM_CHAT, chat(text))],
        )
    };
    let bucket = |id: &str, components: &[&str]| chat(&item(id, components));
    let rarity = ["minecraft:rarity"];
    let content = ["minecraft:sulfur_cube_content", "minecraft:rarity"];
    let kept = system(&item("minecraft:stone", &rarity));
    let mut cases = vec![
        (
            "an item key without a 26.1 entry takes its substitute",
            clientbound_v776::play_clientbound::SYSTEM_CHAT,
            bucket("minecraft:sulfur_cube_bucket", &rarity),
            vec![(
                clientbound_v775::play_clientbound::SYSTEM_CHAT,
                bucket("minecraft:tadpole_bucket", &rarity),
            )],
            lost(0, 0),
        ),
        (
            "a component type without a 26.1 entry is removed",
            clientbound_v776::play_clientbound::SYSTEM_CHAT,
            bucket("minecraft:stone", &content),
            vec![(
                clientbound_v775::play_clientbound::SYSTEM_CHAT,
                bucket("minecraft:stone", &rarity),
            )],
            lost(0, 1),
        ),
        (
            "an entity key without a 26.1 entry takes its substitute",
            clientbound_v776::play_clientbound::SYSTEM_CHAT,
            chat(&entity("minecraft:sulfur_cube")),
            vec![(
                clientbound_v775::play_clientbound::SYSTEM_CHAT,
                chat(&entity("minecraft:slime")),
            )],
            lost(0, 0),
        ),
        (
            "a known item key stays",
            clientbound_v776::play_clientbound::SYSTEM_CHAT,
            kept.1,
            kept.2,
            lost(0, 0),
        ),
        (
            "a custom name of entity data maps its hover",
            clientbound_v776::play_clientbound::SET_ENTITY_DATA,
            named(&entity("minecraft:sulfur_cube")),
            vec![(
                clientbound_v775::play_clientbound::SET_ENTITY_DATA,
                named(&entity("minecraft:slime")),
            )],
            lost(0, 0),
        ),
        (
            "a team suffix maps its hover",
            clientbound_v776::play_clientbound::SET_PLAYER_TEAM,
            team(&entity("minecraft:sulfur_cube")),
            vec![(
                clientbound_v775::play_clientbound::SET_PLAYER_TEAM,
                team_775(&entity("minecraft:slime")),
            )],
            lost(0, 0),
        ),
        (
            "a stack name maps its hover",
            clientbound_v776::play_clientbound::SET_CURSOR_ITEM,
            named_stack(776, &entity("minecraft:sulfur_cube")),
            vec![(
                clientbound_v775::play_clientbound::SET_CURSOR_ITEM,
                named_stack(775, &entity("minecraft:slime")),
            )],
            lost(0, 0),
        ),
        (
            "a book page maps its hover",
            clientbound_v776::play_clientbound::SET_CURSOR_ITEM,
            book_stack(776, &item("minecraft:stone", &content)),
            vec![(
                clientbound_v775::play_clientbound::SET_CURSOR_ITEM,
                book_stack(775, &item("minecraft:stone", &rarity)),
            )],
            lost(0, 1),
        ),
    ];
    cases.extend(dialog_cases());
    check(cases);
    let rows = layout_rows().into_iter().chain(configuration_rows());
    for (phase, source, target, (body, expected)) in rows.chain(status_rows()) {
        let run = translate_in(phase, source, &body);
        assert_eq!(run.records, vec![(target, expected)], "{source}");
        assert_eq!(run.counters, lost(0, 0), "{source}");
    }
}

fn json_text(item: &str, entity: &str, components: &str) -> String {
    format!(
        r#"{{"text":"x","extra":[{{"text":"y","hover_event":{{"action":"show_entity","id":"{entity}","uuid":[1,2,3,4]}}}}],"hover_event":{{"action":"show_item","id":"{item}","components":{{{components}}}}}}}"#
    )
}

#[test]
fn a_login_disconnect_maps_the_hovers_of_its_json_text() {
    let source = json_text(
        "minecraft:sulfur_cube_bucket",
        "minecraft:sulfur_cube",
        r#""minecraft:sulfur_cube_content":{},"minecraft:rarity":"rare""#,
    );
    let run = translate_in(
        Phase::Login,
        clientbound_v776::login_clientbound::LOGIN_DISCONNECT,
        &string(&source),
    );
    let [(id, body)] = run.records.as_slice() else {
        panic!("one record");
    };
    let mut json = body.as_slice();
    VarInt::decode(&mut json).unwrap();
    let expected = json_text(
        "minecraft:tadpole_bucket",
        "minecraft:slime",
        r#""minecraft:rarity":"rare""#,
    );
    assert_eq!(*id, clientbound_v775::login_clientbound::LOGIN_DISCONNECT);
    assert_eq!(json, expected.as_bytes());
    assert_eq!(run.counters, lost(0, 1));
}

fn argument_node(protocol: i32, parser: &str, registry: Option<&str>) -> Vec<u8> {
    let parser = id(
        protocol,
        "minecraft:command_argument_type",
        &format!("minecraft:{parser}"),
    );
    let mut bytes = [var_int(1), vec![2, 0], string("x"), var_int(parser)].concat();
    bytes.extend(registry.map(string).unwrap_or_default());
    bytes.extend(var_int(0));
    bytes
}

fn commands_after_sync(synced: Option<&'static str>, input: &[u8]) -> Vec<(i32, Vec<u8>)> {
    let (hop, mut state) = session();
    if let Some(synced) = synced {
        let mut body = Vec::new();
        ClientboundRegistryData {
            registry: ResourceLocation::new_static(synced).unwrap(),
            entries: vec![],
        }
        .encode(&mut body)
        .unwrap();
        run(
            &mut state,
            &hop,
            Phase::Configuration,
            clientbound_v776::configuration_clientbound::REGISTRY_DATA,
            &body,
        );
    }
    run(
        &mut state,
        &hop,
        Phase::Game,
        clientbound_v776::play_clientbound::COMMANDS,
        input,
    )
    .records
}

#[test]
fn a_resource_argument_follows_the_registries_the_client_holds() {
    let structure = Some("minecraft:worldgen/structure");
    let table = [
        (
            "held: a static registry",
            None,
            "resource",
            Some("minecraft:item"),
            "resource",
            Some("minecraft:item"),
        ),
        (
            "held: a registry that the server synchronized",
            Some("minecraft:dialog"),
            "resource_or_tag",
            Some("minecraft:dialog"),
            "resource_or_tag",
            Some("minecraft:dialog"),
        ),
        (
            "in 26.1 and not held: a resource",
            None,
            "resource",
            structure,
            "resource_key",
            structure,
        ),
        (
            "in 26.1 and not held: a resource or tag",
            None,
            "resource_or_tag",
            structure,
            "resource_or_tag_key",
            structure,
        ),
        (
            "in 26.1 and not held: a selector",
            None,
            "resource_selector",
            structure,
            "resource_location",
            None,
        ),
        (
            "in 26.1 and not held: a key form stays",
            None,
            "resource_key",
            structure,
            "resource_key",
            structure,
        ),
        (
            "absent in 26.1: a resource or tag",
            None,
            "resource_or_tag",
            Some("minecraft:sulfur_cube_archetype"),
            "resource_location",
            None,
        ),
        (
            "absent in 26.1: a key form",
            None,
            "resource_or_tag_key",
            Some("minecraft:sulfur_cube_archetype"),
            "resource_location",
            None,
        ),
    ];
    for (name, synced, source, registry, target, expected) in table {
        assert_eq!(
            commands_after_sync(synced, &argument_node(776, source, registry)),
            vec![(
                clientbound_v775::play_clientbound::COMMANDS,
                argument_node(775, target, expected)
            )],
            "{name}"
        );
    }
}
