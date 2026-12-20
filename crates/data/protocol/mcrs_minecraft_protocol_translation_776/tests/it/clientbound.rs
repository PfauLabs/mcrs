use crate::components::{newer_id, older_id};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt, VarLong};
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_translation_776::State;
use mcrs_minecraft_protocol_translation_core::{
    Counters, Frame, HopContext, Phase, Records, SessionState, Settings,
};

use mcrs_minecraft_resource::ResourceLocation;

use crate::chunk::{entity_chunk, schema, var_int};
use crate::driver::{hop_down, id};

type Record = (i32, Vec<u8>);

fn run(hop_id: i32, body: &[u8]) -> (Vec<Record>, Counters) {
    run_in(Phase::Game, hop_id, body)
}

fn run_in(phase: Phase, hop_id: i32, body: &[u8]) -> (Vec<Record>, Counters) {
    let hop = HopContext::new(schema(777), schema(776)).unwrap();
    let mut state = SessionState::new(Settings::default(), schema(777), schema(776)).unwrap();
    let records = run_on(&hop, &mut state, phase, hop_id, body);
    (records, state.counters)
}

fn run_on(
    hop: &HopContext,
    state: &mut SessionState,
    phase: Phase,
    hop_id: i32,
    body: &[u8],
) -> Vec<Record> {
    let mut buf = Vec::new();
    hop_down(
        hop,
        state,
        &mut State::default(),
        phase,
        Frame { id: hop_id, body },
        Records { buf: &mut buf },
    )
    .unwrap();
    let mut records = Vec::new();
    let mut rest = buf.as_slice();
    while !rest.is_empty() {
        let (length, tail) = rest.split_at(4);
        let length = u32::from_be_bytes(length.try_into().unwrap()) as usize;
        let (mut packet, tail) = tail.split_at(length);
        let id = VarInt::decode(&mut packet).unwrap().0;
        records.push((id, packet.to_vec()));
        rest = tail;
    }
    records
}

fn string(text: &str) -> Vec<u8> {
    [var_int(text.len() as i32), text.as_bytes().to_vec()].concat()
}

fn spawn_info(game_mode: i32, previous: i32) -> Vec<u8> {
    [
        var_int(0),
        string("minecraft:overworld"),
        vec![0; 8],
        var_int(game_mode),
        var_int(previous),
    ]
    .concat()
}

#[test]
fn spawn_info_game_modes_become_bytes() {
    let login_head = [
        vec![0, 0, 0, 7, 0],
        var_int(1),
        string("minecraft:overworld"),
        var_int(20),
        var_int(10),
        var_int(10),
        vec![0, 1, 0],
    ]
    .concat();
    let table = [(1, 0, 1, 0xFF), (0, 2, 0, 1), (3, 4, 3, 3)];
    for (mode, previous, want_mode, want_previous) in table {
        let tail = vec![9, 9];
        let login = [login_head.clone(), spawn_info(mode, previous), tail.clone()].concat();
        let (records, _) = run(clientbound_v777::play_clientbound::LOGIN, &login);
        let expected = [
            login_head.clone(),
            [
                var_int(0),
                string("minecraft:overworld"),
                vec![0; 8],
                vec![want_mode, want_previous],
            ]
            .concat(),
            tail.clone(),
        ]
        .concat();
        assert_eq!(
            records,
            vec![(clientbound_v776::play_clientbound::LOGIN, expected)]
        );

        let respawn = [spawn_info(mode, previous), tail.clone()].concat();
        let (records, _) = run(clientbound_v777::play_clientbound::RESPAWN, &respawn);
        let expected = [
            var_int(0),
            string("minecraft:overworld"),
            vec![0; 8],
            vec![want_mode, want_previous],
            tail,
        ]
        .concat();
        assert_eq!(
            records,
            vec![(clientbound_v776::play_clientbound::RESPAWN, expected)]
        );
    }
}

#[test]
fn swing_and_animate_map_their_actions() {
    let swing = clientbound_v777::play_clientbound::SWING_ANIMATION;
    let animate = clientbound_v777::play_clientbound::ANIMATE;
    let table = [
        (swing, vec![5, 0], Some(vec![5, 0])),
        (swing, vec![5, 1], Some(vec![5, 3])),
        (swing, vec![5, 2], None),
        (animate, vec![5, 0], Some(vec![5, 2])),
        (animate, vec![5, 1], Some(vec![5, 4])),
        (animate, vec![5, 2], Some(vec![5, 5])),
        (animate, vec![5, 3], None),
    ];
    for (packet, body, want) in table {
        let (records, dropped) = run(packet, &body);
        if let Some(body) = want {
            assert_eq!(
                records,
                vec![(clientbound_v776::play_clientbound::ANIMATE, body)]
            );
            assert_eq!(dropped.dropped, 0);
        } else {
            assert!(records.is_empty());
            assert_eq!(dropped.dropped, 1);
        }
    }
}

#[test]
fn a_partial_filter_mask_changes_from_bytes_to_longs() {
    let signed = [
        var_int(3),
        vec![1; 16],
        var_int(0),
        vec![0],
        string("hi"),
        vec![0; 16],
        var_int(0),
        vec![0],
        var_int(2),
    ]
    .concat();
    let names = [var_int(1), vec![8, 0, 2], b"hi".to_vec(), vec![0]].concat();
    let table = [
        (vec![1, 0x0E], vec![1, 0, 0, 0, 0, 0, 0, 0, 0x0E]),
        (vec![0], vec![0]),
    ];
    for (mask, longs) in table {
        let body = [signed.clone(), mask, names.clone()].concat();
        let (records, _) = run(clientbound_v777::play_clientbound::PLAYER_CHAT, &body);
        let expected = [signed.clone(), longs, names.clone()].concat();
        assert_eq!(
            records,
            vec![(clientbound_v776::play_clientbound::PLAYER_CHAT, expected)]
        );
    }
}

#[test]
fn relative_moves_split_when_the_sum_leaves_a_short() {
    let entity = var_int(9);
    let step = |ticks: i32, delta: [i16; 3]| {
        [
            var_int(ticks),
            delta.iter().flat_map(|axis| axis.to_be_bytes()).collect(),
        ]
        .concat()
    };
    let body = [
        entity.clone(),
        var_int(2 << 1 | 1),
        step(1, [20000, 0, -5]),
        step(1, [20000, 1, -5]),
        vec![10, 20],
    ]
    .concat();
    let (records, _) = run(
        clientbound_v777::play_clientbound::MOVE_ENTITY_POS_ROT,
        &body,
    );
    let shorts =
        |delta: [i16; 3]| -> Vec<u8> { delta.iter().flat_map(|axis| axis.to_be_bytes()).collect() };
    assert_eq!(
        records,
        vec![
            (
                clientbound_v776::play_clientbound::MOVE_ENTITY_POS,
                [entity.clone(), shorts([20000, 0, -5]), vec![0]].concat()
            ),
            (
                clientbound_v776::play_clientbound::MOVE_ENTITY_POS_ROT,
                [entity, shorts([20000, 1, -5]), vec![10, 20, 1]].concat()
            ),
        ]
    );
}

