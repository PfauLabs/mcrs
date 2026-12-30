use std::iter;
use std::sync::LazyLock;

use glam::DVec3;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::{
    AttributeModifier, AttributeModifiers, ModifierDisplay, SlotGroup,
};
use mcrs_minecraft_item_shape::{Holds, NoNames, TextTape};
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::SavedError;
use mcrs_minecraft_item_stack::{Damage, ItemStack};
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_location_predicate::BlockHost;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_loot_condition::{
    ContextParam, LootContext, LootInputs, LootWorld, ParamNotAllowed, between, bounded,
};
use mcrs_minecraft_loot_table::{BakedLoot, LootScratch};
use mcrs_minecraft_loot_table_bake::{
    IssueOwner, LootIssue, LootProblem, LootTableFile, add_loot_tables, bake_loot_tables,
};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_predicate::DamageSource;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_registry_fixtures::{
    load_registries, test_additions, test_item_table, test_packs,
};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;

use crate::fixture::{
    Around, blocks, context, exact_stacks, item, loot_registries, state, stream, tool,
};
use crate::loot_tables::{ADDED, added_table};

fn stack(name: &str, count: u8) -> ItemStack {
    ItemStack::new(item(name), Count::new(count).expect("a count above 0"))
}

pub fn loot_mod_count_damage_enchant_modifiers_give_stacks_without_draws() {
    let sword = || stack("minecraft:iron_sword", 1);
    let cases: [(&str, Vec<Option<ItemStack>>); 10] = [
        (
            "m:limit_min_above_max",
            vec![Some(stack("minecraft:stick", 3))],
        ),
        ("m:empty_then_add", vec![Some(sword()), Some(sword())]),
        (
            "m:failed_condition",
            vec![Some(stack("minecraft:stick", 1))],
        ),
        ("m:discard", vec![None]),
        (
            "m:set_item",
            vec![Some({
                let mut stick =
                    tool("minecraft:iron_sword", &[("minecraft:sharpness", 2)]).into_template();
                stick.kind = item("minecraft:stick");
                stick.count = Count::new(3).expect("a count above 0");
                ItemStack::normalize(stick, &test_item_table())
            })],
        ),
        (
            "m:damage_add",
            vec![Some(
                sword()
                    .set_typed(Damage(62), &NoNames, &test_item_table())
                    .expect("a damage in range"),
            )],
        ),
        (
            "m:enchantments",
            vec![Some(tool(
                "minecraft:iron_sword",
                &[("minecraft:sharpness", 5)],
            ))],
        ),
        (
            "m:no_compatible_enchantment",
            vec![Some(stack("minecraft:stick", 1))],
        ),
        ("m:full_durability", vec![Some(sword())]),
        ("m:enchantment_level_zero", vec![Some(sword())]),
    ];
    for (name, expected) in cases {
        let table = added_table(name);
        let mut random = stream(&ADDED.1.tables, table, 0);
        let mut stacks = Vec::new();
        ADDED
            .1
            .tables
            .roll(
                table,
                LootInputs {
                    named: &ADDED.1.named,
                    context: &context(state("minecraft:stone", &[]), None),
                    world: &BlockHost::none(),
                },
                &mut random,
                &mut LootScratch::new(),
                &mut stacks,
            )
            .expect("a block context");
        assert_eq!(random, stream(&ADDED.1.tables, table, 0), "{name}");
        assert!(exact_stacks(&stacks, &expected), "{name}");
    }
}

fn table_with(modifier: &str) -> String {
    format!(
        r#"{{"pools": [{{"rolls": 1, "entries": [{{"type": "minecraft:item", "name": "minecraft:stick"}}]}}],
         "modifier": {modifier}}}"#
    )
}

fn bonus(rest: &str) -> String {
    format!(r#"{{"type": "minecraft:apply_bonus", "enchantment": "minecraft:fortune", {rest}}}"#)
}

fn attribute(slot: &str) -> String {
    format!(
        r#"{{"type": "minecraft:set_attributes", "modifiers": [{{"attribute": "minecraft:armor",
         "id": "t:armor", "amount": 1, "operation": "add_value", "slot": {slot}}}]}}"#
    )
}

