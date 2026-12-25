use std::sync::LazyLock;

use glam::DVec3;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_enchantment::{EnchantmentLevel, Enchantments};
use mcrs_minecraft_enchantment_effects::{
    EffectInputs, EnchantedHit, EnchantmentBake, EnchantmentEffects, LootSources, PostAttackAction,
    PostAttackHolder, PostAttackStack, UnsupportedEffect, attack_damage, bake_enchantment_effects,
    damage_protection, item_damage, post_attack, stack_modifiers,
};
use mcrs_minecraft_enchantment_file::EffectSide;
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_entity_attribute::{InstanceModifier, ModifierKind};
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack::{Count, ItemStack};
use mcrs_minecraft_location_predicate::BlockHost;
use mcrs_minecraft_loot_condition::NamedEntries;
use mcrs_minecraft_loot_condition_bake::{add_loot_conditions, bake_named_entries};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_registry_fixtures::{
    item_kind, load_registries, test_additions, test_corpus, test_item_table, test_packs,
};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;

const BAD_PACK: &str = "bad_requirements";

const BAD_REQUIREMENTS: [(&str, &str, &str); 4] = [
    (
        "key_set",
        "minecraft:damage",
        r#"{"type": "minecraft:match_tool"}"#,
    ),
    (
        "unknown_item",
        "minecraft:item_damage",
        r#"{"type": "minecraft:match_tool", "predicate": {"items": "minecraft:nope"}}"#,
    ),
    (
        "unknown_entity_type",
        "minecraft:damage",
        r##"{"type": "minecraft:entity_properties", "entity": "this", "predicate": {"minecraft:entity_type": "#minecraft:nope"}}"##,
    ),
    (
        "unknown_enchantment",
        "minecraft:item_damage",
        r#"{"type": "minecraft:table_bonus", "enchantment": "minecraft:nope", "chances": [1.0]}"#,
    ),
];

struct Baked {
    effects: EnchantmentEffects,
    unsupported: Vec<UnsupportedEffect>,
    issues: Vec<String>,
    named: NamedEntries,
    enchantments: Vec<(&'static str, EnchantmentLevel)>,
    damage_types: Vec<(&'static str, Id<DamageType>)>,
}

static BAKED: LazyLock<Baked> = LazyLock::new(|| {
    let mut additions = test_additions();
    add_loot_conditions(&mut additions);
    for (name, component, requirements) in BAD_REQUIREMENTS {
        let file = format!(
            r##"{{"anvil_cost": 1, "description": "{name}", "max_level": 1, "slots": ["any"],
                "min_cost": {{"base": 1, "per_level_above_first": 0}},
                "max_cost": {{"base": 1, "per_level_above_first": 0}},
                "supported_items": "#minecraft:enchantable/head_armor", "weight": 1,
                "effects": {{"{component}": [{{
                    "effect": {{"type": "minecraft:add", "value": 1}},
                    "requirements": {requirements}}}]}}}}"##
        );
        additions
            .files
            .insert(BAD_PACK, format!("data/t/enchantment/{name}.json"), file);
    }
    additions.embedded_packs.push(BAD_PACK.to_owned());
    let (registries, _) = load_registries(&test_packs(), additions).expect("the pack loads");
    let definitions = &test_corpus().0.0;
    let items = test_item_table();
    let (named, _) = bake_named_entries(definitions, &registries, items)
        .expect("the loot registries are declared");
    let EnchantmentBake {
        effects,
        issues,
        unsupported,
        ..
    } = bake_enchantment_effects(
        &registries,
        Some(LootSources {
            definitions,
            items: &items,
            named: &named,
        }),
    );
    let enchantments = [
        ("minecraft:efficiency", 5),
        ("minecraft:unbreaking", 3),
        ("minecraft:sharpness", 5),
        ("minecraft:smite", 5),
        ("minecraft:bane_of_arthropods", 5),
        ("minecraft:impaling", 5),
        ("minecraft:power", 5),
        ("minecraft:protection", 4),
        ("minecraft:fire_protection", 4),
        ("minecraft:blast_protection", 4),
        ("minecraft:projectile_protection", 4),
        ("minecraft:feather_falling", 4),
        ("minecraft:thorns", 7),
    ]
    .map(|(name, level)| {
        let enchantment = registries
            .entries::<Enchantment>()
            .and_then(|entries| entries.by_name(ResourceLocation::read(name).ok()?))
            .expect("a vanilla enchantment");
        let level = level.try_into().expect("a level above zero");
        (name, EnchantmentLevel { enchantment, level })
    })
    .to_vec();
    let damage_types = [
        "minecraft:player_attack",
        "minecraft:arrow",
        "minecraft:in_fire",
        "minecraft:explosion",
        "minecraft:fall",
        "minecraft:out_of_world",
        "minecraft:thorns",
    ]
    .map(|name| {
        let damage_type = registries
            .entries::<DamageType>()
            .and_then(|entries| entries.by_name(ResourceLocation::read(name).ok()?))
            .expect("a vanilla damage type");
        (name, damage_type)
    })
    .to_vec();
    Baked {
        effects,
        unsupported,
        issues: issues
            .expect("the loot registries are declared")
            .iter()
            .map(ToString::to_string)
            .collect(),
        named,
        enchantments,
        damage_types,
    }
});