#[test]
fn a_cushion_spawns_an_interaction_with_its_size() {
    let cushion = id(777, "minecraft:entity_type", "minecraft:cushion");
    let interaction = id(776, "minecraft:entity_type", "minecraft:interaction");
    let body = [
        var_int(4),
        vec![2; 16],
        var_int(cushion),
        vec![0; 24],
        vec![0],
        vec![0; 3],
        var_int(0),
        vec![],
    ]
    .concat();
    let (records, _) = run(clientbound_v777::play_clientbound::ADD_ENTITY, &body);
    let expected_data = [
        var_int(4),
        vec![8, 3],
        1.0f32.to_be_bytes().to_vec(),
        vec![9, 3],
        0.25f32.to_be_bytes().to_vec(),
        vec![10, 8, 1, 0xFF],
    ]
    .concat();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].0, clientbound_v776::play_clientbound::ADD_ENTITY);
    assert_eq!(
        records[0].1,
        [
            var_int(4),
            vec![2; 16],
            var_int(interaction),
            vec![0; 24],
            vec![0],
            vec![0; 3],
            var_int(0)
        ]
        .concat()
    );
    assert_eq!(
        records[1],
        (
            clientbound_v776::play_clientbound::SET_ENTITY_DATA,
            expected_data
        )
    );
}

#[test]
fn entity_data_drops_the_dye_colour_value_and_keeps_a_profile() {
    let table = [
        (
            [var_int(4), vec![8], var_int(41), vec![0; 8], vec![0xFF]].concat(),
            Some([var_int(4), vec![8], var_int(41), vec![0; 8], vec![0xFF]].concat()),
        ),
        (
            [
                var_int(4),
                vec![8],
                var_int(43),
                var_int(7),
                vec![0, 1, 1, 0xFF],
            ]
            .concat(),
            Some([var_int(4), vec![0, 1, 1, 0xFF]].concat()),
        ),
        (
            [var_int(4), vec![8], var_int(43), var_int(7), vec![0xFF]].concat(),
            None,
        ),
    ];
    for (body, want) in table {
        let (records, dropped) = run(clientbound_v777::play_clientbound::SET_ENTITY_DATA, &body);
        if let Some(body) = want {
            assert_eq!(
                records,
                vec![(clientbound_v776::play_clientbound::SET_ENTITY_DATA, body)]
            );
            assert_eq!(dropped.dropped, 0);
        } else {
            assert!(records.is_empty());
            assert_eq!(dropped.dropped, 1);
        }
    }
}

#[test]
fn level_events_without_a_counterpart_are_dropped() {
    let event = |code: i32| -> Vec<u8> {
        [code.to_be_bytes().to_vec(), vec![0; 8], vec![0; 4], vec![0]].concat()
    };
    for code in [1053, 1054, 2014, 2020] {
        let (records, dropped) = run(
            clientbound_v777::play_clientbound::LEVEL_EVENT,
            &event(code),
        );
        assert!(records.is_empty());
        assert_eq!(dropped.dropped, 1);
    }
    let (records, dropped) = run(
        clientbound_v777::play_clientbound::LEVEL_EVENT,
        &event(3003),
    );
    assert_eq!(dropped.dropped, 0);
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].0,
        clientbound_v776::play_clientbound::LEVEL_PARTICLES
    );
}

#[test]
fn particles_of_count_zero_carry_the_velocity_in_the_distances() {
    let end_rod = id(777, "minecraft:particle_type", "minecraft:end_rod");
    let end_rod_776 = id(776, "minecraft:particle_type", "minecraft:end_rod");
    let floats = |values: [f32; 3]| -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    };
    let body = [
        var_int(end_rod),
        vec![0, 0],
        vec![0; 24],
        floats([1.0, 2.0, 3.0]),
        floats([0.01, 0.02, 0.03]),
        var_int(0),
        var_int(0),
    ]
    .concat();
    let (records, _) = run(clientbound_v777::play_clientbound::LEVEL_PARTICLES, &body);
    let expected = [
        vec![0, 0],
        vec![0; 24],
        floats([0.01 * 1.0, 0.02 * 2.0, 0.03 * 3.0]),
        1.0f32.to_be_bytes().to_vec(),
        0i32.to_be_bytes().to_vec(),
        var_int(end_rod_776),
    ]
    .concat();
    assert_eq!(
        records,
        vec![(
            clientbound_v776::play_clientbound::LEVEL_PARTICLES,
            expected
        )]
    );
}

#[test]
fn an_explosion_that_plays_no_sound_uses_the_empty_sound() {
    let sound = id(
        777,
        "minecraft:sound_event",
        "minecraft:entity.generic.explode",
    );
    let empty = id(
        776,
        "minecraft:sound_event",
        "minecraft:intentionally_empty",
    );
    let smoke = id(777, "minecraft:particle_type", "minecraft:explosion");
    let smoke_776 = id(776, "minecraft:particle_type", "minecraft:explosion");
    let head = [vec![0; 32], vec![0]].concat();
    for (flag, holder) in [
        (
            1u8,
            id(
                776,
                "minecraft:sound_event",
                "minecraft:entity.generic.explode",
            ),
        ),
        (0, empty),
    ] {
        let body = [
            head.clone(),
            var_int(smoke),
            var_int(sound + 1),
            var_int(0),
            vec![flag],
        ]
        .concat();
        let (records, _) = run(clientbound_v777::play_clientbound::EXPLODE, &body);
        let expected = [
            head.clone(),
            var_int(smoke_776),
            var_int(holder + 1),
            var_int(0),
        ]
        .concat();
        assert_eq!(
            records,
            vec![(clientbound_v776::play_clientbound::EXPLODE, expected)]
        );
    }
}

#[test]
fn command_argument_numbers_match_the_registries() {
    let table = [
        (777, "brigadier:float", 1),
        (777, "brigadier:double", 2),
        (777, "brigadier:integer", 3),
        (777, "brigadier:long", 4),
        (777, "brigadier:string", 5),
        (777, "minecraft:entity", 6),
        (777, "minecraft:score_holder", 31),
        (777, "minecraft:item_slots", 35),
        (777, "minecraft:resource_location", 36),
        (777, "minecraft:time", 43),
        (777, "minecraft:resource_or_tag", 44),
        (777, "minecraft:resource_or_tag_key", 45),
        (777, "minecraft:resource", 46),
        (777, "minecraft:resource_key", 47),
        (777, "minecraft:resource_selector", 48),
        (777, "minecraft:context_float_provider", 55),
        (777, "minecraft:context_int_provider", 56),
        (777, "minecraft:slot_source", 57),
        (777, "minecraft:feature", 59),
        (777, "minecraft:swing_animation", 60),
        (776, "minecraft:resource_location", 36),
        (776, "minecraft:item_slots", 35),
        (776, "minecraft:resource_key", 47),
        (776, "brigadier:string", 5),
    ];
    for (protocol, key, want) in table {
        assert_eq!(
            id(protocol, "minecraft:command_argument_type", key),
            want,
            "{key}"
        );
    }
}

#[test]
fn the_argument_of_a_command_node_is_translated() {
    let node =
        |flags: u8, parser: Vec<u8>| -> Vec<u8> { [vec![flags, 0], string("x"), parser].concat() };
    let swing = var_int(60);
    let body = [
        var_int(2),
        node(2, swing),
        node(2, [var_int(59)].concat()),
        var_int(0),
    ]
    .concat();
    let (records, _) = run(clientbound_v777::play_clientbound::COMMANDS, &body);
    let expected = [
        var_int(2),
        node(2, [var_int(5), var_int(0)].concat()),
        node(
            2,
            [var_int(47), string("minecraft:worldgen/configured_feature")].concat(),
        ),
        var_int(0),
    ]
    .concat();
    assert_eq!(
        records,
        vec![(clientbound_v776::play_clientbound::COMMANDS, expected)]
    );
}