fn strict_decode_cases() -> Vec<(String, bool)> {
    vec![
        (r#"{"type": "minecraft:nothing"}"#.to_owned(), false),
        (bonus(r#""formula": "minecraft:ore_drops""#), true),
        (
            bonus(r#""formula": "minecraft:ore_drops", "parameters": {}"#),
            true,
        ),
        (
            bonus(r#""formula": "minecraft:uniform_bonus_count""#),
            false,
        ),
        (
            bonus(
                r#""formula": "minecraft:uniform_bonus_count", "parameters": {"bonusMultiplier": 1}"#,
            ),
            true,
        ),
        (
            bonus(
                r#""formula": "minecraft:binomial_with_bonus_count", "parameters": {"extra": 3}"#,
            ),
            false,
        ),
        (
            bonus(
                r#""formula": "minecraft:binomial_with_bonus_count", "parameters": {"probability": 0.5}"#,
            ),
            false,
        ),
        (
            bonus(
                r#""formula": "minecraft:binomial_with_bonus_count", "parameters": {"extra": 3, "probability": 0.5}"#,
            ),
            true,
        ),
        (
            r#"{"type": "minecraft:set_book_cover", "generation": 3}"#.to_owned(),
            true,
        ),
        (
            r#"{"type": "minecraft:set_book_cover", "generation": 4}"#.to_owned(),
            false,
        ),
        (attribute(r#""head""#), true),
        (attribute("[]"), false),
        (
            r#"{"type": "minecraft:set_custom_model_data",
             "colors": {"mode": "append", "values": [[1.0, 0.0, 0.0], 7]}}"#
                .to_owned(),
            true,
        ),
        (
            r#"{"type": "minecraft:set_fireworks",
             "explosions": {"mode": "replace_all", "values": [false]}}"#
                .to_owned(),
            false,
        ),
        (
            r#"{"type": "minecraft:set_writable_book_pages", "mode": "append", "pages": [false]}"#
                .to_owned(),
            false,
        ),
        (
            format!(
                r#"{{"type": "minecraft:set_book_cover", "title": "{}"}}"#,
                "\u{1F600}".repeat(17)
            ),
            false,
        ),
        (
            format!(
                r#"{{"type": "minecraft:set_book_cover", "title": "{}"}}"#,
                "a".repeat(32)
            ),
            true,
        ),
    ]
}

fn shaped_value_decode_cases() -> Vec<(String, bool)> {
    vec![
        (
            r#"{"type": "minecraft:set_fireworks",
             "explosions": {"mode": "replace_all", "values": [{"shape": "star", "colors": [1, 2]}]}}"#
                .to_owned(),
            true,
        ),
        (
            r#"{"type": "minecraft:set_writable_book_pages", "mode": "append", "pages": ["a page"]}"#
                .to_owned(),
            true,
        ),
        (
            r#"{"type": "minecraft:set_written_book_pages", "mode": "append",
             "pages": [{"text": "a", "hover_event": {"action": "show_text", "value": "b"}}]}"#
                .to_owned(),
            true,
        ),
        (
            r#"{"type": "minecraft:set_written_book_pages", "mode": "append",
             "pages": [{"text": "a",
                        "hover_event": {"action": "show_item", "id": "minecraft:stone"}}]}"#
                .to_owned(),
            true,
        ),
        (
            r#"{"type": "minecraft:set_custom_data", "tag": "{a: 1b}"}"#.to_owned(),
            true,
        ),
        (
            r#"{"type": "minecraft:set_custom_data", "tag": 7}"#.to_owned(),
            false,
        ),
        (
            r#"{"type": "minecraft:set_written_book_pages", "mode": "append",
             "pages": [{"text": "a", "bold": true}]}"#
                .to_owned(),
            true,
        ),
        (
            r#"{"type": "minecraft:set_written_book_pages", "mode": "append",
             "pages": [{"text": "a", "bold": 1}]}"#
                .to_owned(),
            false,
        ),
    ]
}

#[test]
fn reg_fld_741_a_modifier_outside_its_rule_fails_the_decode() {
    let cases = strict_decode_cases()
        .into_iter()
        .chain(shaped_value_decode_cases());
    for (modifier, decodes) in cases {
        assert_eq!(
            serde_json::from_str::<LootTableFile>(&table_with(&modifier)).is_ok(),
            decodes,
            "{modifier}"
        );
    }
}

