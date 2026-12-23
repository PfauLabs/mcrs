use std::collections::BTreeMap;

use mcrs_minecraft_item::definition::CORPUS_DIRECTORY;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{EntryRef, Leaf, NameLookup, NameTable, ValueView, Values};
use mcrs_minecraft_item_shape_codec::{Saved, read_wire, write_wire};
use mcrs_minecraft_item_stack::{
    Count, ItemStack, ItemTemplate, Kind, PatchEntry, Prototypes, UndecodedWireValue,
};
use mcrs_minecraft_item_stack_fixtures::same_map;
use mcrs_minecraft_item_table::ItemDefinitionFile;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_resource::rl;
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::common::items;
use mcrs_minecraft_registry_fixtures::{test_corpus, test_item_table, test_registries};

const VALUE_LEVEL: u32 = 3;

fn files() -> Vec<(String, Vec<u8>)> {
    let root = std::fs::canonicalize("../../../..")
        .unwrap()
        .join("assets")
        .join(CORPUS_DIRECTORY);
    let mut files: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .map(|path| (path.display().to_string(), std::fs::read(&path).unwrap()))
        .collect();
    files.sort();
    files
}

fn every_prototype_writes_the_components_of_its_file() {
    let table = test_item_table();
    let names = RegistryNames::new(test_registries(), &table);
    for (path, bytes) in &files() {
        serde_json::from_slice::<ItemDefinitionFile>(bytes)
            .unwrap_or_else(|e| panic!("{path}: {e}"));
    }
    let files = raw_files();
    assert!(files.len() > 1000, "{} files", files.len());
    for (path, file) in &files {
        let prototype = table
            .prototypes()
            .get(usize::from(file.item.description.protocol_id))
            .unwrap_or_else(|| panic!("{path} has a prototype"));
        let mut written = NbtCompound::new();
        for opaque in prototype.opaque() {
            let kind = DataComponentType::ALL[usize::from(opaque.type_id)];
            let saved = Saved::new(SHAPES, ComponentType(opaque.type_id), &opaque.value, &names)
                .unwrap_or_else(|| panic!("{path}: {} is persistent", kind.location()));
            let json = serde_json::to_string(&saved)
                .unwrap_or_else(|e| panic!("{path}: {}: {e}", kind.location()));
            written.put(
                &kind.location().to_string(),
                serde_json::from_str::<NbtTag>(&json).unwrap(),
            );
        }
        let expected = NbtCompound {
            child_tags: file
                .item
                .components
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        };
        assert!(
            same_map(&written, &expected),
            "{path}\n{written:?}\n{expected:?}"
        );
    }
}

#[derive(Deserialize)]
struct ReportedRegistry {
    entries: BTreeMap<String, ReportedEntry>,
}

#[derive(Deserialize)]
struct ReportedEntry {
    protocol_id: usize,
}

fn reported_items() -> Vec<String> {
    let mut report: BTreeMap<String, ReportedRegistry> = serde_json::from_slice(include_bytes!(
        "../../../../../../../assets/mcrs/reports/registries.json"
    ))
    .unwrap();
    let items = report
        .remove("minecraft:item")
        .expect("the registries report has an item registry");
    let mut names = vec![String::new(); items.entries.len()];
    for (name, entry) in items.entries {
        names[entry.protocol_id] = name;
    }
    names
}

fn ids_are_dense_and_named() {
    let items = items();
    let reported = reported_items();
    assert_eq!(items.len(), files().len());
    assert_eq!(items.len(), reported.len());
    for (index, entry) in items.iter().enumerate() {
        assert_eq!(reported[index], entry.identifier.as_str());
        assert_eq!(entry.id.index(), index, "{}", entry.identifier);
        assert_eq!(items.id_of(entry.identifier.as_str()), Some(entry.id));
        assert!(std::ptr::eq(items.get(entry.id).unwrap(), entry));
    }
    assert_eq!(items.id_of("minecraft:air"), Some(Item::Air.id()));
    assert_eq!(items.id_of("minecraft:nothing"), None);
}

