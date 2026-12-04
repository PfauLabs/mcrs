use super::reference::holder_set_tag;
use super::{Sample, entry, list_set, one_set, tag_set};
use crate::Text;
use crate::component::fireworks::FireworkShape;
use crate::component::{
    AdventureModePredicate, AttributeModifierPredicate, AttributeModifiersPredicate,
    BlockPredicate, CanBreak, CanPlaceOn, CollectionPredicate, CompactList, ComponentPredicate,
    ComponentPredicateEntry, ComponentPredicates, ContainerPredicate, CountedPredicate,
    DamagePredicate, DataComponentMatchers, EnchantmentPredicate, EnchantmentsPredicate,
    EquipmentSlotGroup, FireworkPredicate, FireworksPredicate, ItemPredicate,
    JukeboxPlayablePredicate, Lock, MinMaxBounds, MobEffectInstancePredicate, MobEffectsPredicate,
    NbtPredicate, PotionsPredicate, StatePropertiesPredicate, TrimPredicate, ValueMatcher,
    WritableBookPredicate, WrittenBookPredicate,
};
use crate::data_component_type_keys::DataComponentType;
use crate::patch::ComponentMap;
use mcrs_minecraft_entity_attribute::ModifierOperation;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_text::IntoText;

impl Sample for AdventureModePredicate {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        use mcrs_minecraft_nbt::{COMPOUND_ID, INT_ID, LIST_ID, STRING_ID};
        match &self.0.0[..] {
            [only] => {
                let mut tags = vec![("", COMPOUND_ID)];
                if let Some(blocks) = &only.blocks {
                    tags.push(("blocks", holder_set_tag(blocks)));
                }
                if only.state.is_some() {
                    tags.push(("state", COMPOUND_ID));
                }
                if only.nbt.is_some() {
                    tags.push(("nbt", STRING_ID));
                }
                if !only.matchers.is_empty() {
                    tags.extend([
                        ("components", COMPOUND_ID),
                        ("components.minecraft:max_stack_size", INT_ID),
                        ("components.minecraft:damage", INT_ID),
                    ]);
                    tags.extend(sample_matcher_tags());
                    tags.extend(sample_container_tags());
                }
                tags
            }
            _ => vec![("", LIST_ID)],
        }
    }

    fn samples() -> Vec<Self> {
        vec![
            AdventureModePredicate::default(),
            AdventureModePredicate(CompactList(vec![BlockPredicate {
                blocks: Some(one_set("stone")),
                ..Default::default()
            }])),
            AdventureModePredicate(CompactList(vec![BlockPredicate {
                blocks: Some(list_set(&["stone", "dirt"])),
                state: Some(StatePropertiesPredicate(vec![
                    ("lit".into(), ValueMatcher::Exact("true".into())),
                    (
                        "age".into(),
                        ValueMatcher::Ranged {
                            min: Some("1".into()),
                            max: Some("3".into()),
                        },
                    ),
                    (
                        "open".into(),
                        ValueMatcher::Ranged {
                            min: Some("false".into()),
                            max: None,
                        },
                    ),
                    (
                        "half".into(),
                        ValueMatcher::Ranged {
                            min: None,
                            max: None,
                        },
                    ),
                ])),
                nbt: Some(NbtPredicate(sample_compound())),
                matchers: sample_matchers_with_containers(),
            }])),
            AdventureModePredicate(CompactList(vec![
                BlockPredicate {
                    blocks: Some(tag_set("logs")),
                    state: Some(StatePropertiesPredicate(vec![(
                        "lit".into(),
                        ValueMatcher::Exact("true".into()),
                    )])),
                    ..Default::default()
                },
                BlockPredicate {
                    nbt: Some(NbtPredicate(sample_compound())),
                    ..Default::default()
                },
            ])),
        ]
    }
}