fn named_files() -> [(&'static str, String); 15] {
    [
        (
            "item_modifier/three",
            r#"{"type": "minecraft:set_count", "count": 3}"#.to_owned(),
        ),
        (
            "item_modifier/plus_one",
            r#"{"type": "minecraft:set_count", "count": 1, "add": true}"#.to_owned(),
        ),
        (
            "item_modifier/via",
            r#"["n:three", "n:plus_one"]"#.to_owned(),
        ),
        ("item_modifier/loop_a", r#""n:loop_b""#.to_owned()),
        ("item_modifier/loop_b", r#"["n:loop_a"]"#.to_owned()),
        ("item_modifier/bad", r#"["n:missing"]"#.to_owned()),
        (
            "item_modifier/refill",
            r#"{"type": "minecraft:modify_contents", "component": "minecraft:container",
             "modifier": "n:nowhere"}"#
                .to_owned(),
        ),
        (
            "item_modifier/fill",
            r#"{"type": "minecraft:set_contents", "component": "minecraft:container",
             "entries": [{"type": "minecraft:loot_table", "value": "n:filled"}]}"#
                .to_owned(),
        ),
        ("loot_table/filled", stick_with(r#""n:fill""#)),
        (
            "item_modifier/looting",
            r#"{"type": "minecraft:enchanted_count_increase", "enchantment": "minecraft:looting",
             "count": 1}"#
                .to_owned(),
        ),
        (
            "loot_table/block_looting",
            r#"{"type": "minecraft:block", "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item",
             "name": "minecraft:stick", "modifier": "n:looting"}]}]}"#
                .to_owned(),
        ),
        (
            "tags/item_modifier/both",
            r#"{"values": ["n:three", "n:plus_one"]}"#.to_owned(),
        ),
        ("loot_table/keyed", stick_with(r#""n:via""#)),
        ("loot_table/tagged", stick_with(r##""#n:both""##)),
        (
            "loot_table/in_sequence",
            stick_with(r#"{"type": "minecraft:sequence", "functions": "n:three"}"#),
        ),
    ]
}

fn stick_with(modifier: &str) -> String {
    format!(
        r#"{{"pools": [{{"rolls": 1, "entries": [{{"type": "minecraft:item",
         "name": "minecraft:stick", "modifier": {modifier}}}]}}]}}"#
    )
}

fn modifier_chain(chain: &str, modifiers: usize) -> Vec<(String, String)> {
    let table = format!(
        r#"{{"pools": [{{"rolls": 1, "modifier": "n:{chain}/0",
         "entries": [{{"type": "minecraft:item", "name": "minecraft:stick"}}]}}]}}"#
    );
    let links = (0..modifiers).map(|link| {
        let text = if link + 1 == modifiers {
            r#"{"type": "minecraft:set_count", "count": 5}"#.to_owned()
        } else {
            format!(r#""n:{chain}/{}""#, link + 1)
        };
        (format!("data/n/item_modifier/{chain}/{link}.json"), text)
    });
    iter::once((format!("data/n/loot_table/{chain}.json"), table))
        .chain(links)
        .collect()
}

const COMPONENT_VALUES: [(&str, &str); 6] = [
    (
        "known_pattern",
        r#"{"type": "minecraft:set_banner_pattern", "append": true,
         "patterns": [{"pattern": "minecraft:stripe_bottom", "color": "red"}]}"#,
    ),
    (
        "unknown_pattern",
        r#"{"type": "minecraft:set_banner_pattern", "append": true,
         "patterns": [{"pattern": "minecraft:no_such_pattern", "color": "red"}]}"#,
    ),
    (
        "bad_colour",
        r#"{"type": "minecraft:set_banner_pattern", "append": false,
         "patterns": [{"pattern": "minecraft:stripe_bottom", "color": "no_such_colour"}]}"#,
    ),
    (
        "valid_patch",
        r#"{"type": "minecraft:set_components",
         "components": {"minecraft:damage": 2, "!minecraft:lore": {}}}"#,
    ),
    (
        "unknown_enchantment",
        r#"{"type": "minecraft:set_components",
         "components": {"minecraft:enchantments": {"minecraft:no_such_enchantment": 1}}}"#,
    ),
    (
        "repeated_key",
        r#"{"type": "minecraft:set_components",
         "components": {"minecraft:damage": 1, "damage": 2}}"#,
    ),
];