fn every_prototype_kind_is_round_tripped_by_the_protocol() {
    let table = test_item_table();
    let names = RegistryNames::new(test_registries(), &table);
    for (item, prototype) in table.prototypes().iter().enumerate() {
        for opaque in prototype.opaque() {
            let component = ComponentType(opaque.type_id);
            let kind = DataComponentType::ALL[usize::from(opaque.type_id)];
            assert!(kind.is_persistent(), "item {item}: {}", kind.location());
            let mut wire = Vec::new();
            write_wire(&SHAPES, component, &opaque.value, &names, &mut wire)
                .unwrap_or_else(|error| panic!("item {item}: {}: {error:?}", kind.location()));
            let mut read = Vec::new();
            read_wire(
                &SHAPES,
                component,
                &mut wire.as_slice(),
                VALUE_LEVEL,
                &names,
                &mut read,
            )
            .unwrap_or_else(|error| panic!("item {item}: {}: {error:?}", kind.location()));
            assert_eq!(read, opaque.value, "item {item}: {}", kind.location());
        }
    }
}

fn block_placers_and_remainders_resolve() {
    let (blocks, items) = test_corpus();
    let shulker = items
        .get(items.id_of("minecraft:shulker_box").unwrap())
        .unwrap();
    assert_eq!(
        shulker.block_placer,
        Some(
            blocks
                .block("minecraft:shulker_box")
                .unwrap()
                .default_state_id
        )
    );
    assert_eq!(shulker.container_slots, Some(27));
    let hopper = items.get(items.id_of("minecraft:hopper").unwrap()).unwrap();
    assert_eq!(hopper.container_slots, Some(5));
    let bucket = items
        .get(items.id_of("minecraft:water_bucket").unwrap())
        .unwrap();
    assert_eq!(bucket.block_placer, None);
    assert_eq!(
        bucket.crafting_remainder.as_ref().unwrap().kind,
        Kind(Item::Bucket.id().number())
    );
    assert!(items.iter().filter(|e| e.block_placer.is_some()).count() > 1000);
}

fn the_plainest_item_carries_the_common_components() {
    use DataComponentType::*;
    let table = test_item_table();
    let stick = Kind(table.id(NameTable::Item, rl!("minecraft:stick")).unwrap());
    let template = ItemTemplate::new(stick, Count::ONE);
    let stack = StackWithTable::of_template(&template, &table);
    let view = |kind: DataComponentType| {
        ValueView::of(stack.value(ComponentType(kind.id().number())).unwrap()).unwrap()
    };
    fn leaf(view: ValueView<'_>) -> Leaf<'_> {
        match view {
            ValueView::Leaf(leaf) => leaf,
            other => panic!("{other:?} is not a leaf"),
        }
    }
    let field = |kind: DataComponentType, index: u8| {
        let ValueView::Record(record) = view(kind) else {
            panic!("{} is not a record", kind.location());
        };
        ValueView::of(record.field(index).unwrap()).unwrap()
    };
    fn empty(view: ValueView<'_>) -> bool {
        match view {
            ValueView::Elements(elements) => elements.len() == 0,
            ValueView::Entries(entries) => entries.len() == 0,
            _ => false,
        }
    }
    assert_eq!(leaf(view(MaxStackSize)), Leaf::Int(64));
    assert!(empty(view(Lore)));
    assert!(empty(view(Enchantments)));
    assert_eq!(leaf(view(RepairCost)), Leaf::Int(0));
    assert_eq!(leaf(field(UseEffects, 0)), Leaf::Bool(false));
    assert_eq!(leaf(field(UseEffects, 1)), Leaf::Bool(true));
    assert_eq!(leaf(field(UseEffects, 2)), Leaf::Float(0.2));
    assert!(empty(view(AttributeModifiers)));
    assert!(matches!(leaf(view(Rarity)), Leaf::Word(word) if word.name == "common"));
    let break_sound = RegistryNames::new(test_registries(), &table)
        .id(NameTable::SoundEvent, rl!("minecraft:entity.item.break"))
        .unwrap();
    assert!(matches!(
        view(BreakSound),
        ValueView::Entry(EntryRef::Id(id)) if id == i32::from(break_sound)
    ));
    assert_eq!(leaf(field(TooltipDisplay, 0)), Leaf::Bool(true));
    assert_eq!(leaf(field(TooltipDisplay, 1)), Leaf::Bool(false));
    assert!(empty(field(TooltipDisplay, 2)));

    let prototype = table.prototype(stick).unwrap();
    assert!(!prototype.is_empty());
    let mut restated = ItemTemplate::new(stick, Count::ONE);
    for opaque in prototype.opaque() {
        restated.put_entry(PatchEntry::Value(UndecodedWireValue::new(
            ComponentType(opaque.type_id),
            opaque.value.clone(),
        )));
    }
    assert!(ItemStack::normalize(restated, &table).patch().is_empty());
}

fn a_repeated_identifier_fails_to_load() {
    let (blocks, _) = test_corpus();
    let mut files = files();
    let stick = files
        .iter()
        .position(|(path, _)| path.ends_with("/stick.json"))
        .unwrap();
    let last = files.len() - 1;
    let stick_json: serde_json::Value = serde_json::from_slice(&files[stick].1).unwrap();
    files[last] = (
        "forged/stick.json".to_owned(),
        serde_json::to_vec(&stick_json).unwrap(),
    );
    let error = mcrs_minecraft_item_registries::item_definitions::from_files(
        files,
        test_registries(),
        &test_item_table(),
        blocks,
    )
    .unwrap_err();
    assert!(
        matches!(
            &error,
            mcrs_minecraft_item_registries::item_definitions::ItemCorpusError::DuplicateIdentifier { item, file }
                if item == "minecraft:stick" && file == "forged/stick.json"
        ),
        "{error}"
    );
}

#[test]
fn the_item_corpus_resolves_against_the_block_corpus() {
    every_prototype_writes_the_components_of_its_file();
    ids_are_dense_and_named();
    every_prototype_kind_is_round_tripped_by_the_protocol();
    block_placers_and_remainders_resolve();
    the_plainest_item_carries_the_common_components();
    a_repeated_identifier_fails_to_load();
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    #[expect(
        dead_code,
        reason = "the corpus file is read with deny_unknown_fields, so its format version is declared and never read"
    )]
    format_version: IgnoredAny,
    #[serde(rename = "minecraft:item")]
    item: RawItem,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawItem {
    description: RawDescription,
    components: BTreeMap<String, NbtTag>,
    #[expect(
        dead_code,
        reason = "the corpus file is read with deny_unknown_fields, so the key is declared and never read"
    )]
    block_placer: Option<IgnoredAny>,
    #[expect(
        dead_code,
        reason = "the corpus file is read with deny_unknown_fields, so the key is declared and never read"
    )]
    crafting_remainder: Option<IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDescription {
    identifier: String,
    protocol_id: u16,
}

