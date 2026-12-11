use std::num::NonZeroU8;
use std::sync::LazyLock;

use mcrs_minecraft_enchantment::EnchantmentLevel;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_item::component::predicate::ItemPredicate;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_predicate::BakedItemPredicate;
use mcrs_minecraft_predicate::ItemSubject;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_registries::Resolve;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_snbt::parse_compound;

fn registries() -> &'static Registries {
    test_registries()
}

pub(crate) struct RegistryLookup;

impl NameLookup for RegistryLookup {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        let registry = match table {
            NameTable::Item => "minecraft:item",
            NameTable::Enchantment => "minecraft:enchantment",
            NameTable::Attribute => "minecraft:attribute",
            NameTable::Block => "minecraft:block",
            NameTable::DataComponentType => "minecraft:data_component_type",
            NameTable::SoundEvent => "minecraft:sound_event",
            _ => return None,
        };
        registries().id_of(ResourceLocation::read(registry).ok()?, name)
    }

    fn name(&self, _: NameTable, _: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        registries().tag_id_of(table.registry(), name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        Some(
            registries()
                .tag_name_of(table.registry(), id)?
                .as_location(),
        )
    }
}

fn id(registry: &str, name: &str) -> u16 {
    registries()
        .id_of(
            ResourceLocation::read(registry).unwrap(),
            ResourceLocation::read(name).unwrap(),
        )
        .unwrap_or_else(|| panic!("{registry} has no {name}"))
}

fn item(name: &str) -> Kind {
    Kind(id("minecraft:item", name))
}

pub(crate) fn enchantment(name: &str, level: u8) -> EnchantmentLevel {
    EnchantmentLevel {
        enchantment: Id::checked(id("minecraft:enchantment", name), 1 << 16)
            .expect("an id in range"),
        level: NonZeroU8::new(level).expect("a level above zero"),
    }
}

const SWORD_COMPONENTS: &str = r#"{
    "minecraft:max_stack_size": 1,
    "minecraft:max_damage": 1561,
    "minecraft:damage": 0,
    "minecraft:enchantments": {},
    "minecraft:attribute_modifiers": [
        {"type": "minecraft:attack_damage", "id": "minecraft:base_attack_damage", "amount": 7.0, "operation": "add_value", "slot": "mainhand"},
        {"type": "minecraft:attack_speed", "id": "minecraft:base_attack_speed", "amount": -2.4, "operation": "add_value", "slot": "mainhand"}
    ]
}"#;

const STICK_COMPONENTS: &str = r#"{
    "minecraft:max_stack_size": 64,
    "minecraft:enchantments": {},
    "minecraft:attribute_modifiers": []
}"#;

pub(crate) static TABLE: LazyLock<ItemTable> = LazyLock::new(|| {
    let sword = item("minecraft:diamond_sword");
    let stick = item("minecraft:stick");
    let sources: Vec<String> = (0..=sword.0.max(stick.0))
        .map(|id| {
            let (name, components) = if id == sword.0 {
                ("minecraft:diamond_sword".to_owned(), SWORD_COMPONENTS)
            } else if id == stick.0 {
                ("minecraft:stick".to_owned(), STICK_COMPONENTS)
            } else {
                (format!("test:filler_{id}"), "{}")
            };
            format!(
                r#"{{"minecraft:item": {{"description": {{"identifier": "{name}", "protocol_id": {id}}}, "components": {components}}}}}"#
            )
        })
        .collect();
    mcrs_minecraft_item_table::bake(
        sources.iter().map(|source| DefinitionFile {
            name: "test",
            bytes: source.as_bytes(),
        }),
        &RegistryLookup,
    )
    .expect("the test items bake")
    .table
});

fn stack(name: &str, count: u8) -> ItemStack {
    ItemStack::new(item(name), Count::new(count).expect("a count above zero"))
}

pub(crate) fn sword() -> ItemStack {
    stack("minecraft:diamond_sword", 1)
}