#[test]
fn a_poplar_particle_becomes_tinted_leaves_with_its_colour() {
    let tinted = id(776, "minecraft:particle_type", "minecraft:tinted_leaves");
    let table = [
        ("minecraft:red_poplar_leaves", 0xFFFF_483Au32),
        ("minecraft:orange_poplar_leaves", 0xFFFF_761B),
        ("minecraft:yellow_poplar_leaves", 0xFFFF_A62E),
    ];
    for (key, colour) in table {
        let (records, _) = run(
            clientbound_v777::play_clientbound::LEVEL_PARTICLES,
            &particle_body(key, 0, 0),
        );
        let expected_tail = [var_int(tinted), colour.to_be_bytes().to_vec()].concat();
        assert!(records[0].1.ends_with(&expected_tail), "{key}");
    }
}

#[test]
fn a_random_mode_burst_stops_at_the_limit_and_counts_the_rest() {
    let (records, dropped) = run(
        clientbound_v777::play_clientbound::LEVEL_PARTICLES,
        &particle_body("minecraft:end_rod", 70, 1),
    );
    assert_eq!(records.len(), 64);
    assert_eq!(dropped.degraded, 1);
}

fn particle_body(key: &str, count: i32, mode: i32) -> Vec<u8> {
    let floats = |values: [f32; 3]| -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    };
    [
        var_int(id(777, "minecraft:particle_type", key)),
        vec![0, 0],
        vec![0; 24],
        floats([1.0, 1.0, 1.0]),
        floats([0.1, 0.1, 0.1]),
        var_int(count),
        var_int(mode),
    ]
    .concat()
}

fn item_of(protocol: i32, key: &str) -> i32 {
    id(protocol, "minecraft:item", &format!("minecraft:{key}"))
}

fn plain_stack(item: i32) -> Vec<u8> {
    [var_int(1), var_int(item), var_int(0), var_int(0)].concat()
}

#[test]
fn an_item_in_entity_data_particles_and_advancements_maps_to_26_2() {
    let (apple_new, apple_old) = (item_of(777, "apple"), item_of(776, "apple"));
    assert_ne!(apple_new, apple_old);

    let body = [
        var_int(4),
        vec![0],
        var_int(7),
        plain_stack(apple_new),
        vec![1],
        var_int(7),
        plain_stack(apple_new),
        vec![0xFF],
    ]
    .concat();
    let (records, dropped) = run(clientbound_v777::play_clientbound::SET_ENTITY_DATA, &body);
    let want = [
        var_int(4),
        vec![0],
        var_int(7),
        plain_stack(apple_old),
        vec![1],
        var_int(7),
        plain_stack(apple_old),
        vec![0xFF],
    ]
    .concat();
    assert_eq!(
        records,
        vec![(clientbound_v776::play_clientbound::SET_ENTITY_DATA, want)]
    );
    assert_eq!(dropped.dropped, 0);

    let title = vec![8, 0, 1, b'x'];
    let advancement = |icon: i32, position: &[u8], before: &[u8]| {
        [
            vec![0],
            var_int(1),
            string("a:b"),
            vec![0, 1],
            title.clone(),
            title.clone(),
            var_int(icon),
            var_int(1),
            var_int(0),
            var_int(0),
            var_int(0),
            vec![0, 0, 0, 0],
            before.to_vec(),
            var_int(1),
            var_int(1),
            string("c"),
            vec![0],
            position.to_vec(),
        ]
        .concat()
    };
    let position = [1.5f32.to_be_bytes(), 2.5f32.to_be_bytes()].concat();
    let source = [advancement(apple_new, &position, &[]), vec![0, 0, 0]].concat();
    let (records, dropped) = run(
        clientbound_v777::play_clientbound::UPDATE_ADVANCEMENTS,
        &source,
    );
    let want = [
        vec![0],
        var_int(1),
        string("a:b"),
        vec![0, 1],
        title.clone(),
        title.clone(),
        var_int(apple_old),
        var_int(1),
        var_int(0),
        var_int(0),
        var_int(0),
        vec![0, 0, 0, 0],
        position,
        var_int(1),
        var_int(1),
        string("c"),
        vec![0],
        vec![0, 0, 0],
    ]
    .concat();
    assert_eq!(
        records,
        vec![(
            clientbound_v776::play_clientbound::UPDATE_ADVANCEMENTS,
            want
        )]
    );
    assert_eq!(dropped.dropped, 0);
}

#[test]
fn a_tag_display_with_a_list_of_items_becomes_a_composite() {
    let display = |name: &str| id(777, "minecraft:slot_display", &format!("minecraft:{name}"));
    let stonecutter = id(777, "minecraft:recipe_display", "minecraft:stonecutter");
    let (coal, charcoal) = (item_of(777, "coal"), item_of(777, "charcoal"));
    let body = [
        var_int(9),
        var_int(stonecutter),
        var_int(display("tag")),
        var_int(3),
        var_int(coal),
        var_int(charcoal),
        var_int(display("tag")),
        var_int(0),
        string("minecraft:planks"),
        var_int(display("empty")),
    ]
    .concat();
    let (records, dropped) = run(
        clientbound_v777::play_clientbound::PLACE_GHOST_RECIPE,
        &body,
    );
    let want = [
        var_int(9),
        var_int(stonecutter),
        var_int(display("composite")),
        var_int(2),
        var_int(display("item")),
        var_int(item_of(776, "coal")),
        var_int(display("item")),
        var_int(item_of(776, "charcoal")),
        var_int(display("tag")),
        string("minecraft:planks"),
        var_int(display("empty")),
    ]
    .concat();
    assert_eq!(
        records,
        vec![(clientbound_v776::play_clientbound::PLACE_GHOST_RECIPE, want)]
    );
    assert_eq!(dropped.dropped, 0);
}

#[test]
fn statistics_that_map_to_one_entry_are_summed() {
    let stat = |kind: &str| id(777, "minecraft:stat_type", &format!("minecraft:{kind}"));
    let custom = |protocol, key: &str| {
        id(
            protocol,
            "minecraft:custom_stat",
            &format!("minecraft:{key}"),
        )
    };
    let first = id(777, "minecraft:item", "minecraft:white_wool_stairs");
    let second = id(777, "minecraft:item", "minecraft:orange_wool_stairs");
    let quartz = id(776, "minecraft:item", "minecraft:quartz_stairs");
    let body = [
        var_int(5),
        var_int(stat("crafted")),
        var_int(first),
        var_int(4),
        var_int(stat("custom")),
        var_int(custom(777, "sleep_in_straw_bed")),
        var_int(7),
        var_int(stat("crafted")),
        var_int(second),
        var_int(6),
        var_int(stat("custom")),
        var_int(custom(777, "sleep_in_bed")),
        var_int(5),
        var_int(stat("custom")),
        var_int(custom(777, "open_chest")),
        var_int(1),
    ]
    .concat();
    let (records, dropped) = run(clientbound_v777::play_clientbound::AWARD_STATS, &body);
    let want = [
        var_int(3),
        var_int(stat("crafted")),
        var_int(quartz),
        var_int(10),
        var_int(stat("custom")),
        var_int(custom(776, "sleep_in_bed")),
        var_int(12),
        var_int(stat("custom")),
        var_int(custom(776, "open_chest")),
        var_int(1),
    ]
    .concat();
    assert_eq!(
        records,
        vec![(clientbound_v776::play_clientbound::AWARD_STATS, want)]
    );
    assert_eq!(dropped.dropped, 0);
}