fn level_of(name: &str) -> [EnchantmentLevel; 1] {
    let found = BAKED.enchantments.iter().find(|(held, _)| *held == name);
    [found.expect("a prepared enchantment").1]
}

#[test]
fn the_shipped_enchantments_change_damage_and_attributes() {
    let pickaxe = ItemStack::new(
        item_kind("minecraft:diamond_pickaxe"),
        Count::new(1).expect("a count above zero"),
    );
    let unbreaking = level_of("minecraft:unbreaking");
    let held = Enchantments::new(&unbreaking).expect("one level is sorted");
    let wear = |amount: i32, random: &mut XoroshiroRandom| {
        item_damage(
            &EffectInputs {
                effects: &BAKED.effects,
                named: &BAKED.named,
                world: &BlockHost::<_, ()>::new(|_| None),
            },
            &pickaxe,
            &held,
            amount,
            random,
            &mut PredicateScratch::default(),
        )
    };

    for amount in [0, -7] {
        let mut random = XoroshiroRandom::new(42);
        assert_eq!(wear(amount, &mut random), amount);
        assert_eq!(
            random.next_f64().to_bits(),
            XoroshiroRandom::new(42).next_f64().to_bits()
        );
    }
    let mut random = XoroshiroRandom::new(42);
    let draws = 40_000;
    let kept: i32 = (0..draws).map(|_| wear(1, &mut random)).sum();
    let mean = f64::from(kept) / f64::from(draws);
    assert!((mean - 0.25).abs() < 0.01, "{mean}");

    let efficiency = level_of("minecraft:efficiency");
    let mining = (
        Attribute::MiningEfficiency,
        InstanceModifier::new(
            "minecraft:enchantment.efficiency/mainhand"
                .parse()
                .expect("an identifier"),
            26.0,
            ModifierOperation::AddValue,
            ModifierKind::Transient,
        ),
    );
    for (slot, expected) in [
        (EquipmentSlot::MainHand, vec![mining]),
        (EquipmentSlot::OffHand, Vec::new()),
    ] {
        let mut given = Vec::new();
        stack_modifiers(
            &BAKED.effects,
            None,
            Enchantments::new(&efficiency),
            slot,
            &mut given,
        );
        assert_eq!(given, expected, "{slot:?}");
    }
}

#[test]
fn only_the_requirements_with_a_fault_are_issues_of_the_bake() {
    assert_eq!(
        BAKED.issues,
        [
            "enchantment t:key_set, Damage: \
             the parameter tool is not allowed in the key set minecraft:enchanted_damage",
            "enchantment t:unknown_enchantment, ItemDamage: no enchantment minecraft:nope",
            "enchantment t:unknown_entity_type, Damage: \
             predicate.entity_type: unknown tag #minecraft:nope of minecraft:entity_type",
            "enchantment t:unknown_item, ItemDamage: \
             the shape of the item predicate rejects its saved form: \
             items: the value of Named(4) names an unknown entry of Item: minecraft:nope",
        ]
    );
}

