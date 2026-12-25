use std::sync::LazyLock;

use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_enchantment::{EnchantmentLevel, Enchantments};
use mcrs_minecraft_enchantment_effects::{
    EffectInputs, EnchantmentEffects, LootSources, bake_enchantment_effects, item_damage,
    stack_modifiers,
};
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_entity_attribute::{InstanceModifier, ModifierKind};
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack::{Count, ItemStack};
use mcrs_minecraft_location_predicate::BlockHost;
use mcrs_minecraft_loot_condition::NamedEntries;
use mcrs_minecraft_loot_condition_bake::{add_loot_conditions, bake_named_entries};
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_registry_fixtures::{
    item_kind, load_registries, test_additions, test_corpus, test_item_table, test_packs,
};
use mcrs_minecraft_resource::ResourceLocation;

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
    issues: Vec<String>,
    named: NamedEntries,
    enchantments: Vec<(&'static str, EnchantmentLevel)>,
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
    let (effects, issues) = bake_enchantment_effects(
        &registries,
        Some(LootSources {
            definitions,
            items: &items,
            named: &named,
        }),
    );
    let enchantments = [("minecraft:efficiency", 5), ("minecraft:unbreaking", 3)]
        .map(|(name, level)| {
            let enchantment = registries
                .entries::<Enchantment>()
                .and_then(|entries| entries.by_name(ResourceLocation::read(name).ok()?))
                .expect("a vanilla enchantment");
            let level = level.try_into().expect("a level above zero");
            (name, EnchantmentLevel { enchantment, level })
        })
        .to_vec();
    Baked {
        effects,
        issues: issues
            .expect("the loot registries are declared")
            .iter()
            .map(ToString::to_string)
            .collect(),
        named,
        enchantments,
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