fn component_of(protocol: i32, key: &str) -> i32 {
    id(
        protocol,
        "minecraft:data_component_type",
        &format!("minecraft:{key}"),
    )
}

fn nbt_string(text: &str) -> Vec<u8> {
    [vec![8, 0, text.len() as u8], text.as_bytes().to_vec()].concat()
}

#[test]
fn a_trade_cost_maps_each_required_component_like_an_added_value() {
    let name = || {
        [
            var_int(component_of(777, "custom_name")),
            nbt_string("Coin"),
        ]
        .concat()
    };
    let waxed = || var_int(component_of(777, "waxed"));
    let swing = || {
        [
            var_int(component_of(777, "attack_animation")),
            var_int(0),
            var_int(8),
        ]
        .concat()
    };
    let name_776 = || {
        [
            var_int(component_of(776, "custom_name")),
            nbt_string("Coin"),
        ]
        .concat()
    };
    let swing_776 = || {
        [
            var_int(component_of(776, "swing_animation")),
            var_int(0),
            var_int(8),
        ]
        .concat()
    };
    let table = [
        (vec![], vec![], 0),
        (vec![name()], vec![name_776()], 0),
        (vec![waxed()], vec![], 1),
        (vec![waxed(), name(), waxed()], vec![name_776()], 2),
        (vec![swing()], vec![swing_776()], 0),
    ];
    for (entries, want, cut) in table {
        let cost = |item, entries: &[Vec<u8>]| {
            [
                var_int(item_of(item, "emerald")),
                var_int(3),
                var_int(entries.len() as i32),
                entries.concat(),
            ]
            .concat()
        };
        let tail = [vec![0], vec![0; 24]].concat();
        let offer = |protocol, entries: &[Vec<u8>]| {
            [
                cost(protocol, entries),
                plain_stack(item_of(protocol, "diamond")),
                vec![1],
                cost(protocol, entries),
                tail.clone(),
            ]
            .concat()
        };
        let packet = |protocol, entries: &[Vec<u8>]| {
            [
                var_int(2),
                var_int(1),
                offer(protocol, entries),
                vec![1, 0, 0, 1, 0],
            ]
            .concat()
        };
        let body = packet(777, &entries);
        let (records, dropped) = run(clientbound_v777::play_clientbound::MERCHANT_OFFERS, &body);
        assert_eq!(
            records,
            vec![(
                clientbound_v776::play_clientbound::MERCHANT_OFFERS,
                packet(776, &want)
            )]
        );
        assert_eq!(dropped.degraded, 2 * cut);
    }
}

#[test]
fn a_map_decoration_keeps_its_rotation_and_its_optional_name() {
    let kind = |protocol, key: &str| {
        id(
            protocol,
            "minecraft:map_decoration_type",
            &format!("minecraft:{key}"),
        )
    };
    let body = |protocol| {
        [
            var_int(7),
            vec![0, 0, 1],
            var_int(3),
            var_int(kind(protocol, "banner_white")),
            vec![10, 20, 4, 1],
            nbt_string("Base"),
            var_int(kind(protocol, "player_off_map")),
            vec![1, 2, 4, 0],
            var_int(kind(protocol, "mansion")),
            vec![3, 4, 0, 0],
            vec![0],
        ]
        .concat()
    };
    let (records, dropped) = run(
        clientbound_v777::play_clientbound::MAP_ITEM_DATA,
        &body(777),
    );
    assert_eq!(
        records,
        vec![(clientbound_v776::play_clientbound::MAP_ITEM_DATA, body(776))]
    );
    assert_eq!(dropped.dropped, 0);
}

#[test]
fn a_slot_display_with_a_component_maps_the_type_by_key() {
    let display = |name: &str| id(777, "minecraft:slot_display", &format!("minecraft:{name}"));
    let stonecutter = id(777, "minecraft:recipe_display", "minecraft:stonecutter");
    let table = [
        ("dye", "dye", 0),
        ("attack_animation", "swing_animation", 0),
        ("waxed", "", 1),
    ];
    for (source, target, cut) in table {
        let inner = |protocol| {
            [
                var_int(display("item")),
                var_int(item_of(protocol, "apple")),
            ]
            .concat()
        };
        let body = [
            var_int(9),
            var_int(stonecutter),
            var_int(display("only_with_component")),
            inner(777),
            var_int(component_of(777, source)),
            var_int(display("empty")),
            var_int(display("empty")),
        ]
        .concat();
        let wrapped = if target.is_empty() {
            inner(776)
        } else {
            [
                var_int(display("only_with_component")),
                inner(776),
                var_int(component_of(776, target)),
            ]
            .concat()
        };
        let want = [
            var_int(9),
            var_int(stonecutter),
            wrapped,
            var_int(display("empty")),
            var_int(display("empty")),
        ]
        .concat();
        let (records, dropped) = run(
            clientbound_v777::play_clientbound::PLACE_GHOST_RECIPE,
            &body,
        );
        assert_eq!(
            records,
            vec![(clientbound_v776::play_clientbound::PLACE_GHOST_RECIPE, want)]
        );
        assert_eq!(dropped.degraded, cut);
    }
}

const EMERALD_BLOCK_STATE: (i32, i32) = (11469, 9727);
const NETHERITE_INGOT: (i32, i32) = (1023, 937);

fn long(value: i64) -> Vec<u8> {
    let mut out = Vec::new();
    VarLong(value).encode(&mut out).unwrap();
    out
}

#[test]
fn block_and_sound_packets_map_the_ids_of_their_registries() {
    let (state, mapped_state) = EMERALD_BLOCK_STATE;
    let position = vec![1, 2, 3, 4, 5, 6, 7, 8];
    let emerald_block = (
        id(777, "minecraft:block", "minecraft:emerald_block"),
        id(776, "minecraft:block", "minecraft:emerald_block"),
    );
    let holder = |protocol| {
        var_int(
            id(
                protocol,
                "minecraft:sound_event",
                "minecraft:block.stone.step",
            ) + 1,
        )
    };
    let local = 0x123;
    let table = [
        (
            clientbound_v777::play_clientbound::BLOCK_UPDATE,
            [position.clone(), var_int(state)].concat(),
            clientbound_v776::play_clientbound::BLOCK_UPDATE,
            [position.clone(), var_int(mapped_state)].concat(),
        ),
        (
            clientbound_v777::play_clientbound::SECTION_BLOCKS_UPDATE,
            [
                position.clone(),
                var_int(2),
                long((i64::from(state) << 12) | local),
                long(local),
            ]
            .concat(),
            clientbound_v776::play_clientbound::SECTION_BLOCKS_UPDATE,
            [
                position.clone(),
                var_int(2),
                long((i64::from(mapped_state) << 12) | local),
                long(local),
            ]
            .concat(),
        ),
        (
            clientbound_v777::play_clientbound::BLOCK_EVENT,
            [position.clone(), vec![1, 2], var_int(emerald_block.0)].concat(),
            clientbound_v776::play_clientbound::BLOCK_EVENT,
            [position.clone(), vec![1, 2], var_int(emerald_block.1)].concat(),
        ),
        (
            clientbound_v777::play_clientbound::SOUND,
            [holder(777), vec![9; 4]].concat(),
            clientbound_v776::play_clientbound::SOUND,
            [holder(776), vec![9; 4]].concat(),
        ),
        (
            clientbound_v777::play_clientbound::SOUND_ENTITY,
            [holder(777), vec![9; 4]].concat(),
            clientbound_v776::play_clientbound::SOUND_ENTITY,
            [holder(776), vec![9; 4]].concat(),
        ),
    ];
    for (source, body, target, want) in table {
        let (records, dropped) = run(source, &body);
        assert_eq!(records, vec![(target, want)], "packet {source}");
        assert_eq!(dropped.dropped, 0);
    }
}

