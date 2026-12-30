use std::borrow::Cow;

use mcrs_minecraft_command_tree::{ArgumentParser, CommandNode, CommandNodeKind};
use mcrs_minecraft_command_tree::{NumberRange, ParserProperties, SuggestionType};
use mcrs_minecraft_keys::command_argument_type as argument;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::configuration::{Entry, RegistryTags, TagGroup};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_resource::ResourceLocation;

use mcrs_minecraft_protocol_translation_core::{Settings, TranslateError};

use crate::driver::{Driver, id};

const OLD: i32 = 777;
const NEW: i32 = 778;

fn location(text: &'static str) -> ResourceLocation<'static> {
    ResourceLocation::read(text).unwrap()
}

fn packet(id: i32, body: &impl Encode) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(id).encode(&mut bytes).unwrap();
    body.encode(&mut bytes).unwrap();
    bytes
}

fn send(driver: &mut Driver, packet: &[u8]) -> Result<Vec<Vec<u8>>, TranslateError> {
    let packets = driver.send(packet)?;
    Ok(packets
        .into_iter()
        .map(|(id, body)| [crate::driver::var_int(id), body].concat())
        .collect())
}

fn configuration() -> Driver {
    Driver::configuration(Settings::default())
}

fn play() -> Driver {
    Driver::play(Settings::default())
}

pub(crate) fn compound(fields: Vec<(&str, NbtTag)>) -> NbtTag {
    NbtTag::Compound(NbtCompound {
        child_tags: fields
            .into_iter()
            .map(|(key, tag)| (key.to_owned(), tag))
            .collect(),
    })
}

fn string(text: &str) -> NbtTag {
    NbtTag::String(text.to_owned())
}

pub(crate) fn registry_data(registry: &'static str, body: NbtTag) -> Vec<u8> {
    packet(
        clientbound_v778::configuration_clientbound::REGISTRY_DATA,
        &ClientboundRegistryData {
            registry: location(registry),
            entries: vec![Entry {
                id: location("minecraft:entry"),
                data: Some(Cow::Owned(body)),
            }],
        },
    )
}

fn decoded_registry(packet: &[u8]) -> (String, NbtTag) {
    let mut input = packet;
    assert_eq!(
        VarInt::decode(&mut input).unwrap().0,
        clientbound_v777::configuration_clientbound::REGISTRY_DATA
    );
    let mut data = ClientboundRegistryData::decode(&mut input).unwrap();
    let entry = data.entries.pop().unwrap();
    (data.registry.to_string(), entry.data.unwrap().into_owned())
}

