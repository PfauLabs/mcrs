use std::num::NonZeroU8;

use glam::DVec3;
use mcrs_minecraft_data_value::DataValue;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_enchantment::EnchantmentLevel;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_environment_attribute::{AttributeType, AttributeValue, PlainValue};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_item_stack::{Damage, ItemStack};
use mcrs_minecraft_item_stack_fixtures::enchanted;
use mcrs_minecraft_location_predicate::BlockHost;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::{
    Condition, ConditionEvaluation, ContextParam, LootContext, LootInputs, ParamNotAllowed, Tool,
};
use mcrs_minecraft_loot_condition_bake::{ConditionBaker, ConditionProblem, ConditionRejection};
use mcrs_minecraft_loot_condition_file::ConditionFile;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_predicate::{DamageSource, PredicateScratch};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_registry_fixtures::{test_corpus, test_item_table};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::BlockStateId;
use serde::Deserialize;

use crate::fixture::loot_registries;
use crate::host::{Mob, Mobs};
use crate::number_provider::{VANILLA, inputs};

pub fn condition(json: &str) -> Condition {
    let items = test_item_table();
    let names = RegistryNames::new(loot_registries(), &items);
    let mut baker = ConditionBaker::new(&test_corpus().0.0, loot_registries(), &names, &VANILLA)
        .expect("the loot registries are declared");
    let file: ConditionFile = serde_json::from_str(json).expect(json);
    let baked = baker.condition(&file);
    assert_eq!(baked.report.problems, [], "{json}");
    baked.value
}

pub fn empty_context<'a>() -> LootContext<'a, ()> {
    LootContext::try_new(ContextKeySet::Empty).expect("a source key set")
}

fn passes(condition: &Condition, context: &LootContext<'_, ()>) -> bool {
    ConditionEvaluation::new(
        inputs(&VANILLA, context, &BlockHost::none()),
        &mut XoroshiroRandom::new(42),
        &mut PredicateScratch::default(),
    )
    .test(condition)
}

pub fn item(name: &str) -> Kind {
    let id = loot_registries()
        .entries::<Item>()
        .and_then(|items| items.by_name(ResourceLocation::read(name).ok()?))
        .expect("a vanilla item");
    Kind(id.number())
}

fn default_state(block: &str) -> BlockStateId {
    test_corpus()
        .0
        .0
        .block(block)
        .expect("a vanilla block")
        .default_state_id
}

fn loot_ctx_013_a_condition_reads_only_allowed_parameters() {
    let cases = [
        (
            r#"{"type": "minecraft:survives_explosion"}"#,
            ContextKeySet::Block,
            None,
        ),
        (
            r#"{"type": "minecraft:survives_explosion"}"#,
            ContextKeySet::Chest,
            Some(ContextParam::ExplosionRadius),
        ),
        (
            r#"{"type": "minecraft:match_tool"}"#,
            ContextKeySet::Entity,
            Some(ContextParam::Tool),
        ),
        (
            r#"{"type": "minecraft:location_check"}"#,
            ContextKeySet::Barter,
            Some(ContextParam::Origin),
        ),
        (
            r#"{"type": "minecraft:inverted", "term": {"type": "minecraft:match_block"}}"#,
            ContextKeySet::BlockUse,
            None,
        ),
        (
            r#"{"type": "minecraft:any_of", "terms": [{"type": "minecraft:random_chance", "chance": 0.5}, {"type": "minecraft:match_block"}]}"#,
            ContextKeySet::Fishing,
            Some(ContextParam::BlockState),
        ),
        (
            r#"{"type": "minecraft:random_chance", "chance": 0.5}"#,
            ContextKeySet::Empty,
            None,
        ),
    ];
    for (json, key_set, refused) in cases {
        let reads = condition(json).reads();
        let expected = refused.map_or(Ok(()), |param| Err(ParamNotAllowed { param, key_set }));
        assert_eq!(reads.check(key_set), expected, "{json}");
    }
}