#[derive(Debug)]
struct Weapon {
    enchantment: &'static str,
    victim: EntityType,
    direct: EntityType,
    added: f32,
}

#[derive(Debug)]
struct Worn {
    enchantment: &'static str,
    slot: EquipmentSlot,
    damage_type: &'static str,
    protection: f32,
}

fn hit_by(victim: EntityType, direct: EntityType, damage_type: &str) -> EnchantedHit {
    let found = BAKED
        .damage_types
        .iter()
        .find(|(held, _)| *held == damage_type);
    EnchantedHit {
        victim,
        victim_position: DVec3::ZERO,
        damage_type: found.expect("a prepared damage type").1,
        attacker: Some(EntityType::Player),
        direct_attacker: Some(direct),
        is_direct: direct == EntityType::Player,
    }
}

#[test]
fn the_shipped_enchantments_change_a_hit_on_a_matching_victim_or_type() {
    let unanswered = |enchantment: &str, component| UnsupportedEffect {
        enchantment: enchantment.parse().expect("an identifier"),
        component,
        position: 0,
    };
    assert_eq!(
        BAKED.unsupported,
        [
            unanswered(
                "minecraft:channeling",
                EnchantmentEffectComponentType::PostAttack
            ),
            unanswered("t:key_set", EnchantmentEffectComponentType::Damage),
            unanswered(
                "minecraft:wind_burst",
                EnchantmentEffectComponentType::PostAttack
            ),
        ]
    );
    let weapon = |enchantment, victim, direct, added| Weapon {
        enchantment,
        victim,
        direct,
        added,
    };
    let player = EntityType::Player;
    for case in [
        weapon("minecraft:sharpness", EntityType::Cow, player, 3.0),
        weapon("minecraft:smite", EntityType::Zombie, player, 12.5),
        weapon("minecraft:smite", EntityType::Cow, player, 0.0),
        weapon(
            "minecraft:bane_of_arthropods",
            EntityType::Spider,
            player,
            12.5,
        ),
        weapon(
            "minecraft:bane_of_arthropods",
            EntityType::Zombie,
            player,
            0.0,
        ),
        weapon("minecraft:impaling", EntityType::Guardian, player, 12.5),
        weapon("minecraft:impaling", EntityType::Cow, player, 0.0),
        weapon("minecraft:power", EntityType::Cow, EntityType::Arrow, 3.0),
        weapon("minecraft:power", EntityType::Cow, player, 0.0),
    ] {
        let held = level_of(case.enchantment);
        let amount = attack_damage(
            &BAKED.effects,
            &BAKED.named,
            &Enchantments::new(&held).expect("one level is sorted"),
            hit_by(case.victim, case.direct, "minecraft:player_attack"),
            6.0,
            &mut XoroshiroRandom::new(42),
            &mut PredicateScratch::default(),
        );
        assert_eq!(amount, 6.0 + case.added, "{case:?}");
    }

    let worn = |enchantment, slot, damage_type, protection| Worn {
        enchantment,
        slot,
        damage_type,
        protection,
    };
    let chest = EquipmentSlot::Chest;
    let melee = "minecraft:player_attack";
    for case in [
        worn("minecraft:protection", chest, melee, 4.0),
        worn("minecraft:protection", chest, "minecraft:out_of_world", 0.0),
        worn("minecraft:protection", EquipmentSlot::MainHand, melee, 0.0),
        worn("minecraft:fire_protection", chest, "minecraft:in_fire", 8.0),
        worn("minecraft:fire_protection", chest, melee, 0.0),
        worn(
            "minecraft:blast_protection",
            chest,
            "minecraft:explosion",
            8.0,
        ),
        worn("minecraft:blast_protection", chest, melee, 0.0),
        worn(
            "minecraft:projectile_protection",
            chest,
            "minecraft:arrow",
            8.0,
        ),
        worn("minecraft:projectile_protection", chest, melee, 0.0),
        worn(
            "minecraft:feather_falling",
            EquipmentSlot::Feet,
            "minecraft:fall",
            12.0,
        ),
        worn("minecraft:feather_falling", EquipmentSlot::Feet, melee, 0.0),
    ] {
        let held = level_of(case.enchantment);
        let held = Enchantments::new(&held).expect("one level is sorted");
        let protection = damage_protection(
            &BAKED.effects,
            &BAKED.named,
            [(case.slot, held)],
            hit_by(EntityType::Player, EntityType::Player, case.damage_type),
            &mut XoroshiroRandom::new(42),
            &mut PredicateScratch::default(),
        );
        assert_eq!(protection, case.protection, "{case:?}");
    }
}