static NAMED: LazyLock<(Registries, BakedLoot, Vec<LootIssue>)> = LazyLock::new(|| {
    let mut additions = test_additions();
    add_loot_tables(&mut additions);
    let tables = [
        ("filtered", FILTERED.to_owned()),
        ("looting", looting(CONSTANT_HALF, 0)),
        ("looting_limit", looting(CONSTANT_HALF, 2)),
        ("looting_uniform", looting(UNIFORM, 0)),
        ("attributes", ATTRIBUTES.to_owned()),
    ];
    let files = named_files()
        .into_iter()
        .map(|(path, text)| (format!("data/n/{path}.json"), text))
        .chain(tables.map(|(name, text)| (format!("data/n/loot_table/{name}.json"), text)))
        .chain(modifier_chain("fit", 63))
        .chain(modifier_chain("over", 64))
        .chain(
            COMPONENT_VALUES
                .map(|(name, text)| (format!("data/v/item_modifier/{name}.json"), text.to_owned())),
        );
    for (path, text) in files {
        additions.files.insert("n", path, text);
    }
    additions.embedded_packs.push("n".to_owned());
    let (registries, _) = load_registries(&test_packs(), additions).expect("the pack loads");
    let (loot, issues) = bake_loot_tables(blocks(), &registries, &test_item_table())
        .expect("the loot registries are declared");
    (registries, loot, issues)
});

fn named(name: &str) -> Id<LootTable> {
    let name = ResourceLocation::read(name).expect("a table name");
    NAMED
        .0
        .registry::<LootTableFile>()
        .and_then(|tables| tables.by_name(name))
        .expect("an added table")
}

fn roll_named<W: LootWorld<()>>(
    name: &str,
    context: &LootContext<'_, ()>,
    world: &W,
) -> (Vec<Option<ItemStack>>, XoroshiroRandom) {
    let table = named(name);
    let mut random = stream(&NAMED.1.tables, table, 0);
    let mut stacks = Vec::new();
    NAMED
        .1
        .tables
        .roll(
            table,
            LootInputs {
                named: &NAMED.1.named,
                context,
                world,
            },
            &mut random,
            &mut LootScratch::new(),
            &mut stacks,
        )
        .expect("a valid context");
    (stacks, random)
}

fn loot_mod_010_named_item_modifiers_resolve_through_the_reference_walk() {
    let mut issues: Vec<_> = NAMED
        .2
        .iter()
        .filter(|issue| issue.name.namespace() == "n")
        .map(|issue| {
            let place = (issue.name.as_str(), issue.owner, issue.path.as_str());
            (place, issue.problem.clone())
        })
        .collect();
    issues.sort_by(|left, right| left.0.0.cmp(right.0.0));
    let name = |name: &str| ResourceLocationBuf::read(name).expect("a name");
    assert_eq!(
        issues,
        [
            (
                ("n:bad", IssueOwner::ItemModifier, "[0]"),
                LootProblem::UnknownModifier("n:missing".to_owned())
            ),
            (
                (
                    "n:block_looting",
                    IssueOwner::Table,
                    "pools[0].entries[0].modifier[0]"
                ),
                LootProblem::ParamNotAllowed(ParamNotAllowed {
                    param: ContextParam::AttackingEntity,
                    key_set: ContextKeySet::Block,
                })
            ),
            (
                (
                    "n:fill",
                    IssueOwner::ItemModifier,
                    "[0].entries[0].value[0]"
                ),
                LootProblem::Cycle(vec![name("n:filled"), name("n:fill")])
            ),
            (
                ("n:loop_b", IssueOwner::ItemModifier, "[0]"),
                LootProblem::Cycle(vec![name("n:loop_a"), name("n:loop_b")])
            ),
            (
                ("n:over/62", IssueOwner::ItemModifier, "[0]"),
                LootProblem::TooDeep
            ),
            (
                ("n:refill", IssueOwner::ItemModifier, "[0].modifier[0]"),
                LootProblem::UnknownModifier("n:nowhere".to_owned())
            ),
        ]
    );
    let context = context(state("minecraft:stone", &[]), None);
    for (table, count) in [
        ("n:keyed", 4),
        ("n:tagged", 4),
        ("n:in_sequence", 3),
        ("n:fit", 5),
        ("n:over", 1),
    ] {
        let (stacks, random) = roll_named(table, &context, &BlockHost::none());
        assert_eq!(random, stream(&NAMED.1.tables, named(table), 0), "{table}");
        assert!(
            exact_stacks(&stacks, &[Some(stack("minecraft:stick", count))]),
            "{table}"
        );
    }
}

