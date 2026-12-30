use std::borrow::Cow;

use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::configuration::{Entry, RegistryTags, TagGroup};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_resource::ResourceLocation;

use crate::driver::{Driver, id, packet};

fn location(text: &'static str) -> ResourceLocation<'static> {
    ResourceLocation::read(text).unwrap()
}

fn compound(fields: Vec<(&str, NbtTag)>) -> NbtTag {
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

fn list(items: Vec<NbtTag>) -> NbtTag {
    NbtTag::List(items)
}

fn translate_body(registry: &'static str, body: NbtTag) -> NbtTag {
    let mut driver = Driver::configuration();
    let input = packet(
        clientbound_v778::configuration_clientbound::REGISTRY_DATA,
        &ClientboundRegistryData {
            registry: location(registry),
            entries: vec![Entry {
                id: location("minecraft:entry"),
                data: Some(Cow::Owned(body)),
            }],
        },
    );
    let mut sent = driver.send(&input).unwrap();
    assert_eq!(sent.len(), 1, "one registry data packet for {registry}");
    let (packet_id, body) = sent.pop().unwrap();
    assert_eq!(
        packet_id,
        clientbound_v776::configuration_clientbound::REGISTRY_DATA
    );
    let mut input = body.as_slice();
    let mut data = ClientboundRegistryData::decode(&mut input).unwrap();
    assert_eq!(data.registry, registry);
    data.entries.pop().unwrap().data.unwrap().into_owned()
}

fn at<'a>(tag: &'a NbtTag, path: &str) -> Option<&'a NbtTag> {
    path.split('.')
        .filter(|step| !step.is_empty())
        .try_fold(tag, |tag, step| match tag {
            NbtTag::Compound(compound) => compound.get(step),
            NbtTag::List(items) => items.get(step.parse::<usize>().ok()?),
            _ => None,
        })
}

