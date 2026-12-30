use mcrs_minecraft_item::ItemValue;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack_wire::{WireItemCost, WireStack, WireTemplate};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::wire::WireId;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::advancement::{
    Advancement, AdvancementType, DisplayInfo, PositionedAdvancement,
};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundMerchantOffers, ClientboundRecipeBookAdd, ClientboundUpdateAdvancements,
    ClientboundUpdateRecipes,
};
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound as source;
use mcrs_minecraft_protocol_clientbound::recipe::{RecipeBookEntry, RecipeDisplay, SlotDisplay};
use mcrs_minecraft_protocol_clientbound::trade::MerchantOffer;
use mcrs_minecraft_protocol_translation_core::Settings;
use mcrs_minecraft_recipe::Ingredient;
use mcrs_minecraft_recipe_key::recipe_book_category_keys::RecipeBookCategory;
use mcrs_minecraft_registries::{Wire, WireSet};
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::driver::{Driver, Packet, id, string, var_int};

fn intentionally_empty() -> i32 {
    id(777, "sound_event", "intentionally_empty")
}

fn run(session: &mut Driver, id: i32, body: &[u8]) -> Vec<Packet> {
    session.down(id, body).unwrap()
}

pub(crate) fn spawn(entity: i32, kind: i32) -> Vec<u8> {
    [
        var_int(entity),
        vec![0; 16],
        var_int(kind),
        vec![0; 24],
        vec![0],
        vec![0; 3],
        var_int(0),
    ]
    .concat()
}

#[test]
fn login_writes_the_hashed_seed_and_no_debug() {
    let mut session = Driver::play(Settings::default().with_hashed_seed(-2));
    let head = [
        vec![0, 0, 0, 9, 0],
        var_int(1),
        string("minecraft:overworld"),
        var_int(20),
    ]
    .concat();
    let middle = [
        var_int(10),
        var_int(10),
        vec![0, 1, 0],
        var_int(0),
        string("minecraft:overworld"),
    ]
    .concat();
    let tail = [vec![0, 1, 0], var_int(0), var_int(63)].concat();
    let body = [head.clone(), middle.clone(), vec![1, 0xFF], tail.clone()].concat();
    let expected = [
        head,
        middle,
        (-2i64).to_be_bytes().to_vec(),
        vec![1, 0xFF, 0],
        tail,
    ]
    .concat();

    let records = run(&mut session, source::LOGIN, &body);

    assert_eq!(records, vec![(target::LOGIN, expected)]);
}

#[test]
fn explosion_fills_an_absent_particle_and_sound() {
    let mut session = Driver::player(7);
    let center = [
        [1.0f64, 2.0, 3.0].map(f64::to_be_bytes).concat(),
        4.0f32.to_be_bytes().to_vec(),
        5i32.to_be_bytes().to_vec(),
    ]
    .concat();
    let body = [center.clone(), vec![0, 0], var_int(0)].concat();
    let expected = [
        center,
        vec![0],
        var_int(id(777, "particle_type", "block")),
        var_int(0),
        var_int(intentionally_empty() + 1),
        var_int(0),
        vec![0],
    ]
    .concat();

    assert_eq!(
        run(&mut session, source::EXPLODE, &body),
        vec![(target::EXPLODE, expected)]
    );
}

#[test]
fn a_sound_maps_by_key_by_substitute_or_to_the_direct_form() {
    let tail = vec![3, 0, 0, 0, 1];
    let holder = |protocol, key| var_int(id(protocol, "sound_event", key) + 1);
    let cases = [
        (
            holder(778, "entity.generic.eat"),
            holder(777, "entity.generic.eat"),
        ),
        (
            holder(778, "block.ice.break"),
            holder(777, "block.glass.break"),
        ),
        (
            holder(778, "music_disc.flurry"),
            [vec![0], string("minecraft:music_disc.flurry"), vec![0]].concat(),
        ),
    ];
    for (packet, target_packet) in [
        (source::SOUND, target::SOUND),
        (source::SOUND_ENTITY, target::SOUND_ENTITY),
    ] {
        for (input, expected) in &cases {
            let mut session = Driver::player(7);
            let body = [input.clone(), tail.clone()].concat();

            let records = run(&mut session, packet, &body);

            assert_eq!(
                records,
                vec![(target_packet, [expected.clone(), tail.clone()].concat())]
            );
        }
    }
}

#[test]
fn add_entity_motion_of_the_player_becomes_a_knockback_explosion() {
    let mut session = Driver::player(7);
    let packed: u64 = 1 | 32766 << 3 | 16383 << 18;
    let motion = [
        vec![(packed & 0xFF) as u8, (packed >> 8 & 0xFF) as u8],
        ((packed >> 16) as u32).to_be_bytes().to_vec(),
    ]
    .concat();
    let expected = [
        [0.0f64, 10_000_000.0, 0.0].map(f64::to_be_bytes).concat(),
        vec![0; 8],
        vec![1],
        [1.0f64, 0.0, -1.0].map(f64::to_be_bytes).concat(),
        var_int(id(777, "particle_type", "block")),
        var_int(0),
        var_int(intentionally_empty() + 1),
        var_int(0),
        vec![0],
    ]
    .concat();

    let player = run(
        &mut session,
        source::ADD_ENTITY_MOTION,
        &[var_int(7), motion.clone()].concat(),
    );
    let other = run(
        &mut session,
        source::ADD_ENTITY_MOTION,
        &[var_int(8), motion].concat(),
    );

    assert_eq!(player, vec![(target::EXPLODE, expected)]);
    assert_eq!(other, vec![]);
    let counters = session.counters();
    assert_eq!((counters.emulated, counters.dropped), (1, 1));
}