impl Sample for ItemPredicate {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        use mcrs_minecraft_nbt::{COMPOUND_ID, INT_ID};
        let mut tags = vec![("", COMPOUND_ID)];
        if let Some(items) = &self.items {
            tags.push(("items", holder_set_tag(items)));
        }
        match (self.count.min, self.count.max) {
            (Some(min), Some(max)) if min == max => tags.push(("count", INT_ID)),
            (Some(_), _) => tags.extend([("count", COMPOUND_ID), ("count.min", INT_ID)]),
            (None, Some(_)) => tags.extend([("count", COMPOUND_ID), ("count.max", INT_ID)]),
            (None, None) => {}
        }
        if !self.matchers.is_empty() {
            tags.extend([
                ("components", COMPOUND_ID),
                ("components.minecraft:max_stack_size", INT_ID),
            ]);
            tags.extend(sample_matcher_tags());
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            ItemPredicate::default(),
            ItemPredicate {
                items: Some(one_set("diamond_sword")),
                count: MinMaxBounds {
                    min: Some(3),
                    max: Some(3),
                },
                ..Default::default()
            },
            ItemPredicate {
                items: Some(list_set(&["stone", "apple"])),
                count: MinMaxBounds {
                    min: Some(2),
                    max: Some(5),
                },
                matchers: sample_matchers(),
            },
            ItemPredicate {
                items: Some(tag_set("swords")),
                count: MinMaxBounds {
                    min: None,
                    max: Some(4),
                },
                ..Default::default()
            },
        ]
    }
}

fn sample_compound() -> mcrs_minecraft_nbt::compound::NbtCompound {
    let mut tag = mcrs_minecraft_nbt::compound::NbtCompound::new();
    tag.put_byte("a", 1);
    tag.put_string("name", "x".into());
    tag
}

fn sample_matcher_tags() -> Vec<(&'static str, u8)> {
    use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, INT_ID, LIST_ID, STRING_ID};
    vec![
        ("predicates", COMPOUND_ID),
        ("predicates.minecraft:damage", COMPOUND_ID),
        ("predicates.minecraft:damage.durability", COMPOUND_ID),
        ("predicates.minecraft:damage.durability.min", INT_ID),
        ("predicates.minecraft:damage.damage", INT_ID),
        ("predicates.minecraft:custom_name", COMPOUND_ID),
        ("predicates.minecraft:custom_data", STRING_ID),
        ("predicates.minecraft:villager/variant", LIST_ID),
        ("predicates.minecraft:enchantments", LIST_ID),
        ("predicates.minecraft:stored_enchantments", LIST_ID),
        ("predicates.minecraft:potion_contents", COMPOUND_ID),
        ("predicates.minecraft:potion_contents.potions", STRING_ID),
        ("predicates.minecraft:potion_contents.effects", COMPOUND_ID),
        (
            "predicates.minecraft:potion_contents.effects.contains",
            LIST_ID,
        ),
        (
            "predicates.minecraft:potion_contents.effects.count",
            LIST_ID,
        ),
        (
            "predicates.minecraft:potion_contents.effects.size",
            COMPOUND_ID,
        ),
        ("predicates.minecraft:firework_explosion", COMPOUND_ID),
        ("predicates.minecraft:firework_explosion.shape", STRING_ID),
        (
            "predicates.minecraft:firework_explosion.has_twinkle",
            BYTE_ID,
        ),
        ("predicates.minecraft:fireworks", COMPOUND_ID),
        ("predicates.minecraft:fireworks.explosions", COMPOUND_ID),
        (
            "predicates.minecraft:fireworks.flight_duration",
            COMPOUND_ID,
        ),
        ("predicates.minecraft:fireworks.flight_duration.max", INT_ID),
        ("predicates.minecraft:writable_book_content", COMPOUND_ID),
        (
            "predicates.minecraft:writable_book_content.pages",
            COMPOUND_ID,
        ),
        (
            "predicates.minecraft:writable_book_content.pages.size",
            INT_ID,
        ),
        ("predicates.minecraft:written_book_content", COMPOUND_ID),
        (
            "predicates.minecraft:written_book_content.author",
            STRING_ID,
        ),
        (
            "predicates.minecraft:written_book_content.generation",
            COMPOUND_ID,
        ),
        (
            "predicates.minecraft:written_book_content.generation.min",
            INT_ID,
        ),
        (
            "predicates.minecraft:written_book_content.resolved",
            BYTE_ID,
        ),
        ("predicates.minecraft:attribute_modifiers", COMPOUND_ID),
        (
            "predicates.minecraft:attribute_modifiers.modifiers",
            COMPOUND_ID,
        ),
        (
            "predicates.minecraft:attribute_modifiers.modifiers.contains",
            LIST_ID,
        ),
        ("predicates.minecraft:trim", COMPOUND_ID),
        ("predicates.minecraft:trim.material", STRING_ID),
        ("predicates.minecraft:trim.pattern", LIST_ID),
        ("predicates.minecraft:jukebox_playable", COMPOUND_ID),
        ("predicates.minecraft:jukebox_playable.song", STRING_ID),
    ]
}