struct BodyCase {
    name: &'static str,
    registry: &'static str,
    input: NbtTag,
    present: Vec<(&'static str, NbtTag)>,
    absent: Vec<&'static str>,
}

fn state(name: &str, properties: Vec<(&str, &str)>) -> NbtTag {
    let properties = properties
        .into_iter()
        .map(|(key, value)| (key, string(value)))
        .collect();
    compound(vec![
        ("id", string(name)),
        ("properties", compound(properties)),
    ])
}

fn effect(block_state: NbtTag) -> NbtTag {
    compound(vec![(
        "effects",
        compound(vec![(
            "minecraft:location_changed",
            list(vec![compound(vec![(
                "effect",
                compound(vec![
                    ("type", string("minecraft:replace_disk")),
                    ("block_state", block_state),
                ]),
            )])]),
        )]),
    )])
}

fn plain_body_cases() -> Vec<BodyCase> {
    vec![
        BodyCase {
            name: "trim material with a darker override",
            registry: "minecraft:trim_material",
            input: compound(vec![
                ("palette_id", string("minecraft:trim/iron")),
                ("description", string("iron")),
            ]),
            present: vec![
                ("asset_name", string("iron")),
                (
                    "override_armor_assets.minecraft:iron",
                    string("iron_darker"),
                ),
                ("description", string("iron")),
            ],
            absent: vec!["palette_id"],
        },
        BodyCase {
            name: "trim material without an override",
            registry: "minecraft:trim_material",
            input: compound(vec![("palette_id", string("minecraft:trim/amethyst"))]),
            present: vec![("asset_name", string("amethyst"))],
            absent: vec!["palette_id", "override_armor_assets"],
        },
        BodyCase {
            name: "trim material with a palette that is not a string",
            registry: "minecraft:trim_material",
            input: compound(vec![("palette_id", NbtTag::Int(3))]),
            present: vec![("palette_id", NbtTag::Int(3))],
            absent: vec!["asset_name"],
        },
        BodyCase {
            name: "instrument with a use duration of 0",
            registry: "minecraft:instrument",
            input: compound(vec![
                ("use_duration", NbtTag::Float(0.0)),
                ("range", NbtTag::Float(256.0)),
            ]),
            present: vec![
                ("use_duration", NbtTag::Float(0.05)),
                ("range", NbtTag::Float(256.0)),
            ],
            absent: vec![],
        },
        BodyCase {
            name: "instrument with a use duration above 0",
            registry: "minecraft:instrument",
            input: compound(vec![("use_duration", NbtTag::Float(7.0))]),
            present: vec![("use_duration", NbtTag::Float(7.0))],
            absent: vec![],
        },
        BodyCase {
            name: "biome with an append modifier and a source-only attribute",
            registry: "minecraft:worldgen/biome",
            input: compound(vec![(
                "attributes",
                compound(vec![
                    (
                        "minecraft:visual/fog_color",
                        compound(vec![
                            ("modifier", string("append")),
                            ("argument", string("#112233")),
                        ]),
                    ),
                    (
                        "minecraft:visual/sky_color",
                        compound(vec![
                            ("modifier", string("multiply")),
                            ("argument", string("#112233")),
                        ]),
                    ),
                    ("minecraft:gameplay/straw_bed_rule", NbtTag::Byte(1)),
                ]),
            )]),
            present: vec![
                ("attributes.minecraft:visual/fog_color", string("#112233")),
                (
                    "attributes.minecraft:visual/sky_color.modifier",
                    string("multiply"),
                ),
            ],
            absent: vec!["attributes.minecraft:gameplay/straw_bed_rule"],
        },
    ]
}

fn attribute_body_cases() -> Vec<BodyCase> {
    vec![
        BodyCase {
            name: "dimension type with a source-only attribute",
            registry: "minecraft:dimension_type",
            input: compound(vec![(
                "attributes",
                compound(vec![
                    ("minecraft:visual/fog_color", string("#112233")),
                    ("minecraft:gameplay/straw_bed_rule", NbtTag::Byte(1)),
                ]),
            )]),
            present: vec![("attributes.minecraft:visual/fog_color", string("#112233"))],
            absent: vec!["attributes.minecraft:gameplay/straw_bed_rule"],
        },
        BodyCase {
            name: "timeline with a source-only track",
            registry: "minecraft:timeline",
            input: compound(vec![(
                "tracks",
                compound(vec![
                    ("minecraft:visual/fog_color", string("#112233")),
                    ("minecraft:gameplay/straw_bed_rule", NbtTag::Byte(1)),
                ]),
            )]),
            present: vec![("tracks.minecraft:visual/fog_color", string("#112233"))],
            absent: vec!["tracks.minecraft:gameplay/straw_bed_rule"],
        },
    ]
}

fn condition_body_case() -> BodyCase {
    BodyCase {
        name: "enchantment condition fields and damage source tags",
        registry: "minecraft:enchantment",
        input: compound(vec![(
            "effects",
            compound(vec![(
                "minecraft:damage",
                list(vec![compound(vec![(
                    "requirements",
                    compound(vec![
                        ("type", string("minecraft:all_of")),
                        (
                            "terms",
                            list(vec![compound(vec![
                                ("type", string("minecraft:inverted")),
                                (
                                    "term",
                                    compound(vec![
                                        ("type", string("minecraft:damage_source_properties")),
                                        (
                                            "predicate",
                                            compound(vec![(
                                                "tags",
                                                list(vec![compound(vec![
                                                    ("id", string("#minecraft:is_fire")),
                                                    ("expected", NbtTag::Byte(1)),
                                                ])]),
                                            )]),
                                        ),
                                    ]),
                                ),
                            ])]),
                        ),
                    ]),
                )])]),
            )]),
        )]),
        present: vec![
            (
                "effects.minecraft:damage.0.requirements.condition",
                string("minecraft:all_of"),
            ),
            (
                "effects.minecraft:damage.0.requirements.terms.0.condition",
                string("minecraft:inverted"),
            ),
            (
                "effects.minecraft:damage.0.requirements.terms.0.term.condition",
                string("minecraft:damage_source_properties"),
            ),
            (
                "effects.minecraft:damage.0.requirements.terms.0.term.predicate.tags.0.id",
                string("minecraft:is_fire"),
            ),
        ],
        absent: vec![
            "effects.minecraft:damage.0.requirements.type",
            "effects.minecraft:damage.0.requirements.terms.0.type",
        ],
    }
}

fn enchantment_body_cases() -> Vec<BodyCase> {
    let air = || compound(vec![("Name", string("minecraft:air"))]);
    let simple = || string("minecraft:simple_state_provider");
    vec![
        BodyCase {
            name: "enchantment block state, 26.3 state with properties",
            registry: "minecraft:enchantment",
            input: effect(state("minecraft:oak_stairs", vec![("facing", "north")])),
            present: vec![
                (
                    "effects.minecraft:location_changed.0.effect.block_state.type",
                    simple(),
                ),
                (
                    "effects.minecraft:location_changed.0.effect.block_state.state.Name",
                    string("minecraft:oak_stairs"),
                ),
                (
                    "effects.minecraft:location_changed.0.effect.block_state.state.Properties.facing",
                    string("north"),
                ),
            ],
            absent: vec![],
        },
        BodyCase {
            name: "enchantment block state, key of a provider",
            registry: "minecraft:enchantment",
            input: effect(string("minecraft:some_provider")),
            present: vec![(
                "effects.minecraft:location_changed.0.effect.block_state.state",
                air(),
            )],
            absent: vec![],
        },
        BodyCase {
            name: "enchantment block state, typed provider",
            registry: "minecraft:enchantment",
            input: effect(compound(vec![
                ("type", string("minecraft:rotated")),
                ("state", string("minecraft:oak_log")),
            ])),
            present: vec![
                (
                    "effects.minecraft:location_changed.0.effect.block_state.type",
                    simple(),
                ),
                (
                    "effects.minecraft:location_changed.0.effect.block_state.state",
                    air(),
                ),
            ],
            absent: vec![],
        },
    ]
}

fn key_body_cases() -> Vec<BodyCase> {
    vec![
        BodyCase {
            name: "straw bed state gets snow with 3 layers",
            registry: "minecraft:test_environment",
            input: compound(vec![(
                "state",
                compound(vec![
                    ("Name", string("minecraft:straw_bed")),
                    (
                        "Properties",
                        compound(vec![
                            ("facing", string("north")),
                            ("occupied", string("false")),
                            ("part", string("foot")),
                        ]),
                    ),
                ]),
            )]),
            present: vec![
                ("state.Name", string("minecraft:snow")),
                ("state.Properties.layers", string("3")),
            ],
            absent: vec![
                "state.Properties.facing",
                "state.Properties.occupied",
                "state.Properties.part",
            ],
        },
        BodyCase {
            name: "shelf mushroom state gets cocoa with a reversed facing",
            registry: "minecraft:test_environment",
            input: compound(vec![(
                "state",
                compound(vec![
                    ("Name", string("minecraft:shelf_mushroom")),
                    ("Properties", compound(vec![("facing", string("north"))])),
                ]),
            )]),
            present: vec![
                ("state.Name", string("minecraft:cocoa")),
                ("state.Properties.facing", string("south")),
            ],
            absent: vec![],
        },
        BodyCase {
            name: "keys of blocks and items in a body",
            registry: "minecraft:test_environment",
            input: compound(vec![
                ("blocks", list(vec![string("minecraft:shelf_mushroom")])),
                ("item", string("minecraft:shelf_mushroom")),
                ("wool", string("minecraft:red_wool_stairs")),
                ("stone", string("minecraft:stone")),
            ]),
            present: vec![
                ("blocks.0", string("minecraft:cocoa")),
                ("item", string("minecraft:cocoa_beans")),
                ("wool", string("minecraft:quartz_stairs")),
                ("stone", string("minecraft:stone")),
            ],
            absent: vec![],
        },
        BodyCase {
            name: "poplar leaves particle becomes tinted leaves",
            registry: "minecraft:test_environment",
            input: compound(vec![(
                "particle",
                compound(vec![("type", string("minecraft:red_poplar_leaves"))]),
            )]),
            present: vec![
                ("particle.type", string("minecraft:tinted_leaves")),
                ("particle.color", NbtTag::Int(0xFFFF_483Au32.cast_signed())),
            ],
            absent: vec![],
        },
    ]
}

fn substitute_key_body_cases() -> Vec<BodyCase> {
    vec![
        BodyCase {
            name: "sounds with a substitute take its key and the others the direct form",
            registry: "minecraft:test_environment",
            input: compound(vec![
                ("sound", string("minecraft:block.straw_bed.step")),
                ("kept", string("minecraft:block.grass.step")),
                ("ambient", string("minecraft:block.poplar_leaves.ambient")),
                (
                    "sounds",
                    list(vec![
                        string("minecraft:entity.cushion.sit"),
                        string("minecraft:block.grass.step"),
                    ]),
                ),
                (
                    "mixed",
                    list(vec![
                        string("minecraft:entity.cushion.sit"),
                        string("minecraft:block.shelf_mushroom.bounce"),
                    ]),
                ),
            ]),
            present: vec![
                ("sound", string("minecraft:block.grass.step")),
                ("kept", string("minecraft:block.grass.step")),
                (
                    "ambient.sound_id",
                    string("minecraft:block.poplar_leaves.ambient"),
                ),
                ("sounds.0", string("minecraft:block.wool.step")),
                ("sounds.1", string("minecraft:block.grass.step")),
                ("mixed.0.sound_id", string("minecraft:block.wool.step")),
                (
                    "mixed.1.sound_id",
                    string("minecraft:block.shelf_mushroom.bounce"),
                ),
            ],
            absent: vec![],
        },
        BodyCase {
            name: "entity types take their substitutes",
            registry: "minecraft:test_environment",
            input: compound(vec![
                ("seat", string("minecraft:cushion")),
                ("boat", string("minecraft:poplar_chest_boat")),
                ("kept", string("minecraft:oak_boat")),
            ]),
            present: vec![
                ("seat", string("minecraft:interaction")),
                ("boat", string("minecraft:pale_oak_chest_boat")),
                ("kept", string("minecraft:oak_boat")),
            ],
            absent: vec![],
        },
    ]
}

fn body_cases() -> Vec<BodyCase> {
    let mut cases = plain_body_cases();
    cases.extend(attribute_body_cases());
    cases.push(condition_body_case());
    cases.extend(enchantment_body_cases());
    cases.extend(key_body_cases());
    cases.extend(substitute_key_body_cases());
    cases
}

#[test]
fn bodies_take_the_form_of_26_2() {
    for case in body_cases() {
        let output = translate_body(case.registry, case.input);
        for (path, expected) in case.present {
            let actual = at(&output, path);
            assert!(
                actual.is_some_and(|actual| expected.matches(actual)),
                "{}: {path} is {actual:?}, expected {expected:?}",
                case.name
            );
        }
        for path in case.absent {
            assert!(
                at(&output, path).is_none(),
                "{}: {path} is present",
                case.name
            );
        }
    }
}

#[test]
fn a_potion_predicate_of_an_enchantment_has_the_count_of_one_in_a_stack() {
    let body = |predicates: Vec<NbtTag>| {
        let tests = predicates.into_iter().map(|potion| {
            compound(vec![(
                "predicates",
                compound(vec![("minecraft:potion_contents", potion)]),
            )])
        });
        compound(vec![("requirements", list(tests.collect()))])
    };
    let water = || string("minecraft:water");
    let effects = || ("effects", compound(vec![]));
    let mut driver = Driver::configuration();
    let input = packet(
        clientbound_v778::configuration_clientbound::REGISTRY_DATA,
        &ClientboundRegistryData {
            registry: location("minecraft:enchantment"),
            entries: vec![Entry {
                id: location("minecraft:entry"),
                data: Some(Cow::Owned(body(vec![
                    compound(vec![("potions", water()), effects()]),
                    compound(vec![effects()]),
                    compound(vec![("potions", water())]),
                ]))),
            }],
        },
    );
    let (_, sent) = driver.send(&input).unwrap().pop().unwrap();
    let mut sent = ClientboundRegistryData::decode(&mut sent.as_slice()).unwrap();
    let emptied = compound(vec![("predicates", compound(vec![]))]);
    let kept = |value: NbtTag| {
        compound(vec![(
            "predicates",
            compound(vec![("minecraft:potion_contents", value)]),
        )])
    };
    assert_eq!(
        sent.entries.pop().unwrap().data.unwrap().into_owned(),
        compound(vec![(
            "requirements",
            list(vec![kept(water()), emptied, kept(water())])
        )])
    );
    assert_eq!(driver.degraded(), 2);
}

#[test]
fn source_only_registries_send_no_packet() {
    for registry in [
        "minecraft:block_transformer",
        "minecraft:worldgen/block_state_provider",
        "minecraft:decorated_pot_pattern",
    ] {
        let mut driver = Driver::configuration();
        let input = packet(
            clientbound_v778::configuration_clientbound::REGISTRY_DATA,
            &ClientboundRegistryData {
                registry: location(registry),
                entries: vec![Entry {
                    id: location("minecraft:angler"),
                    data: Some(Cow::Owned(compound(vec![]))),
                }],
            },
        );
        assert!(driver.send(&input).unwrap().is_empty(), "{registry}");
        assert_eq!(driver.pruned(), 1, "{registry}");
    }
}

fn tag_group(name: &'static str, entries: &[i32]) -> TagGroup<'static> {
    TagGroup {
        name: location(name),
        entries: entries.iter().map(|entry| VarInt(*entry)).collect(),
    }
}

fn translate_tags(
    packet_id: i32,
    registries: Vec<RegistryTags<'static>>,
    mut driver: Driver,
) -> Vec<(String, Vec<(String, Vec<i32>)>)> {
    let input = packet(packet_id, &ClientboundUpdateTags { registries });
    let mut sent = driver.send(&input).unwrap();
    assert_eq!(sent.len(), 1);
    let (_, body) = sent.pop().unwrap();
    let mut input = body.as_slice();
    ClientboundUpdateTags::decode(&mut input)
        .unwrap()
        .registries
        .into_iter()
        .map(|registry| {
            let groups = registry
                .tags
                .into_iter()
                .map(|group| {
                    let entries = group.entries.iter().map(|entry| entry.0).collect();
                    (group.name.to_string(), entries)
                })
                .collect();
            (registry.registry.to_string(), groups)
        })
        .collect()
}

#[test]
fn tags_follow_the_registries_of_26_2() {
    let stone = id(778, "minecraft:block", "minecraft:stone");
    let poplar = id(778, "minecraft:block", "minecraft:poplar_planks");
    let registries = vec![
        RegistryTags {
            registry: location("minecraft:block"),
            tags: vec![tag_group("minecraft:mixed", &[stone, poplar])],
        },
        RegistryTags {
            registry: location("minecraft:worldgen/carver_type"),
            tags: vec![tag_group("minecraft:any", &[0, 1])],
        },
        RegistryTags {
            registry: location("minecraft:worldgen/material_rule_type"),
            tags: vec![tag_group("minecraft:any", &[0, 4])],
        },
        RegistryTags {
            registry: location("minecraft:context_key_set"),
            tags: vec![tag_group("minecraft:any", &[0])],
        },
        RegistryTags {
            registry: location("minecraft:block_transformer"),
            tags: vec![tag_group("minecraft:any", &[0])],
        },
    ];
    let phases = [
        (
            clientbound_v778::configuration_clientbound::UPDATE_TAGS,
            Driver::configuration(),
        ),
        (
            clientbound_v778::play_clientbound::UPDATE_TAGS,
            Driver::play(),
        ),
    ];
    for (packet_id, driver) in phases {
        let output = translate_tags(packet_id, registries.clone(), driver);
        let names: Vec<&str> = output.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "minecraft:block",
                "minecraft:worldgen/carver",
                "minecraft:worldgen/material_rule"
            ]
        );
        let stone = id(776, "minecraft:block", "minecraft:stone");
        assert_eq!(output[0].1, [("minecraft:mixed".to_owned(), vec![stone])]);
        assert_eq!(output[1].1, [("minecraft:any".to_owned(), vec![0, 2])]);
        assert_eq!(output[2].1, [("minecraft:any".to_owned(), vec![1])]);
    }
}

#[test]
fn pot_pattern_tags_join_by_key_through_the_registry_data_order() {
    let mut driver = Driver::configuration();
    let entries = ["minecraft:heart", "minecraft:mystery", "minecraft:angler"]
        .into_iter()
        .map(|key| Entry {
            id: location(key),
            data: Some(Cow::Owned(compound(vec![]))),
        })
        .collect();
    let registry_data = packet(
        clientbound_v778::configuration_clientbound::REGISTRY_DATA,
        &ClientboundRegistryData {
            registry: location("minecraft:decorated_pot_pattern"),
            entries,
        },
    );
    assert!(driver.send(&registry_data).unwrap().is_empty());
    let output = translate_tags(
        clientbound_v778::configuration_clientbound::UPDATE_TAGS,
        vec![RegistryTags {
            registry: location("minecraft:decorated_pot_pattern"),
            tags: vec![tag_group("minecraft:any", &[0, 1, 2])],
        }],
        driver,
    );
    assert_eq!(
        output,
        [(
            "minecraft:decorated_pot_pattern".to_owned(),
            vec![("minecraft:any".to_owned(), vec![11, 0])]
        )]
    );
}