pub(crate) fn bake(json: &str) -> BakedItemPredicate {
    let named = serde_json::from_str(json).unwrap_or_else(|error| panic!("{json}: {error}"));
    let resolved = ItemPredicate::resolve(named, registries())
        .unwrap_or_else(|error| panic!("{json}: {error}"));
    BakedItemPredicate::bake(&resolved, registries(), &RegistryLookup)
        .unwrap_or_else(|error| panic!("{json}: {error}"))
}

#[derive(Clone, Debug)]
enum Held {
    Empty,
    Stack(ItemStack),
}

impl Held {
    fn subject(&self) -> ItemSubject<'_> {
        match self {
            Held::Empty => ItemSubject::Empty,
            Held::Stack(stack) => ItemSubject::Stack(stack),
        }
    }
}

fn check(cases: &[(&str, &str, Held, bool)]) {
    let failures: Vec<String> = cases
        .iter()
        .filter(|(_, json, held, expected)| bake(json).matches(held.subject(), &TABLE) != *expected)
        .map(|(rule, json, stack, expected)| {
            format!("{rule}: {json} on {stack:?} should give {expected}")
        })
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn item_predicate_fields_test_item_and_count_pred_itm_002_003_gen_005() {
    let stick = |count| Held::Stack(stack("minecraft:stick", count));
    check(&[
        ("PRED-GEN-005", "{}", Held::Stack(sword()), true),
        (
            "PRED-ITM-002",
            r#"{"items": "minecraft:stick"}"#,
            stick(1),
            true,
        ),
        (
            "PRED-ITM-002",
            r#"{"items": "minecraft:stick"}"#,
            Held::Stack(sword()),
            false,
        ),
        (
            "PRED-ITM-002",
            r#"{"items": ["minecraft:apple", "minecraft:diamond_sword"]}"#,
            Held::Stack(sword()),
            true,
        ),
        (
            "PRED-ITM-002",
            r##"{"items": "#minecraft:swords"}"##,
            Held::Stack(sword()),
            true,
        ),
        (
            "PRED-ITM-002",
            r##"{"items": "#minecraft:swords"}"##,
            stick(1),
            false,
        ),
        (
            "PRED-NUM-001",
            r#"{"count": {"min": 2, "max": 5}}"#,
            stick(5),
            true,
        ),
        (
            "PRED-NUM-001",
            r#"{"count": {"min": 2, "max": 5}}"#,
            stick(6),
            false,
        ),
        ("PRED-NUM-001", r#"{"count": 3}"#, stick(3), true),
        ("PRED-NUM-001", r#"{"count": 3}"#, stick(2), false),
        ("PRED-ITM-003", "{}", Held::Empty, true),
        (
            "PRED-ITM-003",
            r#"{"count": {"min": 1}}"#,
            Held::Empty,
            false,
        ),
        ("PRED-ITM-003", r#"{"count": 0}"#, Held::Empty, true),
        (
            "PRED-ITM-003",
            r#"{"items": "minecraft:air"}"#,
            Held::Empty,
            true,
        ),
        (
            "PRED-ITM-003",
            r#"{"items": "minecraft:stick"}"#,
            Held::Empty,
            false,
        ),
        (
            "PRED-ITM-003",
            r#"{"components": {"minecraft:max_stack_size": 64}}"#,
            Held::Empty,
            false,
        ),
        (
            "PRED-ITM-003",
            r#"{"predicates": {"minecraft:max_stack_size": {}}}"#,
            Held::Empty,
            false,
        ),
    ]);
}

#[test]
fn the_matchers_read_the_effective_components_pred_itm_004_to_007() {
    let damaged = sword()
        .set_typed(Damage(5), &NoNames, &*TABLE)
        .expect("a value in range");
    let unbroken = wired(
        without_max_damage(sword()),
        DataComponentType::Unbreakable,
        Vec::new(),
    );
    check(&[
        (
            "PRED-ITM-004",
            r#"{"components": {}}"#,
            Held::Stack(sword()),
            true,
        ),
        (
            "PRED-ITM-004",
            r#"{"components": {"minecraft:damage": 5}}"#,
            Held::Stack(damaged.clone()),
            true,
        ),
        (
            "PRED-ITM-004",
            r#"{"components": {"minecraft:damage": 5}}"#,
            Held::Stack(sword()),
            false,
        ),
        (
            "PRED-ITM-004",
            r#"{"components": {"minecraft:damage": 5}}"#,
            Held::Stack(stack("minecraft:stick", 1)),
            false,
        ),
        (
            "PRED-ITM-004",
            r#"{"components": {"minecraft:max_damage": 1561, "minecraft:damage": 5}}"#,
            Held::Stack(damaged),
            true,
        ),
        (
            "PRED-ITM-004",
            r#"{"components": {"minecraft:max_damage": 1561}}"#,
            Held::Stack(unbroken.clone()),
            false,
        ),
        (
            "PRED-ITM-005",
            r#"{"predicates": {}}"#,
            Held::Stack(sword()),
            true,
        ),
        (
            "PRED-ITM-006",
            r#"{"predicates": {"minecraft:max_damage": {}}}"#,
            Held::Stack(sword()),
            true,
        ),
        (
            "PRED-ITM-006",
            r#"{"predicates": {"minecraft:max_damage": {}}}"#,
            Held::Stack(unbroken.clone()),
            false,
        ),
        (
            "PRED-ITM-006",
            r#"{"predicates": {"minecraft:unbreakable": {}}}"#,
            Held::Stack(unbroken),
            true,
        ),
        (
            "PRED-ITM-006",
            r#"{"predicates": {"minecraft:unbreakable": {}}}"#,
            Held::Stack(sword()),
            false,
        ),
        (
            "PRED-ITM-007",
            r#"{"predicates": {"minecraft:damage": {}}}"#,
            Held::Stack(stack("minecraft:stick", 1)),
            false,
        ),
    ]);
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table of cases")]
fn the_data_component_predicates_test_their_component_pred_itm_010_to_014() {
    let worn = Held::Stack(
        sword()
            .set_typed(Damage(100), &NoNames, &*TABLE)
            .expect("a value in range"),
    );
    let overused = Held::Stack(
        sword()
            .set_typed(Damage(2000), &NoNames, &*TABLE)
            .expect("a value in range"),
    );
    let sharpness = [enchantment("minecraft:sharpness", 2)];
    let enchanted = Held::Stack(
        sword()
            .set_typed(
                Enchantments::new(&sharpness).expect("one sharpness"),
                &NoNames,
                &*TABLE,
            )
            .expect("a value in range"),
    );
    let stick = Held::Stack(stack("minecraft:stick", 1));
    check(&[
        (
            "PRED-ITM-010",
            r#"{"predicates": {"minecraft:damage": {"durability": {"min": 1461}}}}"#,
            worn.clone(),
            true,
        ),
        (
            "PRED-ITM-010",
            r#"{"predicates": {"minecraft:damage": {"durability": {"min": 1462}}}}"#,
            worn.clone(),
            false,
        ),
        (
            "PRED-ITM-010",
            r#"{"predicates": {"minecraft:damage": {"damage": 100}}}"#,
            worn.clone(),
            true,
        ),
        (
            "PRED-ITM-010",
            r#"{"predicates": {"minecraft:damage": {"damage": 99}}}"#,
            worn,
            false,
        ),
        (
            "PRED-ITM-010",
            r#"{"predicates": {"minecraft:damage": {"durability": {"max": -439}, "damage": {"min": 2000}}}}"#,
            overused.clone(),
            true,
        ),
        (
            "PRED-ITM-010",
            r#"{"predicates": {"minecraft:damage": {"durability": {"min": 0}}}}"#,
            overused,
            false,
        ),
        (
            "PRED-ITM-010",
            r#"{"predicates": {"minecraft:damage": {"durability": {"min": 0}}}}"#,
            Held::Stack(wired(
                wired(sword(), DataComponentType::MaxDamage, var_int(i32::MAX)),
                DataComponentType::Damage,
                var_int(i32::MIN),
            )),
            true,
        ),
        (
            "PRED-ITM-012",
            r#"{"predicates": {"minecraft:enchantments": [{"enchantments": "minecraft:sharpness", "levels": {"min": 2}}]}}"#,
            enchanted.clone(),
            true,
        ),
        (
            "PRED-ITM-012",
            r#"{"predicates": {"minecraft:enchantments": [{"enchantments": "minecraft:sharpness", "levels": {"min": 3}}]}}"#,
            enchanted.clone(),
            false,
        ),
        (
            "PRED-ITM-012",
            r#"{"predicates": {"minecraft:enchantments": [{"enchantments": "minecraft:efficiency"}]}}"#,
            enchanted.clone(),
            false,
        ),
        (
            "PRED-ITM-012",
            r##"{"predicates": {"minecraft:enchantments": [{"enchantments": "#minecraft:exclusive_set/damage"}]}}"##,
            enchanted.clone(),
            true,
        ),
        (
            "PRED-ITM-012",
            r#"{"predicates": {"minecraft:enchantments": [{"levels": 2}]}}"#,
            enchanted.clone(),
            true,
        ),
        (
            "PRED-ITM-012",
            r#"{"predicates": {"minecraft:enchantments": [{"levels": 1}]}}"#,
            enchanted.clone(),
            false,
        ),
        (
            "PRED-ITM-012",
            r#"{"predicates": {"minecraft:enchantments": [{}]}}"#,
            enchanted.clone(),
            true,
        ),
        (
            "PRED-ITM-012",
            r#"{"predicates": {"minecraft:enchantments": [{}]}}"#,
            stick.clone(),
            false,
        ),
        (
            "PRED-ITM-011",
            r#"{"predicates": {"minecraft:enchantments": [{"levels": 2}, {"enchantments": "minecraft:efficiency"}]}}"#,
            enchanted,
            false,
        ),
        (
            "PRED-ITM-011",
            r#"{"predicates": {"minecraft:enchantments": []}}"#,
            stick.clone(),
            true,
        ),
        (
            "PRED-ITM-011",
            r#"{"predicates": {"minecraft:enchantments": []}}"#,
            Held::Empty,
            false,
        ),
        (
            "PRED-ITM-011",
            r#"{"predicates": {"minecraft:stored_enchantments": []}}"#,
            stick.clone(),
            false,
        ),
        (
            "PRED-ITM-014",
            r#"{"predicates": {"minecraft:custom_data": {}}}"#,
            stick.clone(),
            true,
        ),
        (
            "PRED-ITM-014",
            r#"{"predicates": {"minecraft:custom_data": {}}}"#,
            Held::Empty,
            true,
        ),
        (
            "PRED-ITM-014",
            r#"{"predicates": {"minecraft:custom_data": "{a: 1b}"}}"#,
            stick,
            false,
        ),
    ]);
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table of cases")]
fn attribute_modifiers_test_a_collection_pred_itm_020_col_001_to_004() {
    let modifiers = |collection: &str| {
        format!(
            r#"{{"predicates": {{"minecraft:attribute_modifiers": {{"modifiers": {collection}}}}}}}"#
        )
    };
    let stick = Held::Stack(stack("minecraft:stick", 1));
    let cases: Vec<(&str, String, Held, bool)> = vec![
        ("PRED-COL-001", modifiers("{}"), Held::Stack(sword()), true),
        ("PRED-COL-001", modifiers("{}"), stick.clone(), true),
        (
            "PRED-ITM-020",
            modifiers(
                r#"{"contains": [{"attribute": "minecraft:attack_damage", "amount": {"min": 7.0}, "operation": "add_value", "slot": "mainhand", "id": "minecraft:base_attack_damage"}]}"#,
            ),
            Held::Stack(sword()),
            true,
        ),
        (
            "PRED-ITM-020",
            modifiers(
                r#"{"contains": [{"attribute": "minecraft:attack_damage", "slot": "offhand"}]}"#,
            ),
            Held::Stack(sword()),
            false,
        ),
        (
            "PRED-ITM-020",
            modifiers(r#"{"contains": [{"amount": {"min": 7.1}}]}"#),
            Held::Stack(sword()),
            false,
        ),
        (
            "PRED-ITM-020",
            modifiers(r#"{"contains": [{"id": "minecraft:other"}]}"#),
            Held::Stack(sword()),
            false,
        ),
        (
            "PRED-ITM-020",
            modifiers(r#"{"contains": [{"operation": "add_multiplied_base"}]}"#),
            Held::Stack(sword()),
            false,
        ),
        (
            "PRED-COL-002",
            modifiers(
                r#"{"contains": [{"attribute": "minecraft:attack_damage"}, {"id": "minecraft:base_attack_damage"}]}"#,
            ),
            Held::Stack(sword()),
            true,
        ),
        (
            "PRED-COL-002",
            modifiers(r#"{"contains": []}"#),
            stick.clone(),
            true,
        ),
        (
            "PRED-COL-002",
            modifiers(r#"{"contains": [{}]}"#),
            stick.clone(),
            false,
        ),
        (
            "PRED-COL-003",
            modifiers(r#"{"count": [{"test": {"operation": "add_value"}, "count": 2}]}"#),
            Held::Stack(sword()),
            true,
        ),
        (
            "PRED-COL-003",
            modifiers(
                r#"{"count": [{"test": {"attribute": "minecraft:attack_speed"}, "count": {"max": 0}}]}"#,
            ),
            Held::Stack(sword()),
            false,
        ),
        (
            "PRED-COL-003",
            modifiers(
                r#"{"count": [{"test": {"attribute": "minecraft:luck"}, "count": {"max": 0}}]}"#,
            ),
            Held::Stack(sword()),
            true,
        ),
        (
            "PRED-COL-004",
            modifiers(r#"{"size": 2}"#),
            Held::Stack(sword()),
            true,
        ),
        (
            "PRED-COL-004",
            modifiers(r#"{"size": {"min": 3}}"#),
            Held::Stack(sword()),
            false,
        ),
        ("PRED-COL-004", modifiers(r#"{"size": 0}"#), stick, true),
    ];
    let cases: Vec<(&str, &str, Held, bool)> = cases
        .iter()
        .map(|(rule, json, stack, expected)| (*rule, json.as_str(), stack.clone(), *expected))
        .collect();
    check(&cases);
}

#[test]
fn exact_and_presence_predicates_match_swing_and_piercing_components() {
    let saved = parse_compound(
        r#"{id:"minecraft:diamond_sword",components:{"minecraft:attack_animation":{type:"stab",duration:13},"minecraft:interact_animation":{type:"none",duration:4},"minecraft:piercing_weapon":{}}}"#,
    )
    .unwrap();
    let spear = ItemStack::normalize(read_saved(&saved, &RegistryLookup).unwrap(), &*TABLE);

    check(&[
        (
            "REG-FLD-548",
            r#"{"components": {"minecraft:attack_animation": {"type": "stab", "duration": 13}}}"#,
            Held::Stack(spear.clone()),
            true,
        ),
        (
            "REG-FLD-548",
            r#"{"components": {"minecraft:attack_animation": {"type": "whack", "duration": 6}}}"#,
            Held::Stack(spear.clone()),
            false,
        ),
        (
            "REG-FLD-548",
            r#"{"components": {"minecraft:interact_animation": {"type": "none", "duration": 4}}}"#,
            Held::Stack(spear.clone()),
            true,
        ),
        (
            "REG-FLD-546",
            r#"{"components": {"minecraft:piercing_weapon": {}}}"#,
            Held::Stack(spear.clone()),
            true,
        ),
        (
            "REG-FLD-546",
            r#"{"components": {"minecraft:piercing_weapon": {"dismounts": true}}}"#,
            Held::Stack(spear.clone()),
            false,
        ),
        (
            "REG-FLD-546",
            r#"{"components": {"minecraft:piercing_weapon": {}}}"#,
            Held::Stack(sword()),
            false,
        ),
        (
            "REG-FLD-546",
            r#"{"predicates": {"minecraft:piercing_weapon": {}}}"#,
            Held::Stack(spear.clone()),
            true,
        ),
        (
            "REG-FLD-546",
            r#"{"predicates": {"minecraft:piercing_weapon": {}}}"#,
            Held::Stack(sword()),
            false,
        ),
        (
            "REG-FLD-548",
            r#"{"predicates": {"minecraft:attack_animation": {}}}"#,
            Held::Stack(spear.clone()),
            true,
        ),
        (
            "REG-FLD-548",
            r#"{"predicates": {"minecraft:attack_animation": {}}}"#,
            Held::Stack(sword()),
            false,
        ),
        (
            "REG-FLD-548",
            r#"{"predicates": {"minecraft:interact_animation": {}}}"#,
            Held::Stack(spear),
            true,
        ),
        (
            "REG-FLD-548",
            r#"{"predicates": {"minecraft:interact_animation": {}}}"#,
            Held::Stack(sword()),
            false,
        ),
    ]);
}

fn with_entry(entry: PatchEntry) -> ItemStack {
    let template = ItemTemplate::new(
        item("minecraft:diamond_sword"),
        Count::new(1).expect("one is a count"),
    )
    .with_entry(entry);
    ItemStack::normalize(template, &*TABLE)
}

#[test]
fn matchers_read_a_component_outside_the_builtin_sum_pred_itm_004_006() {
    let scale = ComponentType(DataComponentType::PotionDurationScale.id().number());
    let value = |scale_value: f32, scale| {
        with_entry(PatchEntry::Value(UndecodedWireValue::new(
            scale,
            scale_value.to_be_bytes().to_vec(),
        )))
    };
    let held = value(1.5, scale);
    let removed = with_entry(PatchEntry::Removal(scale));
    let exact =
        |json: &str| format!(r#"{{"components": {{"minecraft:potion_duration_scale": {json}}}}}"#);
    let present = r#"{"predicates": {"minecraft:potion_duration_scale": {}}}"#;
    check(&[
        (
            "PRED-ITM-004",
            &exact("1.5"),
            Held::Stack(held.clone()),
            true,
        ),
        (
            "PRED-ITM-004",
            &exact("2.0"),
            Held::Stack(held.clone()),
            false,
        ),
        ("PRED-ITM-004", &exact("1.5"), Held::Stack(sword()), false),
        (
            "PRED-ITM-004",
            &exact("1.5"),
            Held::Stack(removed.clone()),
            false,
        ),
        ("PRED-ITM-006", present, Held::Stack(held), true),
        ("PRED-ITM-006", present, Held::Stack(sword()), false),
        ("PRED-ITM-006", present, Held::Stack(removed), false),
    ]);
}

pub(crate) fn wired(stack: ItemStack, component: DataComponentType, bytes: Vec<u8>) -> ItemStack {
    let template = stack
        .into_template()
        .with_entry(PatchEntry::Value(UndecodedWireValue::new(
            ComponentType(component.id().number()),
            bytes,
        )));
    ItemStack::normalize(template, &*TABLE)
}

fn without_max_damage(stack: ItemStack) -> ItemStack {
    let template = stack
        .into_template()
        .with_entry(PatchEntry::Removal(ComponentType(
            DataComponentType::MaxDamage.id().number(),
        )));
    ItemStack::normalize(template, &*TABLE)
}

fn var_int(value: i32) -> Vec<u8> {
    let mut bits = value as u32;
    let mut bytes = Vec::new();
    loop {
        let low = (bits & 0x7f) as u8;
        bits >>= 7;
        if bits == 0 {
            bytes.push(low);
            return bytes;
        }
        bytes.push(low | 0x80);
    }
}