#[test]
fn the_stacks_of_each_item_carrier_take_the_26_2_item() {
    let (item, mapped) = NETHERITE_INGOT;
    let stack = |item| [var_int(1), var_int(item), var_int(0), var_int(0)].concat();
    let table = [
        (
            clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
            clientbound_v776::play_clientbound::SET_CURSOR_ITEM,
            vec![],
            vec![],
        ),
        (
            clientbound_v777::play_clientbound::SET_PLAYER_INVENTORY,
            clientbound_v776::play_clientbound::SET_PLAYER_INVENTORY,
            var_int(3),
            vec![],
        ),
        (
            clientbound_v777::play_clientbound::SET_EQUIPMENT,
            clientbound_v776::play_clientbound::SET_EQUIPMENT,
            [var_int(5), vec![0]].concat(),
            vec![],
        ),
        (
            clientbound_v777::play_clientbound::CONTAINER_SET_SLOT,
            clientbound_v776::play_clientbound::CONTAINER_SET_SLOT,
            [var_int(1), var_int(2), vec![0, 4]].concat(),
            vec![],
        ),
        (
            clientbound_v777::play_clientbound::CONTAINER_SET_CONTENT,
            clientbound_v776::play_clientbound::CONTAINER_SET_CONTENT,
            [var_int(1), var_int(2), var_int(1)].concat(),
            var_int(0),
        ),
    ];
    for (source, target, head, tail) in table {
        let framed = |item| [head.clone(), stack(item), tail.clone()].concat();
        let (records, dropped) = run(source, &framed(item));
        assert_eq!(records, vec![(target, framed(mapped))], "packet {source}");
        assert_eq!(dropped.dropped, 0);
    }
}

#[test]
fn packets_without_a_26_2_layout_are_counted_drops() {
    let play = [
        clientbound_v777::play_clientbound::ADD_TRANSIENT_BLOCK,
        clientbound_v777::play_clientbound::POST_EFFECTS,
        clientbound_v777::play_clientbound::DEBUG_BLOCK_VALUE,
        clientbound_v777::play_clientbound::DEBUG_CHUNK_VALUE,
        clientbound_v777::play_clientbound::DEBUG_ENTITY_VALUE,
        clientbound_v777::play_clientbound::DEBUG_EVENT,
    ];
    for source in play {
        let (records, dropped) = run(source, &[1, 2, 3]);
        assert!(records.is_empty(), "packet {source}");
        assert_eq!(dropped.dropped, 1, "packet {source}");
    }
    let (records, dropped) = run_in(
        Phase::Configuration,
        clientbound_v777::configuration_clientbound::POST_EFFECTS,
        &[0],
    );
    assert!(records.is_empty());
    assert_eq!(dropped.dropped, 1);
}

#[test]
fn a_stepped_position_sync_keeps_its_last_position_and_an_empty_one_is_dropped() {
    let position = |fill: u8| vec![fill; 24];
    let tail = vec![7; 9];
    let stepped = [
        var_int(9),
        var_int(1),
        var_int(2),
        position(1),
        var_int(3),
        position(2),
        var_int(4),
        tail.clone(),
    ]
    .concat();
    let (records, dropped) = run(
        clientbound_v777::play_clientbound::ENTITY_POSITION_SYNC,
        &stepped,
    );
    let want = [var_int(9), position(2), position(0), tail.clone()].concat();
    assert_eq!(
        records,
        vec![(
            clientbound_v776::play_clientbound::ENTITY_POSITION_SYNC,
            want
        )]
    );
    assert_eq!(dropped.dropped, 0);

    let empty = [var_int(9), var_int(1), var_int(0), tail].concat();
    let (records, dropped) = run(
        clientbound_v777::play_clientbound::ENTITY_POSITION_SYNC,
        &empty,
    );
    assert!(records.is_empty());
    assert_eq!(dropped.dropped, 1);
}

fn nbt(tag: &NbtTag) -> Vec<u8> {
    let mut out = Vec::new();
    tag.encode(&mut out).unwrap();
    out
}

fn literal(text: &str, children: &[(&str, NbtTag)]) -> NbtTag {
    let mut compound = NbtCompound::new();
    compound.put_string("text", text.to_string());
    for (name, child) in children {
        compound.put(name, child.clone());
    }
    NbtTag::Compound(compound)
}

fn hovered(action: &str, fields: &[(&str, NbtTag)]) -> NbtTag {
    let mut hover = NbtCompound::new();
    hover.put_string("action", action.to_string());
    for (name, field) in fields {
        hover.put(name, field.clone());
    }
    literal("x", &[("hover_event", NbtTag::Compound(hover))])
}

fn item(id: &str) -> NbtTag {
    hovered("show_item", &[("id", NbtTag::from(id))])
}

fn components(keys: &[&str]) -> NbtTag {
    let mut compound = NbtCompound::new();
    for key in keys {
        compound.put(key, NbtTag::Compound(NbtCompound::new()));
    }
    NbtTag::Compound(compound)
}

fn entity(id: &str, name: NbtTag) -> NbtTag {
    hovered(
        "show_entity",
        &[
            ("id", NbtTag::from(id)),
            ("uuid", NbtTag::IntArray(vec![1, 2, 3, 4])),
            ("name", name),
        ],
    )
}

fn boat(id: &str, keys: &[&str]) -> NbtTag {
    hovered(
        "show_item",
        &[("id", NbtTag::from(id)), ("components", components(keys))],
    )
}

fn nested(id: &str) -> NbtTag {
    literal(
        "minecraft:red_cushion",
        &[(
            "extra",
            NbtTag::List(vec![hovered("show_text", &[("value", item(id))])]),
        )],
    )
}

fn dialog(id: &str) -> NbtTag {
    let mut stack = NbtCompound::new();
    stack.put_string("id", id.to_string());
    let mut element = NbtCompound::new();
    element.put_string("type", "minecraft:item".to_string());
    element.put("item", NbtTag::Compound(stack));
    let mut dialog = NbtCompound::new();
    dialog.put_string("type", "minecraft:notice".to_string());
    dialog.put("title", item(id));
    dialog.put("body", NbtTag::List(vec![NbtTag::Compound(element)]));
    NbtTag::Compound(dialog)
}

fn clicked(id: &str) -> NbtTag {
    let mut click = NbtCompound::new();
    click.put_string("action", "show_dialog".to_string());
    click.put("dialog", dialog(id));
    literal("x", &[("click_event", NbtTag::Compound(click))])
}

fn chat(text: &NbtTag) -> Vec<u8> {
    [nbt(text), vec![0]].concat()
}

fn play(source: i32, target: i32) -> (Phase, i32, i32) {
    (Phase::Game, source, target)
}

type HoverRow = ((Phase, i32, i32), Vec<u8>, Vec<u8>, u64);