#[test]
fn add_entity_of_a_frostbite_spawns_a_zombie() {
    let mut session = Driver::player(7);

    let records = run(
        &mut session,
        source::ADD_ENTITY,
        &spawn(1, id(778, "entity_type", "frostbite")),
    );

    assert_eq!(
        records,
        vec![(
            target::ADD_ENTITY,
            spawn(1, id(777, "entity_type", "zombie"))
        )]
    );
}

#[test]
fn zombie_entity_data_loses_index_19() {
    let family = [
        "zombie",
        "husk",
        "drowned",
        "zombified_piglin",
        "zombie_villager",
        "frostbite",
    ];
    let cases: [(&[u8], Option<&[u8]>); 2] = [
        (&[19, 8, 1, 0xFF], None),
        (&[20, 1, 5, 0xFF], Some(&[19, 1, 5, 0xFF])),
    ];
    for kind in family {
        for (entries, expected) in cases {
            let mut session = Driver::player(7);
            run(
                &mut session,
                source::ADD_ENTITY,
                &spawn(3, id(778, "entity_type", kind)),
            );
            let expected: Vec<_> = expected
                .map(|entries| {
                    (
                        target::SET_ENTITY_DATA,
                        [var_int(3), entries.to_vec()].concat(),
                    )
                })
                .into_iter()
                .collect();

            let records = run(
                &mut session,
                source::SET_ENTITY_DATA,
                &[var_int(3), entries.to_vec()].concat(),
            );

            assert_eq!(records, expected, "{kind} {entries:?}");
        }
    }
}

#[test]
fn jukebox_screen_and_its_container_packets_are_dropped() {
    let mut session = Driver::player(7);
    let open = [var_int(3), var_int(id(778, "menu", "jukebox")), vec![8, 0]].concat();

    let records = [
        run(&mut session, source::OPEN_SCREEN, &open),
        run(
            &mut session,
            source::CONTAINER_SET_DATA,
            &[var_int(3), vec![0, 0, 0, 0]].concat(),
        ),
        run(&mut session, source::CONTAINER_CLOSE, &var_int(3)),
    ];

    assert_eq!(records, [vec![], vec![], vec![]]);
    assert_eq!(session.counters().dropped, 3);
    let after_close = [var_int(3), vec![0, 0, 0, 0]].concat();
    assert_eq!(
        run(&mut session, source::CONTAINER_SET_DATA, &after_close),
        vec![(target::CONTAINER_SET_DATA, after_close)],
        "a closed jukebox window is forgotten"
    );
}

#[test]
fn debug_values_are_dropped() {
    let mut session = Driver::player(7);
    let ids = [
        source::DEBUG_BLOCK_VALUE,
        source::DEBUG_CHUNK_VALUE,
        source::DEBUG_ENTITY_VALUE,
        source::DEBUG_EVENT,
    ];
    for id in ids {
        assert_eq!(run(&mut session, id, &[1, 2, 3]), vec![], "packet {id}");
    }
    assert_eq!(session.counters().dropped, 4);
}

#[test]
fn a_transient_block_keeps_its_position_and_maps_its_state() {
    let mut session = Driver::player(7);
    let position = 0x0123_4567_89AB_CDEFi64.to_be_bytes().to_vec();
    let body = [position.clone(), var_int(BRITTLE_ICE_AGE_2_778)].concat();

    let records = run(&mut session, source::ADD_TRANSIENT_BLOCK, &body);

    assert_eq!(
        records,
        vec![(
            target::ADD_TRANSIENT_BLOCK,
            [position, var_int(ICE_777)].concat()
        )]
    );
    assert_eq!(session.counters().dropped, 0);
}

const BRITTLE_ICE_AGE_2_778: i32 = 17653;
const ICE_777: i32 = 8597;

fn doubles(values: [f64; 3]) -> Vec<u8> {
    values.map(f64::to_be_bytes).concat()
}

#[test]
fn position_sync_loses_the_head_yaw_and_the_start_flag_and_sends_rotate_head() {
    let angles = [10.0f32, 20.0].map(f32::to_be_bytes).concat();
    let steps = [
        doubles([1.5, 2.5, 3.5]),
        var_int(3),
        doubles([4.5, 5.5, 6.5]),
        var_int(4),
    ]
    .concat();
    let cases = [
        (
            [var_int(0), doubles([1.5, 2.5, 3.5])].concat(),
            [var_int(0), doubles([1.5, 2.5, 3.5])].concat(),
            90.0f32,
            64u8,
        ),
        (
            [var_int(1), var_int(2), steps.clone(), vec![1]].concat(),
            [var_int(1), var_int(2), steps.clone()].concat(),
            -90.0,
            192,
        ),
    ];
    for (path_778, path_777, head_yaw, packed) in cases {
        let mut session = Driver::player(7);
        let body = [
            var_int(300),
            path_778,
            angles.clone(),
            head_yaw.to_be_bytes().to_vec(),
            vec![1],
        ]
        .concat();
        let expected = [var_int(300), path_777, angles.clone(), vec![1]].concat();

        let records = run(&mut session, source::ENTITY_POSITION_SYNC, &body);

        assert_eq!(
            records,
            vec![
                (target::ENTITY_POSITION_SYNC, expected),
                (target::ROTATE_HEAD, [var_int(300), vec![packed]].concat()),
            ],
            "head yaw {head_yaw}"
        );
    }
}