fn sample_container_tags() -> Vec<(&'static str, u8)> {
    use mcrs_minecraft_nbt::{COMPOUND_ID, INT_ID, LIST_ID};
    vec![
        ("predicates.minecraft:container", COMPOUND_ID),
        ("predicates.minecraft:container.items", COMPOUND_ID),
        ("predicates.minecraft:container.items.contains", LIST_ID),
        ("predicates.minecraft:container.items.size", INT_ID),
        ("predicates.minecraft:bundle_contents", COMPOUND_ID),
    ]
}

#[expect(
    clippy::too_many_lines,
    reason = "builds one matcher of every kind in a single literal, so the case reads as the value it describes"
)]
fn sample_matchers() -> DataComponentMatchers {
    use crate::component::{CustomData, Damage, MaxStackSize};
    use mcrs_minecraft_core::codec::Bounded;

    let mut custom = mcrs_minecraft_nbt::compound::NbtCompound::new();
    custom.put_int("x", 100_000);
    let mut predicate_data = mcrs_minecraft_nbt::compound::NbtCompound::new();
    predicate_data.put_int("x", 1);
    let at_least = |min: i32| MinMaxBounds {
        min: Some(min),
        max: None,
    };
    let at_most = |max: i32| MinMaxBounds {
        min: None,
        max: Some(max),
    };
    let exactly = |n: i32| MinMaxBounds {
        min: Some(n),
        max: Some(n),
    };
    DataComponentMatchers {
        components: ComponentMap(vec![
            MaxStackSize(Bounded(16)).into(),
            CustomData(custom).into(),
            Damage(Bounded(7)).into(),
        ]),
        predicates: ComponentPredicates(
            [
                ComponentPredicate::Damage(DamagePredicate {
                    durability: at_least(1),
                    damage: exactly(3),
                }),
                ComponentPredicate::CustomData(NbtPredicate(predicate_data)),
                ComponentPredicate::VillagerVariant(list_set(&["plains", "desert"])),
                ComponentPredicate::Enchantments(EnchantmentsPredicate(vec![
                    EnchantmentPredicate {
                        enchantments: Some(one_set("sharpness")),
                        levels: at_least(2),
                    },
                    EnchantmentPredicate::default(),
                ])),
                ComponentPredicate::StoredEnchantments(EnchantmentsPredicate(vec![])),
                ComponentPredicate::PotionContents(PotionsPredicate {
                    potions: Some(one_set("healing")),
                    effects: Some(CollectionPredicate {
                        contains: Some(vec![MobEffectsPredicate(vec![(
                            entry("speed"),
                            MobEffectInstancePredicate {
                                amplifier: exactly(1),
                                duration: at_least(100),
                                ambient: Some(true),
                                visible: Some(false),
                            },
                        )])]),
                        count: Some(vec![CountedPredicate {
                            test: MobEffectsPredicate(vec![(
                                entry("haste"),
                                MobEffectInstancePredicate::default(),
                            )]),
                            count: at_least(1),
                        }]),
                        size: Some(MinMaxBounds::ANY),
                    }),
                }),
                ComponentPredicate::FireworkExplosion(FireworkPredicate {
                    shape: Some(FireworkShape::Star),
                    has_twinkle: Some(true),
                    has_trail: None,
                }),
                ComponentPredicate::Fireworks(FireworksPredicate {
                    explosions: Some(CollectionPredicate {
                        contains: Some(vec![FireworkPredicate {
                            shape: Some(FireworkShape::Burst),
                            has_twinkle: None,
                            has_trail: Some(false),
                        }]),
                        count: None,
                        size: Some(at_least(1)),
                    }),
                    flight_duration: at_most(2),
                }),
                ComponentPredicate::WritableBookContent(WritableBookPredicate {
                    pages: Some(CollectionPredicate {
                        contains: Some(vec!["hello".into()]),
                        count: None,
                        size: Some(exactly(1)),
                    }),
                }),
                ComponentPredicate::WrittenBookContent(WrittenBookPredicate {
                    pages: Some(CollectionPredicate {
                        contains: Some(vec![Text::text("a"), "b".bold()]),
                        count: None,
                        size: None,
                    }),
                    author: Some("me".into()),
                    title: Some("t".into()),
                    generation: at_least(1),
                    resolved: Some(true),
                }),
                ComponentPredicate::AttributeModifiers(AttributeModifiersPredicate {
                    modifiers: Some(CollectionPredicate {
                        contains: Some(vec![
                            AttributeModifierPredicate {
                                attribute: Some(one_set("attack_damage")),
                                id: Some(rl!("minecraft:base_attack_damage").to_buf()),
                                amount: MinMaxBounds {
                                    min: Some(1.5),
                                    max: None,
                                },
                                operation: Some(ModifierOperation::AddValue),
                                slot: Some(EquipmentSlotGroup::Mainhand),
                            },
                            AttributeModifierPredicate {
                                amount: MinMaxBounds {
                                    min: Some(2.0),
                                    max: Some(2.0),
                                },
                                ..Default::default()
                            },
                        ]),
                        count: None,
                        size: None,
                    }),
                }),
                ComponentPredicate::Trim(TrimPredicate {
                    material: Some(one_set("gold")),
                    pattern: Some(list_set(&["sentry", "vex"])),
                }),
                ComponentPredicate::JukeboxPlayable(JukeboxPlayablePredicate {
                    song: Some(one_set("cat")),
                }),
            ]
            .into_iter()
            .map(ComponentPredicateEntry::Typed)
            .chain([ComponentPredicateEntry::AnyValue(
                DataComponentType::CustomName,
            )])
            .collect(),
        ),
    }
}