fn dialog_rows() -> [HoverRow; 6] {
    let system = play(
        clientbound_v777::play_clientbound::SYSTEM_CHAT,
        clientbound_v776::play_clientbound::SYSTEM_CHAT,
    );
    let shown = play(
        clientbound_v777::play_clientbound::SHOW_DIALOG,
        clientbound_v776::play_clientbound::SHOW_DIALOG,
    );
    let configured = (
        Phase::Configuration,
        clientbound_v777::configuration_clientbound::SHOW_DIALOG,
        clientbound_v776::configuration_clientbound::SHOW_DIALOG,
    );
    let disconnect = (
        Phase::Configuration,
        clientbound_v777::configuration_clientbound::DISCONNECT,
        clientbound_v776::configuration_clientbound::DISCONNECT,
    );
    [
        (
            system,
            chat(&boat(
                "minecraft:wheat_seeds",
                &[
                    "!minecraft:compostable",
                    "!minecraft:waxed",
                    "minecraft:rarity",
                ],
            )),
            chat(&boat("minecraft:wheat_seeds", &["minecraft:rarity"])),
            1,
        ),
        (
            system,
            chat(&boat("minecraft:stone", &["!minecraft:compostable"])),
            chat(&boat("minecraft:stone", &[])),
            0,
        ),
        (
            system,
            chat(&clicked("minecraft:red_cushion")),
            chat(&clicked("minecraft:red_carpet")),
            0,
        ),
        (
            shown,
            [var_int(0), nbt(&dialog("minecraft:red_cushion"))].concat(),
            [var_int(0), nbt(&dialog("minecraft:red_carpet"))].concat(),
            0,
        ),
        (
            configured,
            nbt(&dialog("minecraft:red_cushion")),
            nbt(&dialog("minecraft:red_carpet")),
            0,
        ),
        (
            disconnect,
            nbt(&item("minecraft:red_cushion")),
            nbt(&item("minecraft:red_carpet")),
            0,
        ),
    ]
}

fn named(text: &NbtTag) -> Vec<u8> {
    [
        var_int(4),
        vec![2],
        var_int(6),
        vec![1],
        nbt(text),
        vec![0xFF],
    ]
    .concat()
}

#[test]
fn a_hover_maps_its_item_and_entity_keys_by_field() {
    let stone = id(777, "minecraft:item", "minecraft:stone");
    let name = (
        i32::from(newer_id(DataComponentType::CustomName)),
        i32::from(older_id(DataComponentType::CustomName)),
    );
    let stack = |text: &NbtTag, component: i32| {
        let head = [var_int(1), var_int(stone), var_int(1), var_int(0)];
        [head.concat(), var_int(component), nbt(text)].concat()
    };
    let system = play(
        clientbound_v777::play_clientbound::SYSTEM_CHAT,
        clientbound_v776::play_clientbound::SYSTEM_CHAT,
    );
    let data = play(
        clientbound_v777::play_clientbound::SET_ENTITY_DATA,
        clientbound_v776::play_clientbound::SET_ENTITY_DATA,
    );
    let cursor = play(
        clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
        clientbound_v776::play_clientbound::SET_CURSOR_ITEM,
    );
    let table = [
        (
            system,
            chat(&item("minecraft:red_cushion")),
            chat(&item("minecraft:red_carpet")),
            0,
        ),
        (
            system,
            chat(&item("minecraft:shelf_mushroom")),
            chat(&item("minecraft:cocoa_beans")),
            0,
        ),
        (
            system,
            chat(&entity("minecraft:cushion", item("minecraft:red_cushion"))),
            chat(&entity(
                "minecraft:interaction",
                item("minecraft:red_carpet"),
            )),
            0,
        ),
        (
            system,
            chat(&boat(
                "minecraft:poplar_boat",
                &[
                    "minecraft:waxed",
                    "!minecraft:attack_animation",
                    "minecraft:rarity",
                ],
            )),
            chat(&boat(
                "minecraft:pale_oak_boat",
                &["!minecraft:swing_animation", "minecraft:rarity"],
            )),
            1,
        ),
        (
            system,
            chat(&nested("minecraft:red_cushion")),
            chat(&nested("minecraft:red_carpet")),
            0,
        ),
        (
            data,
            named(&item("minecraft:red_cushion")),
            named(&item("minecraft:red_carpet")),
            0,
        ),
        (
            cursor,
            stack(&item("minecraft:red_cushion"), name.0),
            stack(&item("minecraft:red_carpet"), name.1),
            0,
        ),
        (
            cursor,
            stack(&boat("minecraft:poplar_boat", &["minecraft:waxed"]), name.0),
            stack(&boat("minecraft:pale_oak_boat", &[]), name.1),
            1,
        ),
    ];
    for ((phase, source, target), body, expected, dropped) in table.into_iter().chain(dialog_rows())
    {
        let (records, counted) = run_in(phase, source, &body);
        assert_eq!(records, vec![(target, expected)], "{source}");
        assert_eq!(counted.degraded, dropped, "{source}");
    }
}

#[test]
fn a_hover_with_nothing_to_map_passes_through() {
    let system = play(
        clientbound_v777::play_clientbound::SYSTEM_CHAT,
        clientbound_v776::play_clientbound::SYSTEM_CHAT,
    );
    let kept = literal(
        "minecraft:red_cushion",
        &[("extra", NbtTag::List(vec![item("minecraft:stone")]))],
    );
    let (records, counted) = run_in(system.0, system.1, &chat(&kept));
    assert_eq!(
        records,
        vec![],
        "a hover with nothing to map passes through"
    );
    assert_eq!(counted.degraded, 0);
}

fn plain() -> Vec<u8> {
    nbt(&literal("t", &[]))
}

fn item_in(protocol: i32, key: &str) -> Vec<u8> {
    var_int(item_of(protocol, key))
}

fn menu(protocol: i32) -> Vec<u8> {
    var_int(id(protocol, "minecraft:menu", "minecraft:generic_9x1"))
}

fn lore(protocol: i32) -> Vec<u8> {
    let component = id(protocol, "minecraft:data_component_type", "minecraft:lore");
    let head = [
        var_int(1),
        item_in(protocol, "stone"),
        var_int(1),
        var_int(0),
    ];
    [head.concat(), var_int(component), var_int(1)].concat()
}

fn book(protocol: i32) -> Vec<u8> {
    let component = id(
        protocol,
        "minecraft:data_component_type",
        "minecraft:written_book_content",
    );
    let head = [
        var_int(1),
        item_in(protocol, "written_book"),
        var_int(1),
        var_int(0),
    ];
    let fields = [string("t"), vec![0], string("a"), var_int(0), var_int(1)];
    [head.concat(), var_int(component), fields.concat()].concat()
}