#[test]
fn relative_moves_lose_the_start_flag_only_when_they_have_steps() {
    let steps = [
        var_int(3),
        vec![0, 1, 0, 2, 0, 3],
        var_int(4),
        vec![0, 4, 0, 5, 0, 6],
    ]
    .concat();
    let rotation = vec![64, 32];
    for (id, target_id, tail) in [
        (source::MOVE_ENTITY_POS, target::MOVE_ENTITY_POS, vec![]),
        (
            source::MOVE_ENTITY_POS_ROT,
            target::MOVE_ENTITY_POS_ROT,
            rotation.clone(),
        ),
    ] {
        let mut session = Driver::player(7);
        let stepped = [
            var_int(9),
            var_int(2 << 1 | 1),
            vec![1],
            steps.clone(),
            tail.clone(),
        ]
        .concat();
        let expected = [var_int(9), var_int(2 << 1 | 1), steps.clone(), tail.clone()].concat();

        let records = run(&mut session, id, &stepped);

        assert_eq!(records, vec![(target_id, expected)]);
        let linear = [var_int(9), var_int(1), vec![0, 1, 0, 2, 0, 3], tail].concat();
        assert_eq!(
            run(&mut session, id, &linear),
            vec![(target_id, linear)],
            "a move without steps keeps its body"
        );
    }
}

#[test]
fn transfer_keeps_the_host_and_the_port_and_drops_the_map() {
    let target_body = [string("example.org"), var_int(25565)].concat();
    let maps = [
        var_int(0),
        [var_int(1), string("key"), string("value")].concat(),
    ];
    for map in maps {
        let mut session = Driver::player(7);
        let body = [target_body.clone(), map].concat();

        let records = run(&mut session, source::TRANSFER, &body);

        assert_eq!(records, vec![(target::TRANSFER, target_body.clone())]);
    }
}

#[test]
fn mob_effect_packets_map_the_status_effect() {
    let packets = [
        (
            source::UPDATE_MOB_EFFECT,
            target::UPDATE_MOB_EFFECT,
            vec![2, 0, 100, 3],
        ),
        (source::REMOVE_MOB_EFFECT, target::REMOVE_MOB_EFFECT, vec![]),
    ];
    let effects = [("freezing", "slowness"), ("weakness", "weakness")];
    for (source_id, target_id, tail) in packets {
        for (from, to) in effects {
            let mut session = Driver::player(7);
            let body = [
                var_int(5),
                var_int(id(778, "mob_effect", from)),
                tail.clone(),
            ]
            .concat();
            let expected = [var_int(5), var_int(id(777, "mob_effect", to)), tail.clone()].concat();

            let records = run(&mut session, source_id, &body);

            assert_eq!(records, vec![(target_id, expected)], "{from}");
        }
    }
}

#[test]
fn respawn_writes_the_hashed_seed_and_no_debug() {
    for (seed, written) in [(Some(-2i64), -2i64), (None, 0)] {
        let selector = seed.map_or_else(Settings::default, |seed| {
            Settings::default().with_hashed_seed(seed)
        });
        let mut session = Driver::play(selector);
        let head = [var_int(5), string("minecraft:the_nether")].concat();
        let tail = [vec![0], var_int(0), var_int(63), vec![3]].concat();
        let body = [head.clone(), vec![1, 0xFF], tail.clone()].concat();
        let expected = [head, written.to_be_bytes().to_vec(), vec![1, 0xFF, 0], tail].concat();

        let records = run(&mut session, source::RESPAWN, &body);

        assert_eq!(records, vec![(target::RESPAWN, expected)], "{seed:?}");
    }
}

#[test]
fn level_particles_map_the_particle_and_its_options() {
    let block = id(778, "particle_type", "block");
    let cases = [
        (
            var_int(id(778, "particle_type", "freezing")),
            var_int(id(777, "particle_type", "snowflake")),
        ),
        (
            [var_int(block), var_int(BRITTLE_ICE_AGE_2_778)].concat(),
            [var_int(block), var_int(ICE_777)].concat(),
        ),
        (
            [
                var_int(id(778, "particle_type", "bubble_column_up")),
                1.5f32.to_be_bytes().to_vec(),
            ]
            .concat(),
            var_int(id(777, "particle_type", "bubble_column_up")),
        ),
        (
            [
                var_int(id(778, "particle_type", "item")),
                stack(778, "ice_ball", 1),
            ]
            .concat(),
            [
                var_int(id(777, "particle_type", "item")),
                stack(777, "snowball", 1),
            ]
            .concat(),
        ),
    ];
    let tail = vec![1, 0, 9, 8, 7];
    for (particle, expected) in cases {
        let mut session = Driver::player(7);
        let body = [particle, tail.clone()].concat();

        let records = run(&mut session, source::LEVEL_PARTICLES, &body);

        assert_eq!(
            records,
            vec![(target::LEVEL_PARTICLES, [expected, tail.clone()].concat())]
        );
    }
}