fn sample_matchers_with_containers() -> DataComponentMatchers {
    let mut matchers = sample_matchers();
    let containers = [
        ComponentPredicate::Container(ContainerPredicate {
            items: Some(CollectionPredicate {
                contains: Some(vec![ItemPredicate {
                    items: Some(one_set("apple")),
                    count: MinMaxBounds {
                        min: Some(2),
                        max: None,
                    },
                    ..Default::default()
                }]),
                count: None,
                size: Some(MinMaxBounds {
                    min: Some(3),
                    max: Some(3),
                }),
            }),
        }),
        ComponentPredicate::BundleContents(ContainerPredicate::default()),
    ];
    matchers
        .predicates
        .0
        .extend(containers.map(ComponentPredicateEntry::Typed));
    matchers
}

macro_rules! predicate_newtype_samples {
    ($($ty:ident($inner:ident<$mode:ty>)),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                self.0.nbt_tags()
            }

            fn samples() -> Vec<Self> {
                $inner::samples().into_iter().map($ty).collect()
            }
        }
    )*};
}

predicate_newtype_samples!(
    CanPlaceOn(AdventureModePredicate<M>),
    CanBreak(AdventureModePredicate<M>),
);

impl Sample for Lock {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = self.0.nbt_tags();
        let container = self.0.matchers.predicates.0.iter().any(|entry| {
            matches!(
                entry,
                ComponentPredicateEntry::Typed(ComponentPredicate::Container(_))
            )
        });
        if container {
            tags.extend(sample_container_tags());
        }
        tags
    }

    fn samples() -> Vec<Self> {
        let inner = ItemPredicate {
            items: Some(one_set("apple")),
            count: MinMaxBounds {
                min: Some(2),
                max: None,
            },
            matchers: sample_matchers(),
        };
        let containers = [
            ComponentPredicate::Container(ContainerPredicate {
                items: Some(CollectionPredicate {
                    contains: Some(vec![inner]),
                    count: None,
                    size: Some(MinMaxBounds {
                        min: Some(1),
                        max: Some(1),
                    }),
                }),
            }),
            ComponentPredicate::BundleContents(ContainerPredicate::default()),
        ];
        let mut matchers = sample_matchers();
        matchers
            .predicates
            .0
            .extend(containers.map(ComponentPredicateEntry::Typed));
        let nested = ItemPredicate {
            items: Some(one_set("bundle")),
            count: MinMaxBounds::ANY,
            matchers,
        };
        ItemPredicate::samples()
            .into_iter()
            .chain([nested])
            .map(Lock)
            .collect()
    }
}
