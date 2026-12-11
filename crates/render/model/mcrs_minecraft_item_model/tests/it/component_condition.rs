use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use mcrs_minecraft_item_model::item_model_asset::ClientItem;
use mcrs_minecraft_item_model::item_model_asset::DisplayContext;
use mcrs_minecraft_item_model::item_model_bake::BakedNode;
use mcrs_minecraft_item_model::item_model_bake::bake_all;
use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
use mcrs_minecraft_item_model::item_model_eval::Evaluator;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved_template;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_item_table::bake;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_set::atlas::SpriteRegistry;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use mcrs_minecraft_resource_set::vanilla_source::resource_files;
use serde::Deserialize;

fn item(fields: &str) -> String {
    format!(
        r#"{{"model": {{"type": "minecraft:condition", "property": "minecraft:component", {fields}, "on_true": {{"type": "minecraft:empty"}}, "on_false": {{"type": "minecraft:empty"}}}}}}"#
    )
}

#[test]
fn a_component_condition_reads_its_value_through_the_predicate_type() {
    let rows = [
        (
            r#""predicate": "minecraft:damage", "value": {"durability": {"min": 1}}"#,
            true,
        ),
        (
            r#""value": {"durability": {"min": 1}}, "predicate": "minecraft:damage""#,
            true,
        ),
        (
            r#""predicate": "minecraft:enchantments", "value": [{"enchantments": "minecraft:sharpness", "levels": 2}]"#,
            true,
        ),
        (
            r#""predicate": "minecraft:damage", "value": {"durability": "one"}"#,
            false,
        ),
        (
            r#""predicate": "minecraft:enchantments", "value": [{"levels": "two"}]"#,
            false,
        ),
        (r#""predicate": "minecraft:damage""#, false),
        (r#""predicate": "minecraft:unknown", "value": {}"#, false),
    ];
    for (fields, loads) in rows {
        let loaded = ClientItem::parse(item(fields).as_bytes());
        assert_eq!(loaded.is_ok(), loads, "{fields}: {:?}", loaded.err());
    }
}

struct WorldLookup;

impl NameLookup for WorldLookup {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        test_registries().id_of(table.registry(), name)
    }

    fn name(&self, _: NameTable, _: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        test_registries().tag_id_of(table.registry(), name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        Some(
            test_registries()
                .tag_name_of(table.registry(), id)?
                .as_location(),
        )
    }
}

const PROTOTYPES: [(&str, &str); 5] = [
    ("minecraft:stick", r#""minecraft:max_stack_size": 64"#),
    (
        "minecraft:diamond_sword",
        r#""minecraft:max_stack_size": 1, "minecraft:max_damage": 1561, "minecraft:damage": 0, "minecraft:enchantments": {}, "minecraft:attribute_modifiers": []"#,
    ),
    (
        "minecraft:leather_helmet",
        r#""minecraft:max_stack_size": 1, "minecraft:max_damage": 55, "minecraft:damage": 0, "minecraft:enchantments": {}"#,
    ),
    (
        "minecraft:potion",
        r#""minecraft:max_stack_size": 1, "minecraft:potion_contents": {}"#,
    ),
    (
        "minecraft:chest",
        r#""minecraft:max_stack_size": 64, "minecraft:container": []"#,
    ),
];

static TABLE: LazyLock<ItemTable> = LazyLock::new(|| {
    let ids: Vec<(u16, &str, &str)> = PROTOTYPES
        .iter()
        .map(|(name, components)| {
            let id = WorldLookup
                .id(NameTable::Item, ResourceLocation::read(name).unwrap())
                .unwrap();
            (id, *name, *components)
        })
        .collect();
    let last = ids.iter().map(|(id, _, _)| *id).max().unwrap();
    let sources: Vec<String> = (0..=last)
        .map(|id| {
            let (name, components) = ids
                .iter()
                .find(|(known, _, _)| *known == id)
                .map_or((format!("test:filler_{id}"), ""), |(_, name, components)| {
                    ((*name).to_owned(), components)
                });
            format!(
                r#"{{"minecraft:item": {{"description": {{"identifier": "{name}", "protocol_id": {id}}}, "components": {{{components}}}}}}}"#
            )
        })
        .collect();
    bake(
        sources.iter().map(|source| DefinitionFile {
            name: "test",
            bytes: source.as_bytes(),
        }),
        &WorldLookup,
    )
    .unwrap()
    .table
});

#[derive(Deserialize)]
struct Experiment {
    stacks: Vec<ExperimentStack>,
    conditions: Vec<ExperimentCondition>,
}

#[derive(Deserialize)]
struct ExperimentStack {
    name: String,
    item: String,
    patch: NbtTag,
}

#[derive(Deserialize)]
struct ExperimentCondition {
    name: String,
    fields: ConditionFields,
    load_after_tags: String,
    #[serde(default)]
    true_for: Vec<String>,
}

#[derive(Deserialize)]
struct ConditionFields {
    predicate: Option<String>,
    value: Option<NbtTag>,
}

impl ConditionFields {
    fn json(&self) -> String {
        let predicate = self
            .predicate
            .as_ref()
            .map(|predicate| format!(r#""predicate": "{predicate}""#));
        let value = self
            .value
            .as_ref()
            .map(|value| format!(r#""value": {}"#, serde_json::to_string(value).unwrap()));
        let fields: Vec<String> = predicate.into_iter().chain(value).collect();
        fields.join(", ")
    }
}

const NOT_IN_THE_KERNEL: [&str; 5] = [
    "custom_data_flag",
    "potion_healing",
    "container_sword",
    "container_sword_tag",
    "container_unknown_tag",
];

fn unknown_tag_names_no_entry() -> ExperimentCondition {
    ExperimentCondition {
        name: "imd_cond_003_unknown_tag_counts_no_element".to_owned(),
        fields: ConditionFields {
            predicate: Some("minecraft:attribute_modifiers".to_owned()),
            value: Some(
                serde_json::from_str(
                    r##"{"modifiers": {"count": [{"test": {"attribute": "#mcrs:unknown"}, "count": 0}]}}"##,
                )
                .unwrap(),
            ),
        },
        load_after_tags: "ok".to_owned(),
        true_for: [
            "sword",
            "sword_worn",
            "sword_no_damage",
            "sword_sharpness_3",
            "sword_sharpness_1",
            "sword_binding_curse",
        ]
        .map(str::to_owned)
        .to_vec(),
    }
}

fn expected_load(condition: &ExperimentCondition) -> bool {
    match condition.name.as_str() {
        "container_unknown_tag" => true,
        _ => condition.load_after_tags == "ok",
    }
}

fn expected_true_for(condition: &ExperimentCondition) -> Vec<&str> {
    match condition.name.as_str() {
        "sharpness_or_unknown" => vec!["sword_sharpness_3", "sword_sharpness_1"],
        "unknown_enchantment_tag" => Vec::new(),
        _ => condition.true_for.iter().map(String::as_str).collect(),
    }
}

fn experiment() -> Experiment {
    let path =
        Path::new(env!("MCRS_WORKSPACE_ROOT")).join("docs/spec/fixtures/item-model-component.json");
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn stack(entry: &ExperimentStack) -> ItemStack {
    let saved: NbtTag = serde_json::from_str(&format!(
        r#"{{"id": "{}", "count": 1, "components": {}}}"#,
        entry.item,
        serde_json::to_string(&entry.patch).unwrap()
    ))
    .unwrap();
    let template = read_saved_template(&saved, &WorldLookup)
        .unwrap_or_else(|error| panic!("{}: {error:?}", entry.name));
    ItemStack::normalize(template, &*TABLE)
}

#[test]
fn a_component_condition_follows_the_experiment_imd_cond_001_to_004_imd_test_001() {
    let mut experiment = experiment();
    experiment.conditions.push(unknown_tag_names_no_entry());
    let mut pack: ResourceSet = resource_files()
        .iter()
        .map(|(path, bytes)| (path.clone(), bytes.clone()))
        .collect();
    let mut failures = Vec::new();
    let mut loaded = Vec::new();
    for condition in &experiment.conditions {
        let file = item(&condition.fields.json());
        let loads = ClientItem::parse(file.as_bytes()).is_ok();
        if loads != expected_load(condition) {
            failures.push(format!("{}: loads is {loads}", condition.name));
        }
        if loads && !NOT_IN_THE_KERNEL.contains(&condition.name.as_str()) {
            pack.add_file(
                &format!("minecraft/items/condition_{}.json", condition.name),
                file.into_bytes(),
            )
            .unwrap();
            loaded.push(condition);
        }
    }
    let models = bake_all(&pack, &mut SpriteRegistry::default()).unwrap();
    let links = models.link(&WorldLookup, test_registries());
    let stacks: Vec<(&str, ItemStack)> = experiment
        .stacks
        .iter()
        .map(|entry| (entry.name.as_str(), stack(entry)))
        .collect();
    for condition in loaded {
        let BakedNode::Condition { property, .. } =
            models.get(&format!("minecraft:condition_{}", condition.name))
        else {
            panic!("{} is not a condition", condition.name);
        };
        let expected = expected_true_for(condition);
        for (name, stack) in &stacks {
            let evaluator = Evaluator {
                stack: StackWithTable::new(stack, &*TABLE),
                registries: Some(test_registries()),
                links: Some(&links),
                grass_colormap: None,
                context: ItemModelContext::new(DisplayContext::Gui),
            };
            let result = evaluator.condition(property);
            if result != expected.contains(name) {
                failures.push(format!("{} on {name}: {result}", condition.name));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