fn stack(protocol: i32, key: &str, count: i32) -> Vec<u8> {
    [
        var_int(count),
        var_int(id(protocol, "item", key)),
        vec![0, 0],
    ]
    .concat()
}

fn stacked_packets(protocol: i32) -> [(i32, i32, Vec<u8>); 5] {
    let apple = stack(protocol, "apple", 2);
    let ice_ball = if protocol == 778 {
        "ice_ball"
    } else {
        "snowball"
    };
    let other = stack(protocol, ice_ball, 1);
    [
        (
            source::SET_EQUIPMENT,
            target::SET_EQUIPMENT,
            [
                var_int(6),
                vec![0x80],
                apple.clone(),
                vec![5],
                other.clone(),
            ]
            .concat(),
        ),
        (
            source::CONTAINER_SET_CONTENT,
            target::CONTAINER_SET_CONTENT,
            [
                var_int(4),
                var_int(9),
                var_int(3),
                apple.clone(),
                vec![0],
                other.clone(),
                apple.clone(),
            ]
            .concat(),
        ),
        (
            source::CONTAINER_SET_SLOT,
            target::CONTAINER_SET_SLOT,
            [var_int(4), var_int(9), vec![0, 5], other.clone()].concat(),
        ),
        (
            source::SET_PLAYER_INVENTORY,
            target::SET_PLAYER_INVENTORY,
            [var_int(12), apple].concat(),
        ),
        (source::SET_CURSOR_ITEM, target::SET_CURSOR_ITEM, other),
    ]
}

#[test]
fn item_stacks_of_every_carrier_packet_take_the_777_item_ids() {
    let sources = stacked_packets(778);
    let targets = stacked_packets(777);
    for ((source_id, _, body), (_, target_id, expected)) in sources.into_iter().zip(targets) {
        let mut session = Driver::player(7);

        let records = run(&mut session, source_id, &body);

        assert_eq!(records, vec![(target_id, expected)], "packet {source_id}");
    }
}

#[test]
fn remove_entities_forgets_the_entity_type_but_not_the_player() {
    let mut session = Driver::player(7);
    for entity in [3, 4] {
        run(
            &mut session,
            source::ADD_ENTITY,
            &spawn(entity, id(778, "entity_type", "zombie")),
        );
    }
    let remove = [var_int(3), var_int(3), var_int(99), var_int(7)].concat();
    assert_eq!(
        run(&mut session, source::REMOVE_ENTITIES, &remove),
        vec![(target::REMOVE_ENTITIES, remove.clone())],
        "removing entities rewrites nothing"
    );
    let dropped = session.counters().dropped;
    let data = |entity| [var_int(entity), vec![20, 1, 5, 0xFF]].concat();

    let removed = run(&mut session, source::SET_ENTITY_DATA, &data(3));
    let kept = run(&mut session, source::SET_ENTITY_DATA, &data(4));
    let player = run(&mut session, source::SET_ENTITY_DATA, &data(7));
    let untyped = [var_int(99), vec![5, 1, 5, 0xFF]].concat();
    let below_19 = run(&mut session, source::SET_ENTITY_DATA, &untyped);

    assert_eq!(removed, vec![]);
    assert_eq!(session.counters().dropped, dropped + 1);
    assert_eq!(
        kept,
        vec![(
            target::SET_ENTITY_DATA,
            [var_int(4), vec![19, 1, 5, 0xFF]].concat()
        )]
    );
    assert_eq!(player, vec![(target::SET_ENTITY_DATA, data(7))]);
    assert_eq!(below_19, vec![(target::SET_ENTITY_DATA, untyped)]);
}