const FILTERED: &str = r#"{"pools": [
    {"rolls": 1, "entries": [{"type": "minecraft:item", "name": "minecraft:stick"}]},
    {"rolls": 1, "entries": [{"type": "minecraft:item", "name": "minecraft:snowball"}]}],
    "modifier": [{"type": "minecraft:filtered", "item_filter": {"items": "minecraft:stick"},
        "on_pass": {"type": "minecraft:set_count",
            "count": {"type": "minecraft:uniform", "min": 1, "max": 3}},
        "on_fail": {"type": "minecraft:discard"}}]}"#;

fn loot_mod_052_filtered_applies_the_branch_of_the_test() {
    let table = named("n:filtered");
    let mut expected = stream(&NAMED.1.tables, table, 0);
    let count = between(&mut expected, 1, 3).expect("a uniform count");
    let count = u8::try_from(count).expect("a small count");
    let (stacks, random) = roll_named(
        "n:filtered",
        &context(state("minecraft:stone", &[]), None),
        &BlockHost::none(),
    );
    assert_eq!(random, expected);
    assert!(
        exact_stacks(&stacks, &[Some(stack("minecraft:stick", count)), None]),
        "{stacks:?}"
    );
}

const CONSTANT_HALF: &str = "0.5";
const UNIFORM: &str = r#"{"type": "minecraft:uniform", "min": 0, "max": 1}"#;

fn looting(count: &str, limit: i32) -> String {
    stick_with(&format!(
        r#"{{"type": "minecraft:enchanted_count_increase", "enchantment": "minecraft:looting",
         "count": {count}, "limit": {limit}}}"#
    ))
}

fn entity_context(attacker: Option<()>) -> LootContext<'static, ()> {
    let mut context = LootContext::try_new(ContextKeySet::Entity).expect("a source key set");
    context.origin = Some(DVec3::ZERO);
    context.this_entity = Some(());
    context.damage_source = Some(DamageSource {
        damage_type: Id::checked(0, 1).expect("an id"),
        direct_entity: None,
        causing_entity: None,
    });
    context.attacking_entity = attacker;
    context
}

fn loot_mod_013_enchanted_count_increase_reads_the_attacker_equipment() {
    let looting = tool("minecraft:iron_sword", &[("minecraft:looting", 3)]);
    let plain = tool("minecraft:iron_sword", &[]);
    let rows: [(&str, Option<()>, Option<&ItemStack>, u8); 5] = [
        ("n:looting", Some(()), Some(&looting), 3),
        ("n:looting_limit", Some(()), Some(&looting), 2),
        ("n:looting_uniform", None, Some(&looting), 1),
        ("n:looting_uniform", Some(()), None, 1),
        ("n:looting_uniform", Some(()), Some(&plain), 1),
    ];
    for (table, attacker, weapon, count) in rows {
        let context = entity_context(attacker);
        let world = Around {
            blocks: &[],
            main_hand: weapon,
        };
        let rolled = roll_named(table, &context, &world);
        let (stacks, random) = rolled;
        assert_eq!(
            random,
            stream(&NAMED.1.tables, named(table), 0),
            "{table} {attacker:?} {weapon:?}"
        );
        assert!(
            exact_stacks(&stacks, &[Some(stack("minecraft:stick", count))]),
            "{table} {attacker:?} {weapon:?}"
        );
    }
}

const ATTRIBUTES: &str = r#"{"pools": [{"rolls": 1, "entries": [{"type": "minecraft:item",
    "name": "minecraft:iron_sword", "modifier": [{"type": "minecraft:set_attributes", "replace": false,
    "modifiers": [
        {"attribute": "minecraft:armor", "id": "n:armor", "amount": 2,
         "operation": "add_value", "slot": ["head", "chest"]},
        {"attribute": "minecraft:attack_damage", "id": "minecraft:base_attack_damage",
         "amount": 9, "operation": "add_multiplied_total", "slot": "mainhand"}]}]}]}]}"#;