fn icon(protocol: i32) -> Vec<u8> {
    [
        item_in(protocol, "apple"),
        var_int(1),
        var_int(0),
        var_int(0),
        var_int(0),
    ]
    .concat()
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

type LayoutRow = (i32, i32, (Vec<u8>, Vec<u8>), (Vec<u8>, Vec<u8>));

fn list_and_inline_rows(signed: &[Vec<u8>]) -> [LayoutRow; 6] {
    let same = |bytes: Vec<u8>| (bytes.clone(), bytes);
    let entry = player_entry();
    let decoration = |protocol| {
        let kind = id(
            protocol,
            "minecraft:map_decoration_type",
            "minecraft:player_off_map",
        );
        [var_int(kind), vec![1, 2, 3]].concat()
    };
    let map = |protocol| {
        let decoration = decoration(protocol);
        let decorations = [var_int(2), decoration.clone(), vec![0], decoration, vec![1]];
        [var_int(5), vec![0, 0, 1], decorations.concat()].concat()
    };
    let inline_chat = [
        var_int(0),
        string("chat.type.text"),
        var_int(2),
        var_int(0),
        var_int(1),
        plain(),
        string("chat.type.text.narrate"),
        var_int(0),
    ];
    [
        (
            clientbound_v777::play_clientbound::PLAYER_INFO_UPDATE,
            clientbound_v776::play_clientbound::PLAYER_INFO_UPDATE,
            same(
                [
                    vec![0xFF],
                    var_int(2),
                    entry.clone(),
                    vec![0],
                    var_int(1),
                    vec![0],
                    entry,
                    vec![1],
                ]
                .concat(),
            ),
            same([var_int(1), vec![0]].concat()),
        ),
        (
            clientbound_v777::play_clientbound::COMMAND_SUGGESTIONS,
            clientbound_v776::play_clientbound::COMMAND_SUGGESTIONS,
            same(
                [
                    var_int(1),
                    var_int(2),
                    var_int(3),
                    var_int(2),
                    string("a"),
                    vec![0],
                    string("b"),
                    vec![1],
                ]
                .concat(),
            ),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::SERVER_LINKS,
            clientbound_v776::play_clientbound::SERVER_LINKS,
            same(
                [
                    var_int(2),
                    vec![1],
                    var_int(9),
                    string("https://a"),
                    vec![0],
                ]
                .concat(),
            ),
            same(string("https://b")),
        ),
        (
            clientbound_v777::play_clientbound::MAP_ITEM_DATA,
            clientbound_v776::play_clientbound::MAP_ITEM_DATA,
            (map(777), map(776)),
            same(vec![0]),
        ),
        (
            clientbound_v777::play_clientbound::DISGUISED_CHAT,
            clientbound_v776::play_clientbound::DISGUISED_CHAT,
            same([plain(), inline_chat.concat()].concat()),
            same([plain(), vec![0]].concat()),
        ),
        (
            clientbound_v777::play_clientbound::PLAYER_CHAT,
            clientbound_v776::play_clientbound::PLAYER_CHAT,
            same([&signed[..9], &inline_chat[..]].concat().concat()),
            same([plain(), vec![0]].concat()),
        ),
    ]
}

#[test]
fn each_status_and_score_text_maps_its_hover() {
    let pack = [
        vec![7; 16],
        string("https://p"),
        string("h"),
        vec![0],
        vec![1],
    ]
    .concat();
    let score = [string("b"), string("o"), var_int(300)].concat();
    let rows = [
        (
            play(
                clientbound_v777::play_clientbound::BOSS_EVENT,
                clientbound_v776::play_clientbound::BOSS_EVENT,
            ),
            [vec![7; 16], var_int(0)].concat(),
            [vec![0; 4], vec![6, 0, 0]].concat(),
        ),
        (
            play(
                clientbound_v777::play_clientbound::SET_OBJECTIVE,
                clientbound_v776::play_clientbound::SET_OBJECTIVE,
            ),
            [
                string("o"),
                vec![2],
                plain(),
                var_int(1),
                vec![1],
                var_int(1),
            ]
            .concat(),
            vec![],
        ),
        (
            play(
                clientbound_v777::play_clientbound::SET_SCORE,
                clientbound_v776::play_clientbound::SET_SCORE,
            ),
            [score.clone(), vec![1]].concat(),
            [vec![1], var_int(2), plain()].concat(),
        ),
        (
            play(
                clientbound_v777::play_clientbound::SET_SCORE,
                clientbound_v776::play_clientbound::SET_SCORE,
            ),
            [score, vec![0, 1], var_int(2)].concat(),
            vec![],
        ),
        (
            play(
                clientbound_v777::play_clientbound::SERVER_DATA,
                clientbound_v776::play_clientbound::SERVER_DATA,
            ),
            vec![],
            vec![0],
        ),
        (
            play(
                clientbound_v777::play_clientbound::TEST_INSTANCE_BLOCK_STATUS,
                clientbound_v776::play_clientbound::TEST_INSTANCE_BLOCK_STATUS,
            ),
            vec![],
            [vec![1], var_int(300), var_int(-1), var_int(5)].concat(),
        ),
        (
            play(
                clientbound_v777::play_clientbound::RESOURCE_PACK_PUSH,
                clientbound_v776::play_clientbound::RESOURCE_PACK_PUSH,
            ),
            pack.clone(),
            vec![],
        ),
        (
            (
                Phase::Configuration,
                clientbound_v777::configuration_clientbound::RESOURCE_PACK_PUSH,
                clientbound_v776::configuration_clientbound::RESOURCE_PACK_PUSH,
            ),
            pack,
            vec![],
        ),
    ];
    let (old, new) = (
        nbt(&item("minecraft:red_cushion")),
        nbt(&item("minecraft:red_carpet")),
    );
    for ((phase, source, target), before, after) in rows {
        let (records, counters) = run_in(phase, source, &[&before[..], &old, &after].concat());
        let expected = [&before[..], &new, &after].concat();
        assert_eq!(records, vec![(target, expected)], "{source}");
        assert_eq!(counters, Counters::default(), "{source}");
    }
}

#[test]
fn the_last_text_of_each_layout_maps_its_hover() {
    let same = |bytes: Vec<u8>| (bytes.clone(), bytes);
    let position = [1.5f32.to_be_bytes(), 2.5f32.to_be_bytes()].concat();
    let tail = [var_int(1), var_int(1), string("c"), vec![0]].concat();
    let advancement_after = (
        [
            icon(777),
            vec![0; 4],
            tail.clone(),
            position.clone(),
            vec![0; 3],
        ]
        .concat(),
        [icon(776), vec![0; 4], position, tail, vec![0; 3]].concat(),
    );
    let signed = [
        var_int(3),
        vec![1; 16],
        var_int(0),
        vec![0],
        string("hi"),
        vec![0; 16],
        var_int(0),
        vec![0],
        var_int(0),
        var_int(1),
    ];
    let packets = [
        (
            clientbound_v777::play_clientbound::SET_PLAYER_TEAM,
            clientbound_v776::play_clientbound::SET_PLAYER_TEAM,
            same([string("t"), vec![0], plain(), plain()].concat()),
            same([var_int(0), var_int(0), vec![0], vec![0], var_int(0)].concat()),
        ),
        (
            clientbound_v777::play_clientbound::DISGUISED_CHAT,
            clientbound_v776::play_clientbound::DISGUISED_CHAT,
            same([plain(), var_int(1), plain(), vec![1]].concat()),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::PLAYER_CHAT,
            clientbound_v776::play_clientbound::PLAYER_CHAT,
            same(signed.concat()),
            same(vec![0]),
        ),
        (
            clientbound_v777::play_clientbound::TAB_LIST,
            clientbound_v776::play_clientbound::TAB_LIST,
            same(plain()),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::PLAYER_COMBAT_KILL,
            clientbound_v776::play_clientbound::PLAYER_COMBAT_KILL,
            same(var_int(5)),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::OPEN_SCREEN,
            clientbound_v776::play_clientbound::OPEN_SCREEN,
            (
                [var_int(3), menu(777)].concat(),
                [var_int(3), menu(776)].concat(),
            ),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::UPDATE_ADVANCEMENTS,
            clientbound_v776::play_clientbound::UPDATE_ADVANCEMENTS,
            same([vec![0], var_int(1), string("a:b"), vec![0, 1], plain()].concat()),
            advancement_after,
        ),
        (
            clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
            clientbound_v776::play_clientbound::SET_CURSOR_ITEM,
            (lore(777), lore(776)),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
            clientbound_v776::play_clientbound::SET_CURSOR_ITEM,
            (book(777), book(776)),
            same(vec![0, 0]),
        ),
    ];
    let (old, new) = (
        nbt(&item("minecraft:red_cushion")),
        nbt(&item("minecraft:red_carpet")),
    );
    for (source, target, before, after) in packets.into_iter().chain(list_and_inline_rows(&signed))
    {
        let body = [before.0, old.clone(), after.0].concat();
        let (records, dropped) = run(source, &body);
        let expected = [before.1, new.clone(), after.1].concat();
        assert_eq!(records, vec![(target, expected)], "{source}");
        assert_eq!(dropped.dropped, 0, "{source}");
    }
}

fn held_boat(id: &str, components: &[(&str, NbtTag)]) -> NbtTag {
    let mut keyed = NbtCompound::new();
    for (key, value) in components {
        keyed.put(key, value.clone());
    }
    let mut stack = NbtCompound::new();
    stack.put_string("id", id.to_string());
    stack.put_int("count", 1);
    stack.put("components", NbtTag::Compound(keyed));
    NbtTag::Compound(stack)
}

#[test]
fn a_stack_in_block_entity_or_entity_nbt_loses_its_26_3_component_keys() {
    let rare = || NbtTag::from("rare");
    let empty = || NbtTag::Compound(NbtCompound::new());
    let source = held_boat(
        "minecraft:poplar_boat",
        &[
            ("minecraft:waxed", empty()),
            ("!minecraft:attack_animation", empty()),
            ("minecraft:rarity", rare()),
        ],
    );
    let target = held_boat(
        "minecraft:pale_oak_boat",
        &[
            ("!minecraft:swing_animation", empty()),
            ("minecraft:rarity", rare()),
        ],
    );
    let chest = |stack: &NbtTag| {
        let mut compound = NbtCompound::new();
        compound.put("Items", NbtTag::List(vec![stack.clone()]));
        compound
    };
    let stand = |stack: &NbtTag| {
        let mut equipment = NbtCompound::new();
        equipment.put("mainhand", stack.clone());
        let mut compound = NbtCompound::new();
        compound.put("equipment", NbtTag::Compound(equipment));
        compound
    };
    let typed = |registry: &str, key: &str, data: NbtCompound| {
        [
            var_int(id(777, registry, key)),
            nbt(&NbtTag::Compound(data)),
        ]
        .concat()
    };
    let cursor = |kind: &str, value: Vec<u8>| {
        let head = [
            var_int(1),
            var_int(item_of(777, "stone")),
            var_int(1),
            var_int(0),
        ];
        [head.concat(), var_int(component_of(777, kind)), value].concat()
    };
    let table = [
        (
            clientbound_v777::play_clientbound::BLOCK_ENTITY_DATA,
            [
                vec![0; 8],
                var_int(7),
                nbt(&NbtTag::Compound(chest(&source))),
            ]
            .concat(),
            chest(&target),
        ),
        (
            clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            entity_chunk(&chest(&source)),
            chest(&target),
        ),
        (
            clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
            cursor(
                "block_entity_data",
                typed(
                    "minecraft:block_entity_type",
                    "minecraft:chest",
                    chest(&source),
                ),
            ),
            chest(&target),
        ),
        (
            clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
            cursor(
                "entity_data",
                typed(
                    "minecraft:entity_type",
                    "minecraft:armor_stand",
                    stand(&source),
                ),
            ),
            stand(&target),
        ),
    ];
    for (packet, body, want) in table {
        let (records, dropped) = run(packet, &body);
        let [(_, translated)] = records.as_slice() else {
            panic!("one record for {packet}");
        };
        let want = nbt(&NbtTag::Compound(want));
        assert!(
            translated.windows(want.len()).any(|window| window == want),
            "packet {packet}"
        );
        assert_eq!(dropped.degraded, 1, "packet {packet}");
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
        "minecraft:red_cushion",
        "minecraft:cushion",
        r#""minecraft:waxed":{},"minecraft:rarity":"rare""#,
    );
    let escaped = source.replace("hover_event", r"hover\u005fevent");
    let expected = json_text(
        "minecraft:red_carpet",
        "minecraft:interaction",
        r#""minecraft:rarity":"rare""#,
    );
    let table = [
        (source, Some(expected.clone()), 1),
        (escaped, Some(expected), 1),
        (r#""hover_event""#.to_string(), None, 0),
        (r#"["a",{"text":"b"}]"#.to_string(), None, 0),
    ];
    for (source, expected, degraded) in table {
        let (records, dropped) = run_in(
            Phase::Login,
            clientbound_v777::login_clientbound::LOGIN_DISCONNECT,
            &string(&source),
        );
        let translated = records
            .iter()
            .map(|(id, body)| {
                let mut json = body.as_slice();
                VarInt::decode(&mut json).unwrap();
                (*id, String::from_utf8(json.to_vec()).unwrap())
            })
            .collect::<Vec<_>>();
        let expected = expected
            .map(|json| (clientbound_v776::login_clientbound::LOGIN_DISCONNECT, json))
            .into_iter()
            .collect::<Vec<_>>();
        assert_eq!(translated, expected, "{source}");
        assert_eq!(dropped.degraded, degraded, "{source}");
    }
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

fn commands_after_sync(synced: Option<&'static str>, input: &[u8]) -> Vec<Record> {
    let hop = HopContext::new(schema(777), schema(776)).unwrap();
    let mut state = SessionState::new(Settings::default(), schema(777), schema(776)).unwrap();
    if let Some(synced) = synced {
        let mut body = Vec::new();
        ClientboundRegistryData {
            registry: ResourceLocation::new_static(synced).unwrap(),
            entries: vec![],
        }
        .encode(&mut body)
        .unwrap();
        run_on(
            &hop,
            &mut state,
            Phase::Configuration,
            clientbound_v777::configuration_clientbound::REGISTRY_DATA,
            &body,
        );
    }
    run_on(
        &hop,
        &mut state,
        Phase::Game,
        clientbound_v777::play_clientbound::COMMANDS,
        input,
    )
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
            "held: a static registry under its 26.2 name",
            None,
            "resource",
            Some("minecraft:worldgen/carver_type"),
            "resource",
            Some("minecraft:worldgen/carver"),
        ),
        (
            "in 26.2 and not held: a resource",
            None,
            "resource",
            structure,
            "resource_key",
            structure,
        ),
        (
            "in 26.2 and not held: a resource or tag",
            None,
            "resource_or_tag",
            structure,
            "resource_or_tag_key",
            structure,
        ),
        (
            "in 26.2 and not held: a selector",
            None,
            "resource_selector",
            structure,
            "resource_location",
            None,
        ),
        (
            "in 26.2 and not held: a key form stays",
            None,
            "resource_or_tag_key",
            structure,
            "resource_or_tag_key",
            structure,
        ),
        (
            "in 26.2 and not held: a renamed registry",
            None,
            "resource",
            Some("minecraft:worldgen/feature"),
            "resource_key",
            Some("minecraft:worldgen/configured_feature"),
        ),
        (
            "absent in 26.2: a registry that the hop does not send",
            None,
            "resource_or_tag",
            Some("minecraft:block_transformer"),
            "resource_location",
            None,
        ),
        (
            "absent in 26.2: a key form",
            None,
            "resource_key",
            Some("minecraft:worldgen/material_rule"),
            "resource_location",
            None,
        ),
    ];
    for (name, synced, source, registry, target, expected) in table {
        assert_eq!(
            commands_after_sync(synced, &argument_node(777, source, registry)),
            vec![(
                clientbound_v776::play_clientbound::COMMANDS,
                argument_node(776, target, expected)
            )],
            "{name}"
        );
    }
}