fn a_condition_is_validated_against_the_key_set_of_the_node() {
    let cases = [
        (
            r#"{"type": "minecraft:entity_properties", "entity": "this"}"#,
            Ok(()),
        ),
        (
            r#"{"type": "minecraft:entity_properties", "entity": "attacker"}"#,
            Err(ConditionRejection::NotAllowed(ParamNotAllowed {
                param: ContextParam::AttackingEntity,
                key_set: ContextKeySet::CommandPredicate,
            })),
        ),
        (
            r#"{"type": "minecraft:killed_by_player"}"#,
            Err(ConditionRejection::NotAllowed(ParamNotAllowed {
                param: ContextParam::LastDamagePlayer,
                key_set: ContextKeySet::CommandPredicate,
            })),
        ),
        (
            r#"{"type": "minecraft:inverted", "term": "t:nope"}"#,
            Err(ConditionRejection::Unresolved(
                ConditionProblem::UnknownPredicate("t:nope".to_owned()),
            )),
        ),
    ];
    let items = test_item_table();
    let names = RegistryNames::new(loot_registries(), &items);
    for (json, expected) in cases {
        let mut baker =
            ConditionBaker::new(&test_corpus().0.0, loot_registries(), &names, &VANILLA)
                .expect("the loot registries are declared");
        let file: ConditionFile = serde_json::from_str(json).expect(json);
        assert_eq!(
            baker.validate(&file, ContextKeySet::CommandPredicate),
            expected,
            "{json}"
        );
    }
}

fn loot_cnd_a_condition_without_its_parameter() {
    let fresh = || XoroshiroRandom::new(42);
    let after_one_float = || {
        let mut random = fresh();
        random.next_f32();
        random
    };
    let cases = [
        (
            "LOOT-CND-009",
            r#"{"type": "minecraft:entity_properties", "entity": "this"}"#,
            true,
            fresh(),
        ),
        (
            "LOOT-CND-009",
            r#"{"type": "minecraft:entity_properties", "entity": "attacker"}"#,
            true,
            fresh(),
        ),
        (
            "LOOT-CND-004",
            r#"{"type": "minecraft:table_bonus", "enchantment": "minecraft:fortune", "chances": [0.0, 1.0]}"#,
            false,
            after_one_float(),
        ),
        (
            "LOOT-CND-007",
            r#"{"type": "minecraft:match_tool"}"#,
            false,
            fresh(),
        ),
    ];
    let context = empty_context();
    for (rule, json, passes, after) in cases {
        let mut random = fresh();
        let result = ConditionEvaluation::new(
            inputs(&VANILLA, &context, &BlockHost::none()),
            &mut random,
            &mut PredicateScratch::default(),
        )
        .test(&condition(json));
        assert_eq!(result, passes, "{rule}: {json}");
        assert_eq!(random, after, "{rule}: the draws of {json}");
    }
}

