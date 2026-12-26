use std::sync::LazyLock;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_model::item_model_asset::ClientItem;
use mcrs_minecraft_item_model::item_model_asset::DisplayContext;
use mcrs_minecraft_item_model::item_model_bake::BakedNode;
use mcrs_minecraft_item_model::item_model_bake::ItemModels;
use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
use mcrs_minecraft_item_model::item_model_eval::Evaluator;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use mcrs_minecraft_resource_set::vanilla_source::resource_files;

use crate::pack_models::pack_models;
use crate::stack_view::BOOK;
use crate::stack_view::SWORD;
use crate::stack_view::TABLE;
use crate::stack_view::enchanted;
use crate::stack_view::one;

const LEAF: &str = r#"{"type": "minecraft:empty"}"#;

struct World;

impl NameLookup for World {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        match (table, name.to_string().as_str()) {
            (NameTable::Enchantment, "minecraft:sharpness") => Some(0),
            (NameTable::Enchantment, "minecraft:fire_aspect") => Some(1),
            _ => None,
        }
    }

    fn name(&self, _table: NameTable, _id: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn tag_id(&self, _table: NameTable, _name: ResourceLocation<'_>) -> Option<u16> {
        None
    }

    fn tag_name(&self, _table: NameTable, _id: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}

fn select_file(component: &str, cases: &[&str]) -> String {
    let cases: Vec<String> = cases
        .iter()
        .map(|when| format!(r#"{{"when": {when}, "model": {LEAF}}}"#))
        .collect();
    format!(
        r#"{{"model": {{"type": "minecraft:select", "property": "minecraft:component", "component": "{component}", "cases": [{}], "fallback": {LEAF}}}}}"#,
        cases.join(", ")
    )
}

const SHARP: &str = r#"{"minecraft:sharpness": 1}"#;
const CUSTOM: &str = r#"{"mcrs:custom": 1}"#;

const FILES: [(&str, &str, &[&str]); 4] = [
    ("known", "minecraft:enchantments", &[SHARP]),
    ("unknown_first", "minecraft:enchantments", &[CUSTOM, SHARP]),
    (
        "listed",
        "minecraft:enchantments",
        &[r#"[{"mcrs:custom": 1}, {"minecraft:sharpness": 1}]"#],
    ),
    ("empty", "minecraft:enchantments", &["{}"]),
];

static MODELS: LazyLock<ItemModels> = LazyLock::new(|| {
    let mut pack = ResourceSet::from_files(
        resource_files()
            .iter()
            .map(|(path, bytes)| (path.clone(), bytes.clone())),
    )
    .unwrap();
    for (name, component, cases) in FILES {
        pack.add_file(
            &format!("minecraft/items/select_{name}.json"),
            select_file(component, cases).into_bytes(),
        )
        .unwrap();
    }
    pack_models(&pack)
});

fn select(models: &ItemModels, name: &str, stack: &ItemStack, linked: bool) -> Option<usize> {
    let BakedNode::Select { switch, .. } = models.get(&format!("minecraft:select_{name}")) else {
        panic!("select_{name} is not a select");
    };
    let links = models.link(&World, test_registries());
    let evaluator = Evaluator {
        stack: StackWithTable::new(stack, &*TABLE),
        registries: None,
        links: linked.then_some(&links),
        grass_colormap: None,
        context: ItemModelContext::new(DisplayContext::Gui),
    };
    evaluator.select(switch)
}

fn without_enchantments(stack: ItemStack) -> ItemStack {
    let mut template = stack.into_template();
    template.put_entry(PatchEntry::Removal(ComponentType(
        DataComponentType::Enchantments.id().number(),
    )));
    ItemStack::normalize(template, &*TABLE)
}

fn cases_naming_a_data_pack_entry_follow_the_links_of_the_world() {
    let sharp = enchanted(SWORD);
    let rows = [
        ("a linked name matches", "known", true, Some(0)),
        ("no world matches nothing", "known", false, None),
        (
            "a name the world lacks drops its case",
            "unknown_first",
            true,
            Some(1),
        ),
        ("no world drops every case", "unknown_first", false, None),
        (
            "each value of a list is judged alone",
            "listed",
            true,
            Some(0),
        ),
    ];
    for (row, file, linked, expected) in rows {
        assert_eq!(select(&MODELS, file, &sharp, linked), expected, "{row}");
    }
}

fn an_absent_or_default_value_follows_the_prototype_and_the_removal() {
    let rows = [
        ("the prototype default matches", one(BOOK), Some(0)),
        (
            "a removal matches no case",
            without_enchantments(one(BOOK)),
            None,
        ),
    ];
    for (row, stack, expected) in rows {
        assert_eq!(select(&MODELS, "empty", &stack, true), expected, "{row}");
    }
}

#[test]
fn a_component_select_follows_the_world_links_the_prototype_and_the_removal() {
    cases_naming_a_data_pack_entry_follow_the_links_of_the_world();
    an_absent_or_default_value_follows_the_prototype_and_the_removal();
}

fn item(fields: &str) -> String {
    format!(
        r#"{{"model": {{"type": "minecraft:select", "property": "minecraft:component", {fields}}}}}"#
    )
}

fn case(when: &str) -> String {
    format!(r#"{{"when": {when}, "model": {LEAF}}}"#)
}

fn enchantments(cases: &[String]) -> String {
    item(&format!(
        r#""component": "minecraft:enchantments", "cases": [{}]"#,
        cases.join(", ")
    ))
}

fn load(rows: &[(&str, String)], loads: bool) {
    for (row, file) in rows {
        let loaded = ClientItem::parse(file.as_bytes());
        assert_eq!(loaded.is_ok(), loads, "{row}: {:?}", loaded.err());
    }
}

#[test]
fn a_content_error_refuses_the_whole_file() {
    let rows = [
        (
            "the component is absent",
            item(&format!(r#""cases": [{}]"#, case("{}"))),
        ),
        (
            "the cases are absent",
            item(r#""component": "minecraft:enchantments""#),
        ),
        ("the cases are empty", enchantments(&[])),
        (
            "a case has no model",
            enchantments(&[r#"{"when": {}}"#.to_owned()]),
        ),
        (
            "a case has no when",
            enchantments(&[format!(r#"{{"model": {LEAF}}}"#)]),
        ),
        ("the when list is empty", enchantments(&[case("[]")])),
        (
            "the component is unknown",
            item(&format!(
                r#""component": "mcrs:unknown", "cases": [{}]"#,
                case("{}")
            )),
        ),
        (
            "the component is transient",
            item(&format!(
                r#""component": "minecraft:creative_slot_lock", "cases": [{}]"#,
                case("{}")
            )),
        ),
        (
            "a level is zero",
            enchantments(&[case(r#"{"minecraft:sharpness": 0}"#)]),
        ),
        (
            "a bad case spoils the valid case",
            enchantments(&[case(SHARP), case(r#"{"minecraft:sharpness": 0}"#)]),
        ),
        (
            "a static entry is unknown",
            item(&format!(
                r#""component": "minecraft:potion_contents", "cases": [{}]"#,
                case(r#"{"potion": "mcrs:unknown"}"#)
            )),
        ),
        (
            "two equal values in two cases",
            enchantments(&[case(SHARP), case(SHARP)]),
        ),
        (
            "two equal values of an unknown entry",
            enchantments(&[case(CUSTOM), case(CUSTOM)]),
        ),
        (
            "two equal values in one list",
            enchantments(&[case(&format!("[{SHARP}, {SHARP}]"))]),
        ),
    ];
    load(&rows, false);
}

#[test]
fn a_value_the_world_judges_or_a_spelling_loads() {
    let rows = [
        (
            "a name without a namespace",
            item(&format!(
                r#""component": "enchantments", "cases": [{}]"#,
                case(SHARP)
            )),
        ),
        (
            "an unknown tag of a static registry",
            item(&format!(
                r#""component": "minecraft:repairable", "cases": [{}]"#,
                case(r##"{"items": "#mcrs:unknown"}"##)
            )),
        ),
        (
            "the colour spellings are two values",
            item(&format!(
                r#""component": "minecraft:custom_name", "cases": [{}, {}]"#,
                case(r#"{"text": "x", "color": "red"}"#),
                case(r##"{"text": "x", "color": "#FF5555"}"##)
            )),
        ),
    ];
    load(&rows, true);
}

#[test]
fn the_two_saved_forms_of_one_text_are_one_case_value() {
    let item = select_file("minecraft:custom_name", &[r#""x""#, r#"{"text": "x"}"#]);
    assert!(ClientItem::parse(item.as_bytes()).is_err());
}