fn raw_files() -> Vec<(String, RawFile)> {
    files()
        .into_iter()
        .map(|(path, bytes)| {
            let file = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
            (path, file)
        })
        .collect()
}

fn assert_no_mismatches(what: &str, mismatches: Vec<String>) {
    assert!(
        mismatches.is_empty(),
        "{} {what}:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

fn definition_files_are_named_after_their_identifier(files: &[(String, RawFile)]) {
    let mismatches = files
        .iter()
        .filter_map(|(path, file)| {
            let identifier = &file.item.description.identifier;
            let stem = std::path::Path::new(path).file_stem()?.to_str()?;
            (identifier.strip_prefix("minecraft:") != Some(stem))
                .then(|| format!("{path}: identifier is {identifier}"))
        })
        .collect();
    assert_no_mismatches("files not named after their identifier", mismatches);
}

fn definition_prototypes_state_no_removal_key(files: &[(String, RawFile)]) {
    let mismatches = files
        .iter()
        .flat_map(|(path, file)| {
            file.item
                .components
                .keys()
                .filter(|key| key.starts_with('!'))
                .map(move |key| format!("{path}: {key}"))
        })
        .collect();
    assert_no_mismatches("removal keys in a prototype", mismatches);
}

fn definition_protocol_ids_match_the_registries_report(files: &[(String, RawFile)]) {
    let items = reported_items();
    let mismatches = files
        .iter()
        .filter_map(|(path, file)| {
            let description = &file.item.description;
            let registered = items.get(usize::from(description.protocol_id));
            (registered.map(String::as_str) != Some(description.identifier.as_str())).then(|| {
                format!(
                    "{path}: protocol_id {} is {registered:?} in the registries report",
                    description.protocol_id
                )
            })
        })
        .collect();
    assert_no_mismatches("items with a different protocol id", mismatches);
}

#[test]
fn the_definition_files_agree_with_their_names_and_the_registries_report() {
    let files = raw_files();
    assert!(!files.is_empty(), "no item definition was read");
    definition_files_are_named_after_their_identifier(&files);
    definition_prototypes_state_no_removal_key(&files);
    definition_protocol_ids_match_the_registries_report(&files);
}