type RegistryCase = (Vec<u8>, Vec<(&'static str, NbtTag)>);

fn registry_cases() -> Vec<RegistryCase> {
    let mut cases = Vec::from(variant_and_dimension_cases());
    cases.extend(enchantment_cases());
    cases
}

fn variant_and_dimension_cases() -> [RegistryCase; 6] {
    let empty = || string("minecraft:intentionally_empty");
    [
        (
            registry_data(
                "minecraft:cow_variant",
                compound(vec![("asset_id", string("a"))]),
            ),
            vec![],
        ),
        (
            registry_data(
                "minecraft:cow_sound_variant",
                compound(vec![(
                    "ambient_sound",
                    string("minecraft:entity.cow.ambient"),
                )]),
            ),
            vec![
                (
                    "minecraft:cow_sound_variant",
                    compound(vec![
                        ("ambient_sound", string("minecraft:entity.cow.ambient")),
                        ("death_sound", empty()),
                        ("hurt_sound", empty()),
                        ("step_sound", empty()),
                    ]),
                ),
                (
                    "minecraft:cow_variant",
                    compound(vec![("asset_id", string("a"))]),
                ),
            ],
        ),
        (
            registry_data("minecraft:block_sound_set", compound(vec![])),
            vec![],
        ),
        (
            registry_data(
                "minecraft:dimension_type",
                compound(vec![(
                    "attributes",
                    compound(vec![
                        ("minecraft:visual/has_sky_occluder", NbtTag::Byte(1)),
                        ("minecraft:visual/sky_color", string("#000000")),
                    ]),
                )]),
            ),
            vec![(
                "minecraft:dimension_type",
                compound(vec![(
                    "attributes",
                    compound(vec![("minecraft:visual/sky_color", string("#000000"))]),
                )]),
            )],
        ),
        (
            registry_data(
                "minecraft:timeline",
                compound(vec![(
                    "tracks",
                    compound(vec![
                        ("minecraft:visual/has_sky_occluder", compound(vec![])),
                        ("minecraft:visual/sky_color", compound(vec![])),
                    ]),
                )]),
            ),
            vec![(
                "minecraft:timeline",
                compound(vec![(
                    "tracks",
                    compound(vec![("minecraft:visual/sky_color", compound(vec![]))]),
                )]),
            )],
        ),
        (
            registry_data(
                "minecraft:enchantment",
                compound(vec![(
                    "predicates",
                    compound(vec![
                        ("minecraft:dispense_behavior", compound(vec![])),
                        ("minecraft:damage", compound(vec![])),
                    ]),
                )]),
            ),
            vec![(
                "minecraft:enchantment",
                compound(vec![(
                    "predicates",
                    compound(vec![("minecraft:damage", compound(vec![]))]),
                )]),
            )],
        ),
    ]
}

fn enchantment_cases() -> [RegistryCase; 2] {
    let direct = |key| compound(vec![("sound_id", string(key))]);
    [
        (
            registry_data(
                "minecraft:enchantment",
                NbtTag::List(vec![
                    compound(vec![
                        ("fluids", string("minecraft:water")),
                        ("state", compound(vec![("source", string("false"))])),
                    ]),
                    compound(vec![
                        ("fluids", string("minecraft:lava")),
                        (
                            "state",
                            compound(vec![("source", string("true")), ("level", string("1"))]),
                        ),
                    ]),
                ]),
            ),
            vec![(
                "minecraft:enchantment",
                NbtTag::List(vec![
                    compound(vec![("fluids", string("minecraft:flowing_water"))]),
                    compound(vec![
                        ("fluids", string("minecraft:lava")),
                        ("state", compound(vec![("level", string("1"))])),
                    ]),
                ]),
            )],
        ),
        (
            registry_data(
                "minecraft:enchantment",
                compound(vec![
                    (
                        "particle",
                        compound(vec![("type", string("minecraft:freezing"))]),
                    ),
                    ("effect", string("minecraft:freezing")),
                    (
                        "components",
                        compound(vec![
                            ("minecraft:dispense_behavior", compound(vec![])),
                            ("!minecraft:dispense_behavior", compound(vec![])),
                            ("minecraft:max_stack_size", NbtTag::Int(1)),
                        ]),
                    ),
                    (
                        "block",
                        compound(vec![
                            ("Name", string("minecraft:jukebox")),
                            (
                                "Properties",
                                compound(vec![
                                    ("has_record", string("true")),
                                    ("playlist_mode", string("shuffle")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "sounds",
                        NbtTag::List(vec![
                            string("minecraft:music_disc.flurry"),
                            string("minecraft:entity.chicken_picky.step"),
                        ]),
                    ),
                ]),
            ),
            vec![(
                "minecraft:enchantment",
                compound(vec![
                    (
                        "particle",
                        compound(vec![("type", string("minecraft:snowflake"))]),
                    ),
                    ("effect", string("minecraft:slowness")),
                    (
                        "components",
                        compound(vec![("minecraft:max_stack_size", NbtTag::Int(1))]),
                    ),
                    (
                        "block",
                        compound(vec![
                            ("Name", string("minecraft:jukebox")),
                            ("Properties", compound(vec![("has_record", string("true"))])),
                        ]),
                    ),
                    (
                        "sounds",
                        NbtTag::List(vec![
                            direct("minecraft:music_disc.flurry"),
                            direct("minecraft:entity.chicken.step"),
                        ]),
                    ),
                ]),
            )],
        ),
    ]
}

#[test]
fn registry_data_takes_the_order_and_the_bodies_of_the_target() {
    let mut session = configuration();
    for (input, expected) in registry_cases() {
        let output: Vec<(String, NbtTag)> = send(&mut session, &input)
            .unwrap()
            .iter()
            .map(|packet| decoded_registry(packet))
            .collect();
        let expected: Vec<(String, NbtTag)> = expected
            .into_iter()
            .map(|(name, tag)| (name.to_owned(), tag))
            .collect();
        assert_eq!(output, expected);
    }
    assert_eq!(
        session.counters().pruned,
        3,
        "block_sound_set has no form in 26.3, and has_sky_occluder has no key"
    );
}

#[test]
fn a_body_maps_a_source_only_sound_to_its_substitute_or_the_direct_form() {
    let mut session = configuration();
    let direct = || compound(vec![("sound_id", string("minecraft:music_disc.flurry"))]);
    let input = registry_data(
        "minecraft:jukebox_song",
        compound(vec![
            ("sound_event", string("minecraft:music_disc.flurry")),
            ("direct", direct()),
            ("substitute", string("minecraft:entity.chicken_picky.step")),
            ("kept", string("minecraft:item.armor.equip_copper")),
        ]),
    );
    let expected = compound(vec![
        ("sound_event", direct()),
        ("direct", direct()),
        ("substitute", string("minecraft:entity.chicken.step")),
        ("kept", string("minecraft:item.armor.equip_copper")),
    ]);

    let output: Vec<(String, NbtTag)> = send(&mut session, &input)
        .unwrap()
        .iter()
        .map(|packet| decoded_registry(packet))
        .collect();

    assert_eq!(
        output,
        vec![("minecraft:jukebox_song".to_owned(), expected)]
    );
}

#[test]
fn a_held_variant_goes_out_before_the_next_packet() {
    let mut session = configuration();
    let variant = registry_data("minecraft:chicken_variant", compound(vec![]));
    assert_eq!(send(&mut session, &variant).unwrap(), Vec::<Vec<u8>>::new());
    let finish = [
        u8::try_from(clientbound_v778::configuration_clientbound::FINISH_CONFIGURATION).unwrap(),
    ];
    let output = send(&mut session, &finish).unwrap();
    assert_eq!(output.len(), 2);
    assert_eq!(decoded_registry(&output[0]).0, "minecraft:chicken_variant");
    assert_eq!(output[1], finish);
}

fn tags_packet(id: i32, registries: Vec<(&'static str, Vec<(&'static str, Vec<i32>)>)>) -> Vec<u8> {
    let registries = registries
        .into_iter()
        .map(|(registry, tags)| RegistryTags {
            registry: location(registry),
            tags: tags
                .into_iter()
                .map(|(name, entries)| TagGroup {
                    name: location(name),
                    entries: entries.into_iter().map(VarInt).collect(),
                })
                .collect(),
        })
        .collect();
    packet(id, &ClientboundUpdateTags { registries })
}

fn entity(schema: i32, key: &str) -> i32 {
    id(schema, "minecraft:entity_type", key)
}

fn block(schema: i32, key: &str) -> i32 {
    id(schema, "minecraft:block", key)
}

fn fluid(schema: i32, key: &str) -> i32 {
    id(schema, "minecraft:fluid", key)
}

fn poi(schema: i32, key: &str) -> i32 {
    id(schema, "minecraft:point_of_interest_type", key)
}

const STRAY: &str = "minecraft:stray";
const ZOMBIE: &str = "minecraft:zombie";
const SPIDER: &str = "minecraft:spider";

fn tags_input(id: i32) -> Vec<u8> {
    tags_packet(
        id,
        vec![
            (
                "minecraft:block",
                vec![(
                    "minecraft:ice",
                    vec![
                        block(NEW, "minecraft:icicle"),
                        block(NEW, "minecraft:ice"),
                        block(NEW, "minecraft:ice"),
                    ],
                )],
            ),
            (
                "minecraft:fluid",
                vec![(
                    "minecraft:water",
                    vec![fluid(NEW, "minecraft:water"), fluid(NEW, "minecraft:lava")],
                )],
            ),
            (
                "minecraft:command_suggestion_type",
                vec![("minecraft:all", vec![0])],
            ),
            (
                "minecraft:block_sound_set",
                vec![("minecraft:all", vec![0])],
            ),
            (
                "minecraft:worldgen/biome",
                vec![("minecraft:is_cold", vec![7, 3])],
            ),
            (
                "minecraft:point_of_interest_type",
                vec![("minecraft:bee_home", vec![poi(NEW, "minecraft:beehive")])],
            ),
            (
                "minecraft:entity_type",
                vec![
                    (
                        "minecraft:immune_to_freezing",
                        vec![entity(NEW, "minecraft:frostbite"), entity(NEW, STRAY)],
                    ),
                    (
                        "minecraft:immune_to_poison",
                        vec![entity(NEW, SPIDER), entity(NEW, ZOMBIE)],
                    ),
                    (
                        "minecraft:immune_to_regeneration",
                        vec![entity(NEW, ZOMBIE)],
                    ),
                ],
            ),
        ],
    )
}

fn tags_expected(id: i32) -> Vec<u8> {
    tags_packet(
        id,
        vec![
            (
                "minecraft:block",
                vec![("minecraft:ice", vec![block(OLD, "minecraft:ice")])],
            ),
            (
                "minecraft:fluid",
                vec![(
                    "minecraft:water",
                    vec![
                        fluid(OLD, "minecraft:water"),
                        fluid(OLD, "minecraft:flowing_water"),
                        fluid(OLD, "minecraft:lava"),
                        fluid(OLD, "minecraft:flowing_lava"),
                    ],
                )],
            ),
            (
                "minecraft:worldgen/biome",
                vec![("minecraft:is_cold", vec![7, 3])],
            ),
            (
                "minecraft:point_of_interest_type",
                vec![("minecraft:bee_home", vec![poi(OLD, "minecraft:beehive")])],
            ),
            (
                "minecraft:entity_type",
                vec![
                    ("minecraft:immune_to_freezing", vec![entity(OLD, STRAY)]),
                    (
                        "minecraft:immune_to_poison",
                        vec![entity(OLD, SPIDER), entity(OLD, ZOMBIE)],
                    ),
                    (
                        "minecraft:immune_to_regeneration",
                        vec![entity(OLD, ZOMBIE)],
                    ),
                    (
                        "minecraft:freeze_immune_entity_types",
                        vec![entity(OLD, STRAY)],
                    ),
                    (
                        "minecraft:ignores_poison_and_regen",
                        vec![entity(OLD, ZOMBIE)],
                    ),
                ],
            ),
        ],
    )
}

#[test]
fn tags_join_by_key_in_both_states() {
    let cases = [
        (
            configuration(),
            clientbound_v778::configuration_clientbound::UPDATE_TAGS,
            clientbound_v777::configuration_clientbound::UPDATE_TAGS,
        ),
        (
            play(),
            clientbound_v778::play_clientbound::UPDATE_TAGS,
            clientbound_v777::play_clientbound::UPDATE_TAGS,
        ),
    ];
    for (mut session, native, target) in cases {
        assert_eq!(
            send(&mut session, &tags_input(native)).unwrap(),
            vec![tags_expected(target)]
        );
        assert_eq!(
            session.counters().pruned,
            4,
            "two registries and two source-only entries"
        );
    }
}

fn argument_node(
    name: &'static str,
    key: ResourceLocation<'static>,
    properties: ParserProperties<'static>,
    suggestions: Option<SuggestionType<'static>>,
) -> CommandNode<'static> {
    let id = argument::ENTRIES
        .iter()
        .position(|entry| *entry == key)
        .unwrap();
    CommandNode {
        kind: CommandNodeKind::Argument {
            name: Cow::Borrowed(name),
            parser: ArgumentParser {
                id: VarInt(i32::try_from(id).unwrap()),
                properties,
            },
            suggestions,
        },
        children: vec![],
        redirect: None,
        executable: true,
        restricted: false,
    }
}

fn commands_packet(nodes: Vec<CommandNode<'static>>) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(clientbound_v778::play_clientbound::COMMANDS)
        .encode(&mut bytes)
        .unwrap();
    nodes.encode(&mut bytes).unwrap();
    VarInt(0).encode(&mut bytes).unwrap();
    bytes
}

fn byte(value: i32) -> u8 {
    u8::try_from(value).unwrap()
}

#[test]
fn a_command_tree_takes_the_argument_types_of_the_target() {
    let old = |key| id(OLD, "minecraft:command_argument_type", key);
    let root = CommandNode {
        kind: CommandNodeKind::Root,
        children: vec![VarInt(1), VarInt(2), VarInt(3)],
        redirect: None,
        executable: false,
        restricted: false,
    };
    let input = commands_packet(vec![
        root,
        argument_node(
            "pos",
            argument::VEC3,
            ParserProperties::Center(true),
            Some(SuggestionType::Literal(vec![Cow::Borrowed("~")])),
        ),
        argument_node(
            "at",
            argument::TIME,
            ParserProperties::Time(NumberRange {
                min: None,
                max: Some(9),
            }),
            None,
        ),
        argument_node(
            "sound",
            argument::RESOURCE,
            ParserProperties::Registry(location("minecraft:block_sound_set")),
            Some(SuggestionType::Key(location("minecraft:available_sounds"))),
        ),
    ]);
    let mut expected = vec![
        byte(clientbound_v777::play_clientbound::COMMANDS),
        4,
        0x00,
        3,
        1,
        2,
        3,
    ];
    expected.extend([0x16, 0, 3]);
    expected.extend(b"pos");
    expected.push(byte(old("minecraft:vec3")));
    expected.push(20);
    expected.extend(b"minecraft:ask_server");
    expected.extend([0x06, 0, 2]);
    expected.extend(b"at");
    expected.extend([byte(old("minecraft:time")), 0, 0, 0, 0]);
    expected.extend([0x16, 0, 5]);
    expected.extend(b"sound");
    expected.push(byte(old("minecraft:resource_location")));
    expected.push(26);
    expected.extend(b"minecraft:available_sounds");
    expected.push(0);
    assert_eq!(send(&mut play(), &input).unwrap(), vec![expected]);

    let pattern = ParserProperties::Pattern {
        regex: Cow::Borrowed("[a-z]+"),
        message: None,
    };
    for (key, properties, target, kind) in [
        (
            argument::BOOL,
            ParserProperties::None,
            "brigadier:bool",
            None,
        ),
        (
            argument::GREEDY_STRING,
            ParserProperties::None,
            "brigadier:string",
            Some(2),
        ),
        (argument::PATTERN, pattern, "brigadier:string", Some(0)),
    ] {
        let input = commands_packet(vec![argument_node("flag", key, properties, None)]);
        let mut expected = vec![
            byte(clientbound_v777::play_clientbound::COMMANDS),
            1,
            0x06,
            0,
            4,
        ];
        expected.extend(b"flag");
        expected.push(byte(old(target)));
        expected.extend(kind);
        expected.push(0);
        assert_eq!(
            send(&mut play(), &input).unwrap(),
            vec![expected],
            "{target}"
        );
    }
}

#[test]
fn a_resource_argument_follows_the_registries_the_client_holds() {
    let old = |key| byte(id(OLD, "minecraft:command_argument_type", key));
    let structure = Some("minecraft:worldgen/structure");
    let table = [
        (
            "held: a static registry",
            None,
            argument::RESOURCE,
            "minecraft:item",
            "minecraft:resource",
            Some("minecraft:item"),
        ),
        (
            "held: a registry that the server synchronized",
            Some("minecraft:dialog"),
            argument::RESOURCE_OR_TAG,
            "minecraft:dialog",
            "minecraft:resource_or_tag",
            Some("minecraft:dialog"),
        ),
        (
            "in 26.3 and not held: a resource",
            None,
            argument::RESOURCE,
            "minecraft:worldgen/structure",
            "minecraft:resource_key",
            structure,
        ),
        (
            "in 26.3 and not held: a resource or tag",
            None,
            argument::RESOURCE_OR_TAG,
            "minecraft:worldgen/structure",
            "minecraft:resource_or_tag_key",
            structure,
        ),
        (
            "in 26.3 and not held: a selector",
            None,
            argument::RESOURCE_SELECTOR,
            "minecraft:worldgen/structure",
            "minecraft:resource_location",
            None,
        ),
        (
            "absent in 26.3: a resource or tag",
            None,
            argument::RESOURCE_OR_TAG,
            "minecraft:dispense_behavior",
            "minecraft:resource_location",
            None,
        ),
    ];
    for (name, synced, key, registry, target, expected) in table {
        let mut driver = configuration();
        if let Some(synced) = synced {
            let data = packet(
                clientbound_v778::configuration_clientbound::REGISTRY_DATA,
                &ClientboundRegistryData {
                    registry: location(synced),
                    entries: vec![],
                },
            );
            send(&mut driver, &data).unwrap();
        }
        let finish = crate::driver::packet(
            clientbound_v778::configuration_clientbound::FINISH_CONFIGURATION,
            &[],
        );
        send(&mut driver, &finish).unwrap();
        let input = commands_packet(vec![argument_node(
            "x",
            key,
            ParserProperties::Registry(location(registry)),
            None,
        )]);
        let mut want = vec![
            byte(clientbound_v777::play_clientbound::COMMANDS),
            1,
            0x06,
            0,
            1,
        ];
        want.extend(b"x");
        want.push(old(target));
        if let Some(registry) = expected {
            want.push(byte(i32::try_from(registry.len()).unwrap()));
            want.extend(registry.as_bytes());
        }
        want.push(0);
        assert_eq!(send(&mut driver, &input).unwrap(), vec![want], "{name}");
    }
}

#[test]
fn the_configuration_command_tree_is_a_counted_drop() {
    let mut session = configuration();
    let mut tree = commands_packet(vec![]);
    tree[0] = byte(clientbound_v778::configuration_clientbound::COMMANDS);
    assert_eq!(send(&mut session, &tree).unwrap(), Vec::<Vec<u8>>::new());
    assert_eq!(session.counters().dropped, 1);
}

#[test]
fn a_configuration_transfer_loses_its_map_of_values() {
    let mut session = configuration();
    let head = ("example.org", VarInt(25565));
    let mut native = Vec::new();
    VarInt(clientbound_v778::configuration_clientbound::TRANSFER)
        .encode(&mut native)
        .unwrap();
    head.0.encode(&mut native).unwrap();
    head.1.encode(&mut native).unwrap();
    VarInt(1).encode(&mut native).unwrap();
    "key".encode(&mut native).unwrap();
    "value".encode(&mut native).unwrap();
    let mut expected = Vec::new();
    VarInt(clientbound_v777::configuration_clientbound::TRANSFER)
        .encode(&mut expected)
        .unwrap();
    head.0.encode(&mut expected).unwrap();
    head.1.encode(&mut expected).unwrap();

    assert_eq!(send(&mut session, &native).unwrap(), vec![expected]);
}