#[test]
fn reg_fld_006_the_decode_of_a_condition_is_strict_on_types() {
    let cases = [
        (r#"{"type": "minecraft:no_such_condition"}"#, false),
        (
            r#"{"type": "minecraft:survives_explosion", "zzz": 1}"#,
            true,
        ),
        (r#"{"type": "minecraft:match_tool", "zzz": 1}"#, true),
        (
            r#"{"type": "minecraft:entity_properties", "entity": "this", "predicate": {"zzz": 1}}"#,
            false,
        ),
        (
            r#"{"type": "minecraft:entity_properties", "entity": "this", "predicate": {"flags": {"zzz": 1}}}"#,
            true,
        ),
        (
            r#"{"type": "minecraft:match_block", "blocks": "minecraft:stone", "zzz": 1}"#,
            true,
        ),
        (
            r#"{"type": "minecraft:match_tool", "predicate": {"zzz": 1}}"#,
            true,
        ),
        (
            r#"{"type": "minecraft:match_tool", "predicate": {"predicates": {"minecraft:damage": {"durability": {"min": 1}, "zzz": 1}}}}"#,
            true,
        ),
        (
            r#"{"type": "minecraft:location_check", "predicate": {"block": {"zzz": 1}}}"#,
            true,
        ),
    ];
    for (json, decodes) in cases {
        let decoded = serde_json::from_str::<ConditionFile>(json);
        assert_eq!(decoded.is_ok(), decodes, "{json}: {decoded:?}");
    }
}

fn reg_fld_614_the_block_of_a_location_is_one_predicate() {
    let cases = [
        (
            r#"{"type": "minecraft:location_check", "predicate": {"block": {"blocks": "minecraft:stone"}}}"#,
            true,
        ),
        (
            r#"{"type": "minecraft:location_check", "predicate": {"block": [{"blocks": "minecraft:stone"}]}}"#,
            false,
        ),
    ];
    let items = test_item_table();
    let names = RegistryNames::new(loot_registries(), &items);
    for (json, accepted) in cases {
        let baked = serde_json::from_str::<ConditionFile>(json).map(|file| {
            ConditionBaker::new(&test_corpus().0.0, loot_registries(), &names, &VANILLA)
                .expect("the loot registries are declared")
                .condition(&file)
                .report
                .problems
        });
        assert_eq!(
            baked.as_ref().is_ok_and(Vec::is_empty),
            accepted,
            "{json}: {baked:?}"
        );
    }
}

fn an_unknown_block_of_a_location_is_named_in_the_problem() {
    let file: ConditionFile = serde_json::from_str(
        r#"{"type": "minecraft:location_check", "predicate": {"block": {"blocks": "minecraft:no_such_block"}}}"#,
    )
    .expect("the condition file decodes");
    let items = test_item_table();
    let names = RegistryNames::new(loot_registries(), &items);
    let problems = ConditionBaker::new(&test_corpus().0.0, loot_registries(), &names, &VANILLA)
        .expect("the loot registries are declared")
        .condition(&file)
        .report
        .problems;
    let text: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        text.iter()
            .any(|problem| problem.contains("minecraft:no_such_block")),
        "{text:?}"
    );
}

#[test]
fn reg_fld_719_720_a_value_and_a_range_decode_by_their_form() {
    let attribute = |name: &str, value: &str| {
        format!(
            r#"{{"type": "minecraft:environment_attribute_check", "attribute": "minecraft:{name}", "value": {value}}}"#
        )
    };
    let range = |test: &str| {
        format!(r#"{{"type": "minecraft:int_value_check", "value": 1, "test": {test}}}"#)
    };
    let cases = [
        (attribute("visual/fog_end_distance", "1"), true),
        (attribute("visual/fog_end_distance", "true"), false),
        (attribute("gameplay/water_evaporates", "true"), true),
        (attribute("gameplay/water_evaporates", "1"), false),
        (range(r#"{"type": "minecraft:constant", "value": 1}"#), true),
        (range(r#"{"min": 1}"#), true),
        (range(r#"{"type": "minecraft:not_a_provider"}"#), false),
        (
            range(r#"{"type": "minecraft:not_a_provider", "min": 1}"#),
            false,
        ),
    ];
    for (json, decodes) in cases {
        let decoded = serde_json::from_str::<ConditionFile>(&json);
        assert_eq!(decoded.is_ok(), decodes, "{json}: {decoded:?}");
    }
}

fn loot_cnd_006_match_block_reads_the_block_entity() {
    let match_chest = condition(
        r#"{"type": "minecraft:match_block", "blocks": "minecraft:chest", "nbt": "{CustomName: \"x\"}"}"#,
    );
    let mut named = NbtCompound::new();
    named.put_string("CustomName", "x".to_owned());
    let unnamed = NbtCompound::new();
    let chest = default_state("minecraft:chest");
    let stone = default_state("minecraft:stone");
    let cases = [
        (Some(chest), Some(&named), true),
        (Some(chest), Some(&unnamed), false),
        (Some(chest), None, false),
        (Some(stone), Some(&named), false),
        (None, Some(&named), false),
    ];
    for (state, block_entity, expected) in cases {
        let mut context = empty_context();
        context.block_state = state;
        context.block_entity = block_entity;
        assert_eq!(
            passes(&match_chest, &context),
            expected,
            "{state:?} {block_entity:?}"
        );
    }
}

fn loot_cnd_007_match_tool_matches_components() {
    let worn_pickaxe = condition(
        r#"{"type": "minecraft:match_tool", "predicate": {"items": "minecraft:diamond_pickaxe", "components": {"minecraft:damage": 3}}}"#,
    );
    let pickaxe = ItemStack::new(
        item("minecraft:diamond_pickaxe"),
        Count::new(1).expect("a count of 1"),
    );
    let worn = pickaxe
        .clone()
        .set_typed(Damage(3), &NoNames, &test_item_table())
        .expect("a damage in range");
    let cases = [
        (Some(Tool::Stack(&worn)), true),
        (Some(Tool::Stack(&pickaxe)), false),
        (Some(Tool::Empty), false),
        (None, false),
    ];
    for (tool, expected) in cases {
        let mut context = empty_context();
        context.tool = tool;
        assert_eq!(passes(&worn_pickaxe, &context), expected, "{tool:?}");
    }
}

fn loot_cnd_009_entity_properties_tests_its_target() {
    let any_this = r#"{"type": "minecraft:entity_properties", "entity": "this", "predicate": {}}"#;
    let any_attacker =
        r#"{"type": "minecraft:entity_properties", "entity": "attacker", "predicate": {}}"#;
    let pig = |target: &str| {
        format!(
            r#"{{"type": "minecraft:entity_properties", "entity": "{target}", "predicate": {{"entity_type": "minecraft:pig"}}}}"#
        )
    };
    let cases = [
        (any_this.to_owned(), Some(Mob::Pig), None, true),
        (any_this.to_owned(), None, Some(Mob::Pig), false),
        (any_attacker.to_owned(), None, Some(Mob::Pig), true),
        (any_attacker.to_owned(), Some(Mob::Pig), None, false),
        (pig("this"), Some(Mob::Pig), None, true),
        (pig("this"), Some(Mob::Zombie), None, false),
        (pig("this"), Some(Mob::Zombie), Some(Mob::Pig), false),
        (pig("attacker"), Some(Mob::Zombie), Some(Mob::Pig), true),
        (pig("attacker"), Some(Mob::Pig), Some(Mob::Zombie), false),
    ];
    for (json, this, attacker, expected) in cases {
        let mut context = mob_context();
        context.this_entity = this;
        context.attacking_entity = attacker;
        let (passed, _) = mob_test(&condition(&json), &context, &Mobs::default());
        assert_eq!(passed, expected, "{json} {this:?} {attacker:?}");
    }
}

fn mob_context<'a>() -> LootContext<'a, Mob> {
    LootContext::try_new(ContextKeySet::Empty).expect("a source key set")
}

fn mob_test(
    condition: &Condition,
    context: &LootContext<'_, Mob>,
    host: &Mobs<'_>,
) -> (bool, XoroshiroRandom) {
    let mut random = fresh();
    let inputs = LootInputs {
        named: &VANILLA,
        context,
        world: host,
    };
    let passed = ConditionEvaluation::new(inputs, &mut random, &mut PredicateScratch::default())
        .test(condition);
    (passed, random)
}

const INT_DRAW: &str = r#"{"type": "minecraft:binomial", "n": 1, "p": 0.0}"#;

const FLOAT_DRAW: &str = r#"{"type": "minecraft:uniform", "min": 0.0, "max": 1.0}"#;

fn fresh() -> XoroshiroRandom {
    XoroshiroRandom::new(42)
}

fn after_floats(count: usize) -> XoroshiroRandom {
    let mut random = fresh();
    for _ in 0..count {
        random.next_f32();
    }
    random
}

fn enchanted_sword(enchantment: &str, level: u8) -> ItemStack {
    let id: Id<Enchantment> = loot_registries()
        .entries::<Enchantment>()
        .and_then(|entries| entries.by_name(ResourceLocation::read(enchantment).ok()?))
        .expect("a vanilla enchantment");
    let enchantment = EnchantmentLevel {
        enchantment: id,
        level: NonZeroU8::new(level).expect("a level above 0"),
    };
    enchanted(
        ItemStack::new(
            item("minecraft:iron_sword"),
            Count::new(1).expect("a count of 1"),
        ),
        &[enchantment],
        &NoNames,
        &test_item_table(),
    )
    .expect("sorted levels in range")
}

fn loot_cnd_010_the_chance_follows_the_level_on_the_attacker() {
    let bonus = |enchantment: &str| {
        condition(&format!(
            r#"{{"type": "minecraft:random_chance_with_enchanted_bonus", "enchantment": "{enchantment}", "unenchanted_chance": 0.0, "enchanted_chance": {{"type": "minecraft:linear", "base": -1.0, "per_level_above_first": 2.0}}}}"#
        ))
    };
    let looting = bonus("minecraft:looting");
    let protection = bonus("minecraft:protection");
    let first = enchanted_sword("minecraft:looting", 1);
    let second = enchanted_sword("minecraft:looting", 2);
    let protected = enchanted_sword("minecraft:protection", 2);
    let plain = ItemStack::new(
        item("minecraft:iron_sword"),
        Count::new(1).expect("a count of 1"),
    );
    let cases = [
        (&looting, None, Some(&second), false),
        (&looting, Some(Mob::Zombie), None, false),
        (&looting, Some(Mob::Zombie), Some(&plain), false),
        (&looting, Some(Mob::Zombie), Some(&first), false),
        (&looting, Some(Mob::Zombie), Some(&second), true),
        (&looting, Some(Mob::Arrow), Some(&second), false),
        (&protection, Some(Mob::Zombie), Some(&protected), false),
    ];
    for (bonus, attacker, weapon, expected) in cases {
        let mut context = mob_context();
        context.attacking_entity = attacker;
        let host = Mobs {
            weapon,
            ..Mobs::default()
        };
        let result = mob_test(bonus, &context, &host);
        assert_eq!(
            result,
            (expected, after_floats(1)),
            "{attacker:?} {weapon:?}"
        );
    }
}

fn loot_cnd_011_018_a_condition_on_one_parameter() {
    let killed = r#"{"type": "minecraft:killed_by_player"}"#;
    let active = r#"{"type": "minecraft:enchantment_active_check", "active": true}"#;
    let inactive = r#"{"type": "minecraft:enchantment_active_check", "active": false}"#;
    let cases = [
        (killed, None, None, false),
        (killed, Some(Mob::Zombie), None, true),
        (active, None, None, false),
        (active, None, Some(true), true),
        (active, None, Some(false), false),
        (inactive, None, Some(false), true),
        (inactive, None, None, false),
    ];
    for (json, player, enchantment_active, expected) in cases {
        let mut context = mob_context();
        context.last_damage_player = player;
        context.enchantment_active = enchantment_active;
        let result = mob_test(&condition(json), &context, &Mobs::default());
        assert_eq!(
            result,
            (expected, fresh()),
            "{json} {player:?} {enchantment_active:?}"
        );
    }
}

fn loot_cnd_012_entity_scores_stop_at_the_first_failure() {
    let scores = |entity: &str, scores: &str| {
        format!(
            r#"{{"type": "minecraft:entity_scores", "entity": "{entity}", "scores": {scores}}}"#
        )
    };
    let draw = format!(r#"{{"min": {INT_DRAW}}}"#);
    let cases = [
        (scores("this", "{}"), None, false, 0),
        (scores("this", "{}"), Some(Mob::Pig), true, 0),
        (
            scores("this", r#"{"kills": 5}"#),
            Some(Mob::Zombie),
            true,
            0,
        ),
        (
            scores("this", r#"{"kills": {"min": 3, "max": 5}}"#),
            Some(Mob::Zombie),
            true,
            0,
        ),
        (
            scores("this", r#"{"kills": {"min": 6}}"#),
            Some(Mob::Zombie),
            false,
            0,
        ),
        (
            scores("this", r#"{"kills": {"min": 3}}"#),
            Some(Mob::Pig),
            false,
            0,
        ),
        (
            scores("this", r#"{"missing": {}}"#),
            Some(Mob::Zombie),
            false,
            0,
        ),
        (
            scores("attacker", r#"{"kills": 5}"#),
            Some(Mob::Zombie),
            false,
            0,
        ),
        (
            scores("this", &format!(r#"{{"kills": {draw}}}"#)),
            Some(Mob::Zombie),
            true,
            1,
        ),
        (
            scores(
                "this",
                &format!(r#"{{"deaths": {{"min": 2}}, "kills": {draw}}}"#),
            ),
            Some(Mob::Zombie),
            false,
            0,
        ),
        (
            scores(
                "this",
                &format!(r#"{{"kills": {draw}, "deaths": {{"min": 2}}}}"#),
            ),
            Some(Mob::Zombie),
            false,
            1,
        ),
    ];
    let host = Mobs {
        scores: &[(Mob::Zombie, "kills", 5), (Mob::Zombie, "deaths", 1)],
        ..Mobs::default()
    };
    for (json, this, expected, draws) in cases {
        let mut context = mob_context();
        context.this_entity = this;
        let result = mob_test(&condition(&json), &context, &host);
        assert_eq!(result, (expected, after_floats(draws)), "{json} {this:?}");
    }
}

fn loot_cnd_013_damage_source_properties_tests_the_source() {
    let check =
        |predicate: &str| format!(r#"{{"type": "minecraft:damage_source_properties"{predicate}}}"#);
    let zombie_source =
        check(r#", "predicate": {"source_entity": {"entity_type": "minecraft:zombie"}}"#);
    let pig_source = check(r#", "predicate": {"source_entity": {"entity_type": "minecraft:pig"}}"#);
    let arrow_direct =
        check(r#", "predicate": {"direct_entity": {"entity_type": "minecraft:arrow"}}"#);
    let arrow = damage_type("minecraft:arrow");
    let shot = Some(DamageSource {
        damage_type: arrow,
        direct_entity: Some(Mob::Arrow),
        causing_entity: Some(Mob::Zombie),
    });
    let cases = [
        (check(""), shot, Some(DVec3::ZERO), true),
        (check(""), None, Some(DVec3::ZERO), false),
        (check(""), shot, None, false),
        (zombie_source.clone(), shot, Some(DVec3::ZERO), true),
        (zombie_source, shot, None, false),
        (pig_source, shot, Some(DVec3::ZERO), false),
        (arrow_direct, shot, Some(DVec3::ZERO), true),
    ];
    for (json, source, origin, expected) in cases {
        let mut context = mob_context();
        context.damage_source = source;
        context.origin = origin;
        let result = mob_test(&condition(&json), &context, &Mobs::default());
        assert_eq!(result, (expected, fresh()), "{json} {source:?} {origin:?}");
    }
}

fn damage_type(name: &str) -> Id<DamageType> {
    loot_registries()
        .entries::<DamageType>()
        .and_then(|entries| entries.by_name(ResourceLocation::read(name).ok()?))
        .expect("a vanilla damage type")
}

fn loot_cnd_014_weather_check_compares_each_present_field() {
    let check = |fields: &str| format!(r#"{{"type": "minecraft:weather_check"{fields}}}"#);
    let raining = check(r#", "raining": true"#);
    let dry = check(r#", "raining": false"#);
    let thundering = check(r#", "thundering": true"#);
    let calm = check(r#", "raining": true, "thundering": false"#);
    let level = |rain, thunder| Some(WeatherLevel { rain, thunder });
    let below = f32::from_bits(0.2f32.to_bits() - 1);
    let cases = [
        (check(""), None, true),
        (raining.clone(), None, false),
        (dry.clone(), None, true),
        (raining.clone(), level(below, 0.0), false),
        (raining, level(0.2, 0.0), true),
        (dry, level(0.25, 0.0), false),
        (thundering.clone(), level(1.0, 0.95), true),
        (thundering.clone(), level(0.9, 1.0), false),
        (thundering, level(0.0, 1.0), false),
        (calm.clone(), level(1.0, 0.5), true),
        (calm, level(1.0, 1.0), false),
    ];
    for (json, weather, expected) in cases {
        let host = Mobs {
            weather,
            ..Mobs::default()
        };
        let result = mob_test(&condition(&json), &mob_context(), &host);
        assert_eq!(result, (expected, fresh()), "{json} {weather:?}");
    }
}

#[test]
fn loot_cnd_014_flags_decode_from_the_number_tags_of_nbt() {
    let cases = [
        ("minecraft:weather_check", "raining", NbtTag::Byte(1), true),
        (
            "minecraft:weather_check",
            "thundering",
            NbtTag::Byte(0),
            false,
        ),
        (
            "minecraft:enchantment_active_check",
            "active",
            NbtTag::Byte(1),
            true,
        ),
        (
            "minecraft:weather_check",
            "raining",
            NbtTag::Float(2.5),
            true,
        ),
        (
            "minecraft:weather_check",
            "raining",
            NbtTag::Double(0.0001),
            true,
        ),
        (
            "minecraft:weather_check",
            "raining",
            NbtTag::Double(0.0),
            false,
        ),
    ];
    for (kind, field, value, expected) in cases {
        let tag = NbtTag::Compound(NbtCompound::from_iter([
            ("type".to_owned(), kind.into()),
            (field.to_owned(), value),
        ]));
        let decoded = from_tag::<ConditionFile>(tag.clone()).ok();
        let json = format!(r#"{{"type": "{kind}", "{field}": {expected}}}"#);
        let same = serde_json::from_str::<ConditionFile>(&json).ok();
        assert_eq!(decoded, same, "{tag:?}");
        assert!(decoded.is_some(), "{tag:?}");
        let chance = NbtTag::Compound(NbtCompound::from_iter([
            ("type".to_owned(), "minecraft:conditional".into()),
            ("condition".to_owned(), tag),
            ("on_true".to_owned(), NbtTag::Int(1)),
            ("on_false".to_owned(), NbtTag::Int(0)),
        ]));
        let nested = NbtTag::Compound(NbtCompound::from_iter([
            ("type".to_owned(), "minecraft:random_chance".into()),
            ("chance".to_owned(), chance),
        ]));
        let decoded: Result<ConditionFile, _> = from_tag(nested);
        assert!(decoded.is_ok(), "{kind} {field}: {decoded:?}");
    }
}

fn loot_cnd_015_time_check_tests_the_ticks_of_the_clock() {
    let check = |period: &str, value: &str| {
        format!(
            r#"{{"type": "minecraft:time_check", "clock": "minecraft:overworld"{period}, "value": {value}}}"#
        )
    };
    let day = r#", "period": 24000"#;
    let cases = [
        (check("", "0"), None, true, 0),
        (check("", r#"{"min": 1}"#), None, false, 0),
        (check(day, r#"{"min": 13000}"#), Some(37_000), true, 0),
        (check(day, r#"{"min": 13000}"#), Some(36_000), false, 0),
        (check(day, "-1"), Some(-1), true, 0),
        (check(day, r#"{"min": 0}"#), Some(-24_001), false, 0),
        (check("", "5"), Some((1 << 32) + 5), true, 0),
        (check("", "-1"), Some(u32::MAX.into()), true, 0),
        (
            check("", &format!(r#"{{"min": {INT_DRAW}}}"#)),
            Some(7),
            true,
            1,
        ),
    ];
    for (json, clock, expected, draws) in cases {
        let host = Mobs {
            clock,
            ..Mobs::default()
        };
        let result = mob_test(&condition(&json), &mob_context(), &host);
        assert_eq!(result, (expected, after_floats(draws)), "{json} {clock:?}");
    }
}

fn loot_cnd_016_017_a_value_check_reads_in_order() {
    let int = |value: &str, test: &str| {
        format!(r#"{{"type": "minecraft:int_value_check", "value": {value}, "test": {test}}}"#)
    };
    let float = |value: &str, test: &str| {
        format!(r#"{{"type": "minecraft:float_value_check", "value": {value}, "test": {test}}}"#)
    };
    let bounds = |min: &str, max: &str| format!(r#"{{"min": {min}, "max": {max}}}"#);
    let cases = [
        (int("3", r#"{"min": 1, "max": 5}"#), true, 0),
        (int("3", "3"), true, 0),
        (int("3", "4"), false, 0),
        (int("3", r#"{"min": 4}"#), false, 0),
        (int("3", r#"{"max": 2}"#), false, 0),
        (int(INT_DRAW, "{}"), true, 0),
        (int(INT_DRAW, r#"{"min": 0}"#), true, 1),
        (int("3", &bounds("4", INT_DRAW)), false, 0),
        (int("3", &bounds("1", INT_DRAW)), false, 1),
        (int("3", &bounds(INT_DRAW, "5")), true, 1),
        (float("0.5", r#"{"min": 0.25, "max": 0.75}"#), true, 0),
        (float("0.5", r#"{"max": 0.25}"#), false, 0),
        (float("0.5", "0.5"), true, 0),
        (float(FLOAT_DRAW, "{}"), true, 0),
        (float(FLOAT_DRAW, r#"{"max": 1.0}"#), true, 1),
        (float("-1.0", &bounds(FLOAT_DRAW, FLOAT_DRAW)), false, 1),
        (float("2.0", &bounds(FLOAT_DRAW, FLOAT_DRAW)), false, 2),
    ];
    for (json, expected, draws) in cases {
        let result = mob_test(&condition(&json), &mob_context(), &Mobs::default());
        assert_eq!(result, (expected, after_floats(draws)), "{json}");
    }
}

fn loot_cnd_019_environment_attribute_check_reads_by_position() {
    let check = |attribute: &str, value: &str| {
        format!(
            r#"{{"type": "minecraft:environment_attribute_check", "attribute": "minecraft:{attribute}", "value": {value}}}"#
        )
    };
    let fog = |value: &str| check("visual/fog_end_distance", value);
    let fog_start = |value: &str| check("visual/fog_start_distance", value);
    let fast_lava = |value: &str| check("gameplay/fast_lava", value);
    let at = Some(DVec3::new(0.5, 64.5, 0.5));
    let at_origin = [(at, AttributeValue::Plain(PlainValue::Float(8.0)))];
    let in_dimension = [(None, AttributeValue::Plain(PlainValue::Float(8.0)))];
    let negative_zero = [(at, AttributeValue::Plain(PlainValue::Float(-0.0)))];
    let zero = [(at, AttributeValue::Plain(PlainValue::Float(0.0)))];
    let lava_in_dimension = [(None, AttributeValue::Plain(PlainValue::Boolean(true)))];
    let ash = |probability: f32| {
        let particle = NbtCompound::from_iter([("type".to_owned(), "minecraft:ash".into())]);
        let entry = NbtCompound::from_iter([
            ("particle".to_owned(), particle.into()),
            ("probability".to_owned(), probability.into()),
        ]);
        let list = NbtTag::List(vec![entry.into()]);
        let list = DataValue::deserialize(TagDeserializer(&list)).expect("a list");
        let mut value = AttributeValue::read(AttributeType::AmbientParticles, list.as_ref())
            .expect("an ambient particle");
        if let AttributeValue::AmbientParticles(particles) = &mut value {
            for particle in particles {
                particle.probability = probability;
            }
        }
        value
    };
    let ash_negative_zero = [(at, ash(-0.0))];
    let particles = check(
        "visual/ambient_particles",
        r#"[{"particle": {"type": "minecraft:ash"}, "probability": 0.0}]"#,
    );
    let bed_rule = check(
        "gameplay/bed_rule",
        r#"{"can_sleep": "when_dark", "can_set_spawn": "always", "error_message": {"translate": "block.minecraft.bed.no_sleep"}}"#,
    );
    let cases: [(String, &[_], _, _); 13] = [
        (fog("8.0"), &at_origin, at, true),
        (fog("8.0"), &at_origin, None, false),
        (fog("1024.0"), &at_origin, None, true),
        (fog("8.0"), &in_dimension, at, false),
        (fog_start("0.0"), &negative_zero, at, false),
        (fog_start("-0.0"), &negative_zero, at, true),
        (fog_start("-0.0"), &zero, at, false),
        (particles, &ash_negative_zero, at, false),
        (bed_rule.clone(), &[], None, true),
        (bed_rule.replace("when_dark", "never"), &[], None, false),
        (fast_lava("true"), &lava_in_dimension, at, true),
        (fast_lava("true"), &[], at, false),
        (fast_lava("false"), &[], None, true),
    ];
    for (json, environment, origin, expected) in cases {
        let mut context = mob_context();
        context.origin = origin;
        let host = Mobs {
            environment,
            ..Mobs::default()
        };
        let result = mob_test(&condition(&json), &context, &host);
        assert_eq!(
            result,
            (expected, fresh()),
            "{json} {environment:?} {origin:?}"
        );
    }
}

#[test]
fn conditions_validate_and_test_against_the_vanilla_registries() {
    loot_ctx_013_a_condition_reads_only_allowed_parameters();
    a_condition_is_validated_against_the_key_set_of_the_node();
    loot_cnd_a_condition_without_its_parameter();
    reg_fld_614_the_block_of_a_location_is_one_predicate();
    an_unknown_block_of_a_location_is_named_in_the_problem();
    loot_cnd_006_match_block_reads_the_block_entity();
    loot_cnd_007_match_tool_matches_components();
    loot_cnd_009_entity_properties_tests_its_target();
    loot_cnd_010_the_chance_follows_the_level_on_the_attacker();
    loot_cnd_011_018_a_condition_on_one_parameter();
    loot_cnd_012_entity_scores_stop_at_the_first_failure();
    loot_cnd_013_damage_source_properties_tests_the_source();
    loot_cnd_014_weather_check_compares_each_present_field();
    loot_cnd_015_time_check_tests_the_ticks_of_the_clock();
    loot_cnd_016_017_a_value_check_reads_in_order();
    loot_cnd_019_environment_attribute_check_reads_by_position();
}