fn loot_mod_026_set_attributes_draws_the_slot_of_each_element() {
    let table = named("n:attributes");
    let mut expected = stream(&NAMED.1.tables, table, 0);
    let armor_slot = bounded(&mut expected, 2).expect("a slot index");
    bounded(&mut expected, 1).expect("a slot index");
    let armor_slot =
        [SlotGroup::Head, SlotGroup::Chest][usize::try_from(armor_slot).expect("an index")];
    let attribute = |name: &str| {
        loot_registries()
            .entries::<Attribute>()
            .and_then(|attributes| attributes.by_name(ResourceLocation::read(name).ok()?))
            .expect("a vanilla attribute")
    };
    let items = test_item_table();
    let sword = stack("minecraft:iron_sword", 1);
    let view = StackWithTable::new(&sword, &items);
    let held: AttributeModifiers<'_> =
        Holds::get(&view).expect("the attribute modifiers of a sword");
    let mut modifiers: Vec<AttributeModifier<'_>> = held
        .iter()
        .filter(|modifier| modifier.id.path() != "base_attack_damage")
        .collect();
    let name = |name: &'static str| ResourceLocation::read(name).expect("a name");
    modifiers.push(AttributeModifier {
        attribute: attribute("minecraft:armor"),
        id: name("n:armor"),
        amount: 2.0,
        operation: ModifierOperation::AddValue,
        slot: armor_slot,
        display: ModifierDisplay::Default,
    });
    modifiers.push(AttributeModifier {
        attribute: attribute("minecraft:attack_damage"),
        id: name("minecraft:base_attack_damage"),
        amount: 9.0,
        operation: ModifierOperation::AddMultipliedTotal,
        slot: SlotGroup::Mainhand,
        display: ModifierDisplay::Default,
    });
    let expected_sword = sword
        .clone()
        .set_typed(AttributeModifiers::new(&modifiers), &NoNames, &items)
        .expect("the modifiers are a value of the type");
    let (stacks, random) = roll_named(
        "n:attributes",
        &context(state("minecraft:stone", &[]), None),
        &BlockHost::none(),
    );
    assert_eq!(random, expected);
    assert!(exact_stacks(&stacks, &[Some(expected_sword)]), "{stacks:?}");

    let hover: NbtTag = serde_json::from_str(
        r#"{"text": "a", "hover_event": {"action": "show_item", "id": "minecraft:stick"}}"#,
    )
    .expect("a text parses");
    let mut text = Vec::new();
    TextTape::record(&hover, &mut text).expect("a text records");
    let mut shown = modifiers[0];
    shown.display = ModifierDisplay::Override(TextTape::binary(&text));
    let written = sword
        .clone()
        .set_typed(AttributeModifiers::new(&[shown]), &NoNames, &items)
        .expect("a display override with a hover stays");
    let view = StackWithTable::new(&written, &items);
    let held: AttributeModifiers<'_> = Holds::get(&view).expect("the written modifiers");
    assert!(
        matches!(
            held.iter().next().map(|modifier| modifier.display),
            Some(ModifierDisplay::Override(_))
        ),
        "a display override with a hover stays"
    );
}

fn reg_fld_749_a_component_value_that_does_not_read_is_an_issue_of_its_modifier() {
    let mut issues: Vec<_> = NAMED
        .2
        .iter()
        .filter(|issue| issue.name.namespace() == "v")
        .map(|issue| {
            let place = (issue.name.as_str(), issue.owner, issue.path.as_str());
            (place, issue.problem.clone())
        })
        .collect();
    issues.sort_by(|left, right| left.0.0.cmp(right.0.0));
    let banner = ComponentType(DataComponentType::BannerPatterns.id().number());
    let enchantments = ComponentType(DataComponentType::Enchantments.id().number());
    let bad = |name, error| {
        (
            (name, IssueOwner::ItemModifier, "[0]"),
            LootProblem::BadComponentValue(error),
        )
    };
    assert_eq!(
        issues,
        [
            bad("v:bad_colour", SavedError::BadShapedValue(banner)),
            bad("v:repeated_key", SavedError::RepeatedKey),
            bad(
                "v:unknown_enchantment",
                SavedError::BadShapedValue(enchantments)
            ),
            bad("v:unknown_pattern", SavedError::BadShapedValue(banner)),
        ]
    );
}

#[test]
fn the_named_pack_modifiers_resolve_apply_and_report_their_faults() {
    loot_mod_010_named_item_modifiers_resolve_through_the_reference_walk();
    loot_mod_052_filtered_applies_the_branch_of_the_test();
    loot_mod_013_enchanted_count_increase_reads_the_attacker_equipment();
    loot_mod_026_set_attributes_draws_the_slot_of_each_element();
    reg_fld_749_a_component_value_that_does_not_read_is_an_issue_of_its_modifier();
}
