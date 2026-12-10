use std::num::NonZeroU8;
use std::sync::LazyLock;

use mcrs_minecraft_enchantment::EnchantmentLevel;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::UndecodedValue;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_model::item_model_asset::DisplayContext;
use mcrs_minecraft_item_model::item_model_asset::UnbakedItemModel;
use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
use mcrs_minecraft_item_model::item_model_eval::Evaluator;
use mcrs_minecraft_item_model::model_stack_ext::ModelStackExt;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::MaxStackSize;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_stack::{Damage, ItemStack};
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::bake;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_potion::potion_keys::Potion;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_resource_id::Id;
use serde::Deserialize;

use crate::wire_value::argb;
use crate::wire_value::text;
use crate::wire_value::var_int;
use crate::wire_value::with_wire;

const ITEMS: [(&str, &str); 10] = [
    ("compass", r#""minecraft:max_stack_size": 64"#),
    ("firework_rocket", r#""minecraft:max_stack_size": 64"#),
    ("arrow", r#""minecraft:max_stack_size": 64"#),
    (
        "iron_sword",
        r#""minecraft:max_stack_size": 1, "minecraft:max_damage": 250, "minecraft:damage": 0"#,
    ),
    (
        "bundle",
        r#""minecraft:max_stack_size": 1, "minecraft:bundle_contents": []"#,
    ),
    (
        "crossbow",
        r#""minecraft:max_stack_size": 1, "minecraft:charged_projectiles": []"#,
    ),
    ("leather_helmet", r#""minecraft:max_stack_size": 1"#),
    ("bee_nest", r#""minecraft:max_stack_size": 64"#),
    ("firework_star", r#""minecraft:max_stack_size": 64"#),
    ("enchanted_book", r#""minecraft:enchantments": {}"#),
];

const COMPASS: Kind = Kind(0);
const ROCKET: Kind = Kind(1);
const ARROW: Kind = Kind(2);
pub(crate) const SWORD: Kind = Kind(3);
const BUNDLE: Kind = Kind(4);
const CROSSBOW: Kind = Kind(5);
const HELMET: Kind = Kind(6);
const BEE_NEST: Kind = Kind(7);
const STAR: Kind = Kind(8);
pub(crate) const BOOK: Kind = Kind(9);

pub(crate) static TABLE: LazyLock<ItemTable> = LazyLock::new(|| {
    let files: Vec<(String, String)> = (0u16..)
        .zip(ITEMS)
        .map(|(id, (name, components))| {
            let json = format!(
                r#"{{"minecraft:item": {{"description": {{"identifier": "minecraft:{name}", "protocol_id": {id}}}, "components": {{{components}}}}}}}"#
            );
            (name.to_owned(), json)
        })
        .collect();
    let definitions = files.iter().map(|(name, json)| DefinitionFile {
        name,
        bytes: json.as_bytes(),
    });
    bake(definitions, report_names().unwrap()).unwrap().table
});

fn stack(kind: Kind, count: u8) -> ItemStack {
    ItemStack::new(kind, Count::new(count).unwrap())
}

pub(crate) fn one(kind: Kind) -> ItemStack {
    stack(kind, 1)
}

fn element(kind: Kind, count: u8, values: &[(DataComponentType, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = var_int(u8::try_from(kind.0).unwrap());
    bytes.push(count);
    bytes.push(u8::try_from(values.len()).unwrap());
    bytes.push(0);
    for (component, value) in values {
        bytes.extend(var_int(u8::try_from(component.id().number()).unwrap()));
        bytes.extend(value);
    }
    bytes
}

fn list(elements: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![u8::try_from(elements.len()).unwrap()];
    bytes.extend(elements.concat());
    bytes
}

fn holding(kind: Kind, component: DataComponentType, elements: &[Vec<u8>]) -> ItemStack {
    with_wire(one(kind), component, &list(elements), &TABLE)
}

pub(crate) fn enchanted(kind: Kind) -> ItemStack {
    let levels = [EnchantmentLevel {
        enchantment: Id::checked(0, 1).unwrap(),
        level: NonZeroU8::MIN,
    }];
    one(kind)
        .set_typed(Enchantments::new(&levels).unwrap(), &NoNames, &*TABLE)
        .expect("a value in range")
}

fn lodestone(kind: Kind) -> ItemStack {
    with_wire(
        one(kind),
        DataComponentType::LodestoneTracker,
        &[0, 1],
        &TABLE,
    )
}

fn with_model_data(stack: ItemStack) -> ItemStack {
    let mut bytes = vec![1];
    bytes.extend(0.75_f32.to_be_bytes());
    bytes.extend([2, 0, 1, 1]);
    bytes.extend(text("b"));
    bytes.push(1);
    bytes.extend(argb(0x0012_3456));
    with_wire(stack, DataComponentType::CustomModelData, &bytes, &TABLE)
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Condition(bool),
    Select(Option<usize>),
    Range(f32),
    Tint(u32),
    Foil(bool),
}

const LEAF: &str = r#"{"type": "minecraft:empty"}"#;

fn condition(property: &str) -> String {
    format!(
        r#"{{"type": "minecraft:condition", {property}, "on_true": {LEAF}, "on_false": {LEAF}}}"#
    )
}

fn select(property: &str, cases: &[&str]) -> String {
    let cases: Vec<String> = cases
        .iter()
        .map(|when| format!(r#"{{"when": {when}, "model": {LEAF}}}"#))
        .collect();
    format!(
        r#"{{"type": "minecraft:select", {property}, "cases": [{}]}}"#,
        cases.join(", ")
    )
}

fn range(property: &str) -> String {
    format!(r#"{{"type": "minecraft:range_dispatch", {property}, "entries": []}}"#)
}

fn tint(source: &str) -> String {
    format!(
        r#"{{"type": "minecraft:model", "model": "minecraft:item/stick", "tints": [{source}]}}"#
    )
}

fn evaluate(stack: &ItemStack, model: &str) -> Option<Outcome> {
    let evaluator = Evaluator {
        stack: StackWithTable::new(stack, &*TABLE),
        registries: None,
        links: None,
        grass_colormap: None,
        context: ItemModelContext::new(DisplayContext::Gui),
    };
    if model == "foil" {
        return Some(Outcome::Foil(evaluator.stack.has_foil()));
    }
    let model: UnbakedItemModel = serde_json::from_str(model).unwrap();
    let outcome = match &model {
        UnbakedItemModel::Condition { property, .. } => {
            Outcome::Condition(evaluator.condition(property))
        }
        UnbakedItemModel::Select { switch, .. } => Outcome::Select(evaluator.select(switch)),
        UnbakedItemModel::RangeDispatch { property, .. } => {
            Outcome::Range(evaluator.range(property))
        }
        UnbakedItemModel::Model { tints, .. } => Outcome::Tint(evaluator.tint(&tints[0])),
        _ => return None,
    };
    Some(outcome)
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the table holds one row per evaluated case"
)]
fn a_stack_view_evaluates_the_item_model_properties() {
    let damaged = condition(r#""property": "minecraft:damaged""#);
    let broken = condition(r#""property": "minecraft:broken""#);
    let has_lodestone = condition(
        r#""property": "minecraft:has_component", "component": "minecraft:lodestone_tracker""#,
    );
    let has_consumable =
        condition(r#""property": "minecraft:has_component", "component": "minecraft:consumable""#);
    let has_damage =
        condition(r#""property": "minecraft:has_component", "component": "minecraft:damage""#);
    let changed_damage = condition(
        r#""property": "minecraft:has_component", "component": "minecraft:damage", "ignore_default": true"#,
    );
    let model_flag = condition(r#""property": "minecraft:custom_model_data", "index": 1"#);
    let charge = select(
        r#""property": "minecraft:charge_type""#,
        &[r#""none""#, r#""arrow""#, r#""rocket""#],
    );
    let honey = select(
        r#""property": "minecraft:block_state", "block_state_property": "honey_level""#,
        &[r#""0""#, r#""5""#],
    );
    let model_string = select(
        r#""property": "minecraft:custom_model_data""#,
        &[r#""a""#, r#"["c", "b"]"#],
    );
    let context = select(
        r#""property": "minecraft:display_context""#,
        &[r#""fixed""#, r#""gui""#],
    );
    let stack_size = select(
        r#""property": "minecraft:component", "component": "minecraft:max_stack_size""#,
        &["16", "64"],
    );
    let consumable_select = select(
        r#""property": "minecraft:component", "component": "minecraft:consumable""#,
        &["{}"],
    );
    let enchantment_select = select(
        r#""property": "minecraft:component", "component": "minecraft:enchantments""#,
        &["{}"],
    );
    let damage = range(r#""property": "minecraft:damage""#);
    let raw_damage = range(r#""property": "minecraft:damage", "normalize": false"#);
    let count = range(r#""property": "minecraft:count""#);
    let model_float = range(r#""property": "minecraft:custom_model_data""#);
    let fullness = range(r#""property": "minecraft:bundle/fullness""#);
    let dye = tint(r#"{"type": "minecraft:dye", "default": -6265536}"#);
    let potion = tint(r#"{"type": "minecraft:potion", "default": -13083194}"#);
    let firework = tint(r#"{"type": "minecraft:firework", "default": -7697782}"#);
    let model_color = tint(r#"{"type": "minecraft:custom_model_data", "default": 255}"#);
    let consumable = || {
        PatchEntry::Undecoded(UndecodedValue {
            name: rl!("minecraft:consumable").to_buf(),
            bytes: Box::new([]),
        })
    };
    let with_honey_level = |stack: ItemStack, value: &str| {
        let bytes = [vec![1], text("honey_level"), text(value)].concat();
        with_wire(stack, DataComponentType::BlockState, &bytes, &TABLE)
    };
    let inner_bundle = element(
        BUNDLE,
        1,
        &[(
            DataComponentType::BundleContents,
            list(&[element(ARROW, 32, &[])]),
        )],
    );
    let with_explosion = |stack: ItemStack, colors: &[i32]| {
        let mut bytes = vec![0, u8::try_from(colors.len()).unwrap()];
        for color in colors {
            bytes.extend(argb(*color));
        }
        bytes.extend([0, 0, 0]);
        with_wire(stack, DataComponentType::FireworkExplosion, &bytes, &TABLE)
    };

    let cases: Vec<(&str, ItemStack, &str, Outcome)> = vec![
        (
            "a used sword is damaged",
            one(SWORD)
                .set_typed(Damage(10), &NoNames, &*TABLE)
                .expect("a value in range"),
            &damaged,
            Outcome::Condition(true),
        ),
        (
            "a new sword is not damaged",
            one(SWORD),
            &damaged,
            Outcome::Condition(false),
        ),
        (
            "an unbreakable sword is not damaged",
            unbreakable(
                one(SWORD)
                    .set_typed(Damage(10), &NoNames, &*TABLE)
                    .expect("a value in range"),
            ),
            &damaged,
            Outcome::Condition(false),
        ),
        (
            "one use from breaking is broken",
            one(SWORD)
                .set_typed(Damage(249), &NoNames, &*TABLE)
                .expect("a value in range"),
            &broken,
            Outcome::Condition(true),
        ),
        (
            "two uses from breaking is not broken",
            one(SWORD)
                .set_typed(Damage(248), &NoNames, &*TABLE)
                .expect("a value in range"),
            &broken,
            Outcome::Condition(false),
        ),
        (
            "a patch value is present",
            lodestone(COMPASS),
            &has_lodestone,
            Outcome::Condition(true),
        ),
        (
            "an absent type is not present",
            one(COMPASS),
            &has_lodestone,
            Outcome::Condition(false),
        ),
        (
            "an undecoded entry is present",
            ItemStack::normalize(one(ARROW).into_template().with_entry(consumable()), &*TABLE),
            &has_consumable,
            Outcome::Condition(true),
        ),
        (
            "a prototype value is present",
            one(SWORD),
            &has_damage,
            Outcome::Condition(true),
        ),
        (
            "a removed prototype value is absent",
            without_damage(one(SWORD)),
            &has_damage,
            Outcome::Condition(false),
        ),
        (
            "the prototype value is a default",
            one(SWORD)
                .set_typed(Damage(0), &NoNames, &*TABLE)
                .expect("a value in range"),
            &changed_damage,
            Outcome::Condition(false),
        ),
        (
            "a removed prototype value is not a changed value",
            without_damage(one(SWORD)),
            &changed_damage,
            Outcome::Condition(false),
        ),
        (
            "a typed component matches the case of its prototype value",
            one(ARROW),
            &stack_size,
            Outcome::Select(Some(1)),
        ),
        (
            "a typed component whose patch value is in no case selects nothing",
            one(ARROW)
                .set_typed(MaxStackSize(1), &NoNames, &*TABLE)
                .expect("a value in range"),
            &stack_size,
            Outcome::Select(None),
        ),
        (
            "a typed component of dense ids matches its saved case",
            one(SWORD)
                .set_typed(Enchantments::new(&[]).unwrap(), &NoNames, &*TABLE)
                .expect("a value in range"),
            &enchantment_select,
            Outcome::Select(Some(0)),
        ),
        (
            "an untyped component gives no value",
            ItemStack::normalize(one(ARROW).into_template().with_entry(consumable()), &*TABLE),
            &consumable_select,
            Outcome::Select(None),
        ),
        (
            "another value is not a default",
            one(SWORD)
                .set_typed(Damage(3), &NoNames, &*TABLE)
                .expect("a value in range"),
            &changed_damage,
            Outcome::Condition(true),
        ),
        (
            "a custom model flag",
            with_model_data(one(ARROW)),
            &model_flag,
            Outcome::Condition(true),
        ),
        (
            "an empty crossbow",
            one(CROSSBOW),
            &charge,
            Outcome::Select(Some(0)),
        ),
        (
            "a crossbow with an arrow",
            holding(
                CROSSBOW,
                DataComponentType::ChargedProjectiles,
                &[element(ARROW, 1, &[])],
            ),
            &charge,
            Outcome::Select(Some(1)),
        ),
        (
            "a crossbow with a rocket",
            holding(
                CROSSBOW,
                DataComponentType::ChargedProjectiles,
                &[element(ARROW, 1, &[]), element(ROCKET, 1, &[])],
            ),
            &charge,
            Outcome::Select(Some(2)),
        ),
        (
            "a block state case",
            with_honey_level(one(BEE_NEST), "5"),
            &honey,
            Outcome::Select(Some(1)),
        ),
        (
            "a block state without a case",
            with_honey_level(one(BEE_NEST), "3"),
            &honey,
            Outcome::Select(None),
        ),
        (
            "no block state",
            one(BEE_NEST),
            &honey,
            Outcome::Select(None),
        ),
        (
            "a custom model string",
            with_model_data(one(ARROW)),
            &model_string,
            Outcome::Select(Some(1)),
        ),
        (
            "the display context is the gui",
            one(ARROW),
            &context,
            Outcome::Select(Some(1)),
        ),
        (
            "normalized damage",
            one(SWORD)
                .set_typed(Damage(125), &NoNames, &*TABLE)
                .expect("a value in range"),
            &damage,
            Outcome::Range(0.5),
        ),
        (
            "damage above the maximum",
            one(SWORD)
                .set_typed(Damage(400), &NoNames, &*TABLE)
                .expect("a value in range"),
            &raw_damage,
            Outcome::Range(250.0),
        ),
        (
            "normalized count",
            stack(COMPASS, 16),
            &count,
            Outcome::Range(0.25),
        ),
        (
            "a custom model float",
            with_model_data(one(ARROW)),
            &model_float,
            Outcome::Range(0.75),
        ),
        (
            "an empty bundle",
            one(BUNDLE),
            &fullness,
            Outcome::Range(0.0),
        ),
        (
            "a bundle of arrows and a sword",
            holding(
                BUNDLE,
                DataComponentType::BundleContents,
                &[element(ARROW, 16, &[]), element(SWORD, 1, &[])],
            ),
            &fullness,
            Outcome::Range(1.25),
        ),
        (
            "a bundle in a bundle",
            holding(BUNDLE, DataComponentType::BundleContents, &[inner_bundle]),
            &fullness,
            Outcome::Range(0.5625),
        ),
        (
            "a dyed helmet",
            with_wire(
                one(HELMET),
                DataComponentType::DyedColor,
                &argb(0x0012_3456),
                &TABLE,
            ),
            &dye,
            Outcome::Tint(0xFF12_3456),
        ),
        (
            "an undyed helmet",
            one(HELMET),
            &dye,
            Outcome::Tint(0xFFA0_6540),
        ),
        (
            "a potion colour",
            with_wire(
                one(ARROW),
                DataComponentType::PotionContents,
                &[vec![0, 1], argb(0x00FF00).to_vec(), vec![0, 0]].concat(),
                &TABLE,
            ),
            &potion,
            Outcome::Tint(0xFF00_FF00),
        ),
        (
            "one firework colour",
            with_explosion(one(STAR), &[0x0011_2233]),
            &firework,
            Outcome::Tint(0xFF11_2233),
        ),
        (
            "firework colours average",
            with_explosion(one(STAR), &[0x00FF_0000, 0x0000_00FF]),
            &firework,
            Outcome::Tint(0xFF7F_007F),
        ),
        (
            "a custom model colour",
            with_model_data(one(ARROW)),
            &model_color,
            Outcome::Tint(0xFF12_3456),
        ),
        (
            "an enchanted stack glints",
            enchanted(SWORD),
            "foil",
            Outcome::Foil(true),
        ),
        (
            "the glint override wins",
            with_wire(
                enchanted(SWORD),
                DataComponentType::EnchantmentGlintOverride,
                &[0],
                &TABLE,
            ),
            "foil",
            Outcome::Foil(false),
        ),
        (
            "a forced glint",
            with_wire(
                one(ARROW),
                DataComponentType::EnchantmentGlintOverride,
                &[1],
                &TABLE,
            ),
            "foil",
            Outcome::Foil(true),
        ),
        (
            "a lodestone compass glints",
            lodestone(COMPASS),
            "foil",
            Outcome::Foil(true),
        ),
        (
            "a lodestone tracker glints only on a compass",
            lodestone(ARROW),
            "foil",
            Outcome::Foil(false),
        ),
        (
            "a plain stack does not glint",
            one(SWORD),
            "foil",
            Outcome::Foil(false),
        ),
    ];
    for (name, stack, model, expected) in cases {
        assert_eq!(evaluate(&stack, model), Some(expected), "{name}");
    }
}

#[derive(Deserialize)]
struct PotionColors {
    default: i32,
    cases: Vec<PotionColorCase>,
}

#[derive(Deserialize)]
struct PotionColorCase {
    potion: Option<Potion>,
    custom_color: Option<i32>,
    custom_effects: Vec<ObservedEffect>,
    color: i32,
}

#[derive(Deserialize)]
struct ObservedEffect {
    id: MobEffect,
    amplifier: u8,
    show_particles: bool,
}

#[test]
fn a_potion_tint_matches_the_game() {
    let observed: PotionColors = serde_json::from_str(&fixture("potion_colors").text()).unwrap();
    let model = tint(&format!(
        r#"{{"type": "minecraft:potion", "default": {}}}"#,
        observed.default
    ));
    for case in observed.cases {
        let mut bytes = match case.potion {
            Some(potion) => vec![1, u8::try_from(potion.id().number()).unwrap()],
            None => vec![0],
        };
        match case.custom_color {
            Some(color) => {
                bytes.push(1);
                bytes.extend(argb(color));
            }
            None => bytes.push(0),
        }
        bytes.push(u8::try_from(case.custom_effects.len()).unwrap());
        for observed in &case.custom_effects {
            bytes.push(u8::try_from(observed.id.id().number()).unwrap());
            bytes.extend(var_int(observed.amplifier));
            bytes.extend([0, 0, u8::from(observed.show_particles), 0, 0]);
        }
        bytes.push(0);
        let stack = with_wire(
            one(ARROW),
            DataComponentType::PotionContents,
            &bytes,
            &TABLE,
        );
        assert_eq!(
            evaluate(&stack, &model),
            Some(Outcome::Tint(0xFF00_0000 | case.color.cast_unsigned())),
            "{:?} {:?} {}",
            case.potion,
            case.custom_color,
            case.custom_effects.len(),
        );
    }
}

fn without_damage(stack: ItemStack) -> ItemStack {
    let mut template = stack.into_template();
    template.put_entry(PatchEntry::UndecodedRemoval(ComponentType(
        DataComponentType::Damage.id().number(),
    )));
    ItemStack::normalize(template, &*TABLE)
}

fn unbreakable(stack: ItemStack) -> ItemStack {
    let mut template = stack.into_template();
    template.put_entry(PatchEntry::UndecodedWire(UndecodedWireValue::new(
        ComponentType(DataComponentType::Unbreakable.id().number()),
        None,
        Vec::new(),
    )));
    ItemStack::normalize(template, &*TABLE)
}