#[derive(Clone, Copy, Debug)]
enum Answer {
    Thorns,
    Slowness,
    Nothing,
}

#[derive(Debug)]
struct Attacked {
    enchantment: &'static str,
    slot: EquipmentSlot,
    holder: PostAttackHolder,
    victim: EntityType,
    direct: EntityType,
    answer: Answer,
}

#[test]
fn ench_pst_007_the_shipped_enchantments_act_after_an_attack() {
    let thorns = |holder, answer| Attacked {
        enchantment: "minecraft:thorns",
        slot: EquipmentSlot::Chest,
        holder,
        victim: EntityType::Player,
        direct: EntityType::Player,
        answer,
    };
    let bane = |slot, holder, victim, direct, answer| Attacked {
        enchantment: "minecraft:bane_of_arthropods",
        slot,
        holder,
        victim,
        direct,
        answer,
    };
    let (player, spider) = (EntityType::Player, EntityType::Spider);
    let (hand, attacker) = (EquipmentSlot::MainHand, PostAttackHolder::Attacker);
    for case in [
        thorns(PostAttackHolder::Victim, Answer::Thorns),
        thorns(PostAttackHolder::Attacker, Answer::Nothing),
        bane(hand, attacker, spider, player, Answer::Slowness),
        bane(hand, attacker, EntityType::Zombie, player, Answer::Nothing),
        bane(hand, attacker, spider, EntityType::Arrow, Answer::Nothing),
        bane(
            EquipmentSlot::OffHand,
            attacker,
            spider,
            player,
            Answer::Nothing,
        ),
        bane(
            hand,
            PostAttackHolder::Victim,
            spider,
            player,
            Answer::Nothing,
        ),
    ] {
        let level = level_of(case.enchantment);
        let held = Enchantments::new(&level).expect("one level is sorted");
        let thorns_type = hit_by(case.victim, case.direct, "minecraft:thorns").damage_type;
        for seed in 0..64 {
            let mut actions = Vec::new();
            post_attack(
                &BAKED.effects,
                &BAKED.named,
                PostAttackStack {
                    enchantments: &held,
                    slot: case.slot,
                    holder: case.holder,
                },
                hit_by(case.victim, case.direct, "minecraft:player_attack"),
                &mut XoroshiroRandom::new(seed),
                &mut PredicateScratch::default(),
                |affected, action| actions.push((affected, action)),
            );
            let expected = match (case.answer, actions.first()) {
                (Answer::Nothing, _) => Vec::new(),
                (Answer::Thorns, Some(&(_, PostAttackAction::Damage { amount, .. }))) => {
                    assert!((1.0..=5.0).contains(&amount), "{case:?}: {amount}");
                    vec![
                        (
                            EffectSide::Attacker,
                            PostAttackAction::Damage {
                                amount,
                                damage_type: thorns_type,
                            },
                        ),
                        (EffectSide::Attacker, PostAttackAction::Wear { amount: 2 }),
                    ]
                }
                (Answer::Slowness, Some(&(_, PostAttackAction::Status { duration, .. }))) => {
                    assert!((30..=70).contains(&duration), "{case:?}: {duration}");
                    vec![(
                        EffectSide::Victim,
                        PostAttackAction::Status {
                            kind: MobEffect::Slowness,
                            duration,
                            amplifier: 3,
                        },
                    )]
                }
                _ => panic!("{case:?}: {actions:?}"),
            };
            assert_eq!(actions, expected, "{case:?}");
        }
    }
}