fn encoded(value: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

fn item(protocol: i32, key: &str) -> WireId<Item> {
    WireId::new(u16::try_from(id(protocol, "item", key)).unwrap())
}

fn location(path: &str) -> ResourceLocationBuf {
    ResourceLocationBuf::new("minecraft", path).unwrap()
}

fn template(item: i32, count: i32) -> ItemValue<Wire> {
    let bytes = [var_int(item), var_int(count), vec![0, 0]].concat();
    ItemValue(WireTemplate::decode(&mut &bytes[..]).unwrap())
}

fn merchant_offers() -> Vec<u8> {
    let emerald = id(778, "item", "emerald");
    let cost = |item: i32, count: i32, components: &[i32]| {
        let bytes = [var_int(item), var_int(count)]
            .into_iter()
            .chain(components.iter().map(|value| var_int(*value)))
            .collect::<Vec<_>>()
            .concat();
        WireItemCost::decode(&mut &bytes[..]).unwrap()
    };
    let result = [var_int(5), var_int(emerald), vec![0, 0]].concat();
    let map_id = id(778, "data_component_type", "map_id");
    encoded(&ClientboundMerchantOffers {
        container_id: VarInt(3),
        offers: vec![MerchantOffer {
            cost_a: cost(id(778, "item", "ice_ball"), 3, &[1, map_id, 7]),
            result: WireStack::decode(&mut &result[..]).unwrap(),
            cost_b: Some(cost(emerald, 2, &[0])),
            uses: 1,
            max_uses: 4,
            xp: 2,
            special_price_diff: 0,
            price_multiplier: 0.05,
            demand: 0,
        }],
        villager_level: VarInt(2),
        villager_xp: VarInt(10),
        show_progress: true,
        can_restock: false,
    })
}

fn merchant_offers_777() -> Vec<u8> {
    let emerald = var_int(id(777, "item", "emerald"));
    [
        var_int(3),
        var_int(1),
        var_int(id(777, "item", "snowball")),
        var_int(3),
        var_int(1),
        var_int(id(777, "data_component_type", "map_id")),
        var_int(7),
        var_int(5),
        emerald.clone(),
        vec![0, 0, 1],
        emerald,
        var_int(2),
        var_int(0),
        vec![0],
        [1i32, 4, 2, 0].map(i32::to_be_bytes).concat(),
        0.05f32.to_be_bytes().to_vec(),
        0i32.to_be_bytes().to_vec(),
        var_int(2),
        var_int(10),
        vec![1, 0],
    ]
    .concat()
}

fn recipe_book_add(protocol: i32, ice_ball: &str, egg: &str) -> Vec<u8> {
    encoded(&ClientboundRecipeBookAdd {
        entries: vec![RecipeBookEntry {
            id: VarInt(4),
            display: RecipeDisplay::Stonecutter {
                input: SlotDisplay::Composite {
                    contents: vec![
                        SlotDisplay::Item {
                            item: item(protocol, ice_ball),
                        },
                        SlotDisplay::Tag {
                            tag: WireSet::List(Box::new([item(protocol, egg)])),
                        },
                    ],
                },
                result: SlotDisplay::ItemStack {
                    item: template(id(protocol, "item", "emerald"), 2),
                },
                crafting_station: SlotDisplay::Empty,
            },
            group: None,
            category: RecipeBookCategory::Stonecutter,
            crafting_requirements: Some(vec![Ingredient(WireSet::List(Box::new([item(
                protocol, ice_ball,
            )])))]),
            flags: 0,
        }],
        replace: true,
    })
}

fn update_recipes(protocol: i32, ice_ball: &str) -> Vec<u8> {
    encoded(&ClientboundUpdateRecipes {
        item_sets: vec![(
            location("furnace_input"),
            vec![item(protocol, ice_ball), item(protocol, "emerald")],
        )],
        stonecutter_recipes: vec![],
    })
}

fn place_ghost_recipe(protocol: i32, input: SlotDisplay<Wire>) -> Vec<u8> {
    let result = SlotDisplay::Item {
        item: item(protocol, "emerald"),
    };
    let display = RecipeDisplay::Stonecutter {
        input,
        result,
        crafting_station: SlotDisplay::Empty,
    };
    [var_int(3), encoded(&display)].concat()
}

fn update_advancements(protocol: i32, egg: &str) -> Vec<u8> {
    encoded(&ClientboundUpdateAdvancements {
        reset: false,
        added: vec![PositionedAdvancement {
            id: location("a"),
            advancement: Advancement {
                parent: Some(location("b")),
                display: Some(DisplayInfo {
                    icon: template(id(protocol, "item", egg), 1),
                    title: "t".into(),
                    description: "d".into(),
                    background: Some(location("c")),
                    frame: AdvancementType::Goal,
                    show_toast: true,
                    announce_to_chat: false,
                    hidden: false,
                }),
                requirements: vec![vec!["r".into()]],
                sends_telemetry_event: true,
            },
            x: 1.0,
            y: 2.0,
        }],
        removed: vec![location("e")],
        progress: vec![],
        show_advancements: true,
    })
}

#[test]
fn item_templates_take_the_777_ids_and_substitutes() {
    let cases = [
        (
            source::MERCHANT_OFFERS,
            merchant_offers(),
            (target::MERCHANT_OFFERS, merchant_offers_777()),
            0,
        ),
        (
            source::RECIPE_BOOK_ADD,
            recipe_book_add(778, "ice_ball", "frostbite_spawn_egg"),
            (
                target::RECIPE_BOOK_ADD,
                recipe_book_add(777, "snowball", "zombie_spawn_egg"),
            ),
            0,
        ),
        (
            source::UPDATE_RECIPES,
            update_recipes(778, "ice_ball"),
            (target::UPDATE_RECIPES, update_recipes(777, "snowball")),
            0,
        ),
        (
            source::UPDATE_ADVANCEMENTS,
            update_advancements(778, "frostbite_spawn_egg"),
            (
                target::UPDATE_ADVANCEMENTS,
                update_advancements(777, "zombie_spawn_egg"),
            ),
            0,
        ),
        (
            source::PLACE_GHOST_RECIPE,
            place_ghost_recipe(
                778,
                SlotDisplay::OnlyWithComponent {
                    contents: Box::new(SlotDisplay::Item {
                        item: item(778, "ice_ball"),
                    }),
                    component: DataComponentType::DispenseBehavior,
                },
            ),
            (
                target::PLACE_GHOST_RECIPE,
                place_ghost_recipe(
                    777,
                    SlotDisplay::Item {
                        item: item(777, "snowball"),
                    },
                ),
            ),
            1,
        ),
    ];
    for (id, body, expected, dropped) in cases {
        let mut session = Driver::player(7);

        let records = run(&mut session, id, &body);

        assert_eq!(records, vec![expected], "{id}");
        assert_eq!(session.counters().degraded, dropped, "{id}");
    }
}

#[test]
fn award_stats_map_the_value_by_its_stat_type_and_drop_source_only_values() {
    let stat = |protocol, stat_type, registry, key, amount| {
        [
            var_int(id(778, "stat_type", stat_type)),
            var_int(id(protocol, registry, key)),
            var_int(amount),
        ]
        .concat()
    };
    let mined = |protocol| stat(protocol, "mined", "block", "chest", 1);
    let killed = |protocol| stat(protocol, "killed", "entity_type", "zombie", 2);
    let custom = stat(778, "custom", "custom_stat", "jump", 3);
    let body = [
        var_int(4),
        mined(778),
        stat(778, "used", "item", "ice_ball", 4),
        killed(778),
        custom.clone(),
    ]
    .concat();
    let mut session = Driver::player(7);

    let records = run(&mut session, source::AWARD_STATS, &body);

    let expected = [var_int(3), mined(777), killed(777), custom].concat();
    assert_eq!(records, vec![(target::AWARD_STATS, expected)]);
    assert_eq!(session.counters().degraded, 1);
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

fn entity(id: &str) -> NbtTag {
    hovered(
        "show_entity",
        &[
            ("id", NbtTag::from(id)),
            ("uuid", NbtTag::IntArray(vec![1, 2, 3, 4])),
        ],
    )
}

fn named(text: &NbtTag) -> Vec<u8> {
    [
        var_int(7),
        vec![2],
        var_int(6),
        vec![1],
        nbt(text),
        vec![0xFF],
    ]
    .concat()
}

fn screen(protocol: i32, text: &NbtTag) -> Vec<u8> {
    let menu = id(protocol, "menu", "generic_9x1");
    [var_int(3), var_int(menu), nbt(text)].concat()
}

pub(crate) fn named_stack(protocol: i32, text: &NbtTag) -> Vec<u8> {
    let item = id(protocol, "item", "stone");
    let name = id(protocol, "data_component_type", "custom_name");
    let head = [var_int(1), var_int(item), var_int(1), var_int(0)];
    [head.concat(), var_int(name), nbt(text)].concat()
}

fn book_stack(protocol: i32, page: &NbtTag) -> Vec<u8> {
    let item = id(protocol, "item", "written_book");
    let book = id(protocol, "data_component_type", "written_book_content");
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

fn team(suffix: &NbtTag) -> Vec<u8> {
    let plain = nbt(&NbtTag::from("t"));
    let rules = [var_int(0), var_int(0), vec![0], vec![0], var_int(0)];
    [
        string("t"),
        vec![0],
        plain.clone(),
        plain,
        nbt(suffix),
        rules.concat(),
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

pub(crate) fn show_item(id: &str, components: &[&str]) -> NbtTag {
    let mut compound = NbtCompound::new();
    for key in components {
        let value = if *key == "minecraft:rarity" {
            NbtTag::from("rare")
        } else {
            NbtTag::Compound(NbtCompound::new())
        };
        compound.put(key, value);
    }
    shown_item(id, compound)
}

fn shown_item(id: &str, components: NbtCompound) -> NbtTag {
    hovered(
        "show_item",
        &[
            ("id", NbtTag::from(id)),
            ("components", NbtTag::Compound(components)),
        ],
    )
}

fn chat(text: &NbtTag) -> Vec<u8> {
    [nbt(text), vec![0]].concat()
}

fn game() -> Driver {
    Driver::player(7)
}

fn configured() -> Driver {
    Driver::configuration(Settings::default())
}

type LayoutRow = (fn() -> Driver, i32, i32, (Vec<u8>, Vec<u8>));

type HoverRow = (fn() -> Driver, i32, Vec<u8>, Packet, u64);

fn layout_rows() -> [LayoutRow; 7] {
    let around = |before: &[Vec<u8>], name: &str, after: &[Vec<u8>]| {
        [before.concat(), nbt(&entity(name)), after.concat()].concat()
    };
    let both = |before: &[Vec<u8>], after: &[Vec<u8>]| {
        (
            around(before, "minecraft:frostbite", after),
            around(before, "minecraft:zombie", after),
        )
    };
    let entry = player_entry();
    let decoration = [
        var_int(id(778, "map_decoration_type", "player_off_map")),
        vec![1, 2, 3],
    ]
    .concat();
    let inline_chat = [
        var_int(0),
        string("chat.type.text"),
        var_int(2),
        var_int(0),
        var_int(1),
        nbt(&NbtTag::from("t")),
        string("chat.type.text.narrate"),
        var_int(0),
    ]
    .concat();
    [
        (
            game,
            source::PLAYER_INFO_UPDATE,
            target::PLAYER_INFO_UPDATE,
            both(
                &[vec![0xFF, 2], entry.clone(), vec![0, 1, 0], entry, vec![1]],
                &[var_int(1), vec![0]],
            ),
        ),
        (
            game,
            source::COMMAND_SUGGESTIONS,
            target::COMMAND_SUGGESTIONS,
            both(
                &[vec![1, 2, 3, 2], string("a"), vec![0], string("b"), vec![1]],
                &[],
            ),
        ),
        (
            game,
            source::SERVER_LINKS,
            target::SERVER_LINKS,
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
            game,
            source::MAP_ITEM_DATA,
            target::MAP_ITEM_DATA,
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
            game,
            source::DISGUISED_CHAT,
            target::DISGUISED_CHAT,
            both(
                &[nbt(&NbtTag::from("t")), inline_chat],
                &[nbt(&NbtTag::from("t")), vec![0]],
            ),
        ),
        (
            configured,
            clientbound_v778::configuration_clientbound::DISCONNECT,
            clientbound_v777::configuration_clientbound::DISCONNECT,
            both(&[], &[]),
        ),
        (
            configured,
            clientbound_v778::configuration_clientbound::SERVER_LINKS,
            clientbound_v777::configuration_clientbound::SERVER_LINKS,
            both(&[var_int(1), vec![0]], &[string("https://b")]),
        ),
    ]
}

fn status_rows() -> [LayoutRow; 8] {
    let both = |before: &[Vec<u8>], after: &[Vec<u8>]| {
        let around = |name: &str| [before.concat(), nbt(&entity(name)), after.concat()].concat();
        (around("minecraft:frostbite"), around("minecraft:zombie"))
    };
    let pack = [
        vec![7; 16],
        string("https://p"),
        string("h"),
        vec![0],
        vec![1],
    ]
    .concat();
    let score = [string("b"), string("o"), var_int(300)].concat();
    let plain = nbt(&NbtTag::from("t"));
    [
        (
            configured,
            clientbound_v778::configuration_clientbound::RESOURCE_PACK_PUSH,
            clientbound_v777::configuration_clientbound::RESOURCE_PACK_PUSH,
            both(std::slice::from_ref(&pack), &[]),
        ),
        (
            game,
            source::RESOURCE_PACK_PUSH,
            target::RESOURCE_PACK_PUSH,
            both(&[pack], &[]),
        ),
        (
            game,
            source::BOSS_EVENT,
            target::BOSS_EVENT,
            both(&[vec![7; 16], var_int(0)], &[vec![0; 4], vec![6, 0, 0]]),
        ),
        (
            game,
            source::SET_OBJECTIVE,
            target::SET_OBJECTIVE,
            both(
                &[
                    string("o"),
                    vec![2],
                    plain.clone(),
                    var_int(1),
                    vec![1],
                    var_int(1),
                ],
                &[],
            ),
        ),
        (
            game,
            source::SET_SCORE,
            target::SET_SCORE,
            both(&[score.clone(), vec![1]], &[vec![1], var_int(2), plain]),
        ),
        (
            game,
            source::SET_SCORE,
            target::SET_SCORE,
            both(&[score, vec![0, 1], var_int(2)], &[]),
        ),
        (
            game,
            source::SERVER_DATA,
            target::SERVER_DATA,
            both(&[], &[vec![0]]),
        ),
        (
            game,
            source::TEST_INSTANCE_BLOCK_STATUS,
            target::TEST_INSTANCE_BLOCK_STATUS,
            both(&[], &[vec![1], var_int(300), var_int(-1), var_int(5)]),
        ),
    ]
}

fn dialog_rows() -> [HoverRow; 4] {
    let rarity = ["minecraft:rarity"];
    let shown =
        |entity_id: &str, item_id: &str| [var_int(0), nbt(&dialog(entity_id, item_id))].concat();
    [
        (
            game,
            source::SHOW_DIALOG,
            shown("minecraft:frostbite", "minecraft:ice_ball"),
            (
                target::SHOW_DIALOG,
                shown("minecraft:zombie", "minecraft:snowball"),
            ),
            0,
        ),
        (
            configured,
            clientbound_v778::configuration_clientbound::SHOW_DIALOG,
            nbt(&dialog("minecraft:frostbite", "minecraft:ice_ball")),
            (
                clientbound_v777::configuration_clientbound::SHOW_DIALOG,
                nbt(&dialog("minecraft:zombie", "minecraft:snowball")),
            ),
            0,
        ),
        (
            game,
            source::SYSTEM_CHAT,
            chat(&clicked("minecraft:frostbite", "minecraft:ice_ball")),
            (
                target::SYSTEM_CHAT,
                chat(&clicked("minecraft:zombie", "minecraft:snowball")),
            ),
            0,
        ),
        (
            game,
            source::SYSTEM_CHAT,
            chat(&show_item(
                "minecraft:stone",
                &["!minecraft:dispense_behavior", "minecraft:rarity"],
            )),
            (
                target::SYSTEM_CHAT,
                chat(&show_item("minecraft:stone", &rarity)),
            ),
            1,
        ),
    ]
}

#[test]
fn each_status_and_score_text_maps_its_hover() {
    for (session, id, expected_id, (body, expected)) in status_rows() {
        let mut session = session();
        assert_eq!(
            run(&mut session, id, &body),
            vec![(expected_id, expected)],
            "{id}"
        );
        assert_eq!(session.counters().dropped, 0, "{id}");
    }
}

fn hover_rows() -> [HoverRow; 10] {
    let rarity = ["minecraft:rarity"];
    let dispense = ["minecraft:dispense_behavior", "minecraft:rarity"];
    let kept = chat(&show_item("minecraft:stone", &rarity));
    let mut invalid = NbtCompound::new();
    invalid.put("minecraft:rarity", NbtTag::Compound(NbtCompound::new()));
    [
        (
            game,
            source::SYSTEM_CHAT,
            chat(&show_item("minecraft:ice_ball", &rarity)),
            (
                target::SYSTEM_CHAT,
                chat(&show_item("minecraft:snowball", &rarity)),
            ),
            0,
        ),
        (
            game,
            source::SYSTEM_CHAT,
            chat(&show_item("minecraft:stone", &dispense)),
            (
                target::SYSTEM_CHAT,
                chat(&show_item("minecraft:stone", &rarity)),
            ),
            1,
        ),
        (
            game,
            source::SYSTEM_CHAT,
            chat(&shown_item("minecraft:stone", invalid)),
            (
                target::SYSTEM_CHAT,
                chat(&show_item("minecraft:stone", &[])),
            ),
            1,
        ),
        (
            game,
            source::SYSTEM_CHAT,
            chat(&entity("minecraft:frostbite")),
            (target::SYSTEM_CHAT, chat(&entity("minecraft:zombie"))),
            0,
        ),
        (
            game,
            source::SYSTEM_CHAT,
            kept.clone(),
            (target::SYSTEM_CHAT, kept),
            0,
        ),
        (
            game,
            source::SET_ENTITY_DATA,
            named(&entity("minecraft:ice_ball")),
            (
                target::SET_ENTITY_DATA,
                named(&entity("minecraft:snowball")),
            ),
            0,
        ),
        (
            game,
            source::OPEN_SCREEN,
            screen(778, &entity("minecraft:frostbite")),
            (
                target::OPEN_SCREEN,
                screen(777, &entity("minecraft:zombie")),
            ),
            0,
        ),
        (
            game,
            source::SET_CURSOR_ITEM,
            named_stack(778, &entity("minecraft:frostbite")),
            (
                target::SET_CURSOR_ITEM,
                named_stack(777, &entity("minecraft:zombie")),
            ),
            0,
        ),
        (
            game,
            source::SET_CURSOR_ITEM,
            book_stack(778, &entity("minecraft:frostbite")),
            (
                target::SET_CURSOR_ITEM,
                book_stack(777, &entity("minecraft:zombie")),
            ),
            0,
        ),
        (
            game,
            source::SET_PLAYER_TEAM,
            team(&entity("minecraft:frostbite")),
            (target::SET_PLAYER_TEAM, team(&entity("minecraft:zombie"))),
            0,
        ),
    ]
}

#[test]
fn a_hover_maps_its_item_and_entity_keys_by_field() {
    for (session, id, expected_id, (body, expected)) in layout_rows() {
        let mut session = session();
        assert_eq!(
            run(&mut session, id, &body),
            vec![(expected_id, expected)],
            "{id}"
        );
        assert_eq!(session.counters().dropped, 0, "{id}");
    }
    for (session, id, body, expected, dropped) in hover_rows().into_iter().chain(dialog_rows()) {
        let mut session = session();
        assert_eq!(run(&mut session, id, &body), vec![expected], "{id}");
        assert_eq!(session.counters().degraded, dropped, "{id}");
    }
}

fn json_text(item: &str, entity: &str, components: &str) -> String {
    format!(
        r#"{{"text":"x","extra":[{{"text":"y","hover_event":{{"action":"show_entity","id":"{entity}","uuid":[1,2,3,4]}}}}],"hover_event":{{"action":"show_item","id":"{item}","components":{{{components}}}}}}}"#
    )
}

#[test]
fn a_login_disconnect_maps_the_hovers_of_its_json_text() {
    let mut session = Driver::login(Settings::default());
    let source = json_text(
        "minecraft:ice_ball",
        "minecraft:frostbite",
        r#""minecraft:dispense_behavior":{},"minecraft:rarity":"rare""#,
    );
    let records = run(
        &mut session,
        clientbound_v778::login_clientbound::LOGIN_DISCONNECT,
        &string(&source),
    );
    let [(id, body)] = records.as_slice() else {
        panic!("one record");
    };
    let mut json = body.as_slice();
    VarInt::decode(&mut json).unwrap();
    let expected = json_text(
        "minecraft:snowball",
        "minecraft:zombie",
        r#""minecraft:rarity":"rare""#,
    );
    assert_eq!(*id, clientbound_v777::login_clientbound::LOGIN_DISCONNECT);
    assert_eq!(json, expected.as_bytes());
    assert_eq!(session.counters().degraded, 1);
}
