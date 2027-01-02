#![expect(
    clippy::expect_used,
    reason = "test support reports a failure by panicking"
)]

use mcrs_minecraft_dev_machine::workspace_root;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::{Arc, LazyLock, OnceLock};

use mcrs_minecraft_block::definition::{
    BlockDefinitions, Blocks, CORPUS_DIRECTORY as BLOCK_CORPUS, build_block_definitions,
};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_item::definition::CORPUS_DIRECTORY as ITEM_CORPUS;
use mcrs_minecraft_registries::{Registries, Tags};

use crate::registry_lookup::RegistryLookup;
use crate::test_registries::test_registries;
use mcrs_minecraft_item_registries::loaded_items::items_from_files;
use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
use mcrs_minecraft_item_table::{DefinitionFile, ItemTable};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_voxel::BlockStateId;

pub fn corpus() -> &'static BlockDefinitions {
    &blocks().0
}

pub fn corpus_state_of(voxel: VoxelId) -> Option<BlockStateId> {
    BlockStateId::checked(voxel.0, corpus().state_count())
}

pub fn blocks() -> &'static Blocks {
    &TEST_CORPUS.definitions.0
}

pub fn block_tags() -> Option<&'static Tags<Block>> {
    static TAGS: OnceLock<Tags<Block>> = OnceLock::new();
    if let Some(tags) = TAGS.get() {
        return Some(tags);
    }
    let tags = test_registries().tags::<Block>()?;
    Some(TAGS.get_or_init(|| tags))
}

pub fn test_corpus() -> &'static (Blocks, Items) {
    &TEST_CORPUS.definitions
}

pub fn block_state(block: &str, properties: &[(&str, &str)]) -> BlockStateId {
    let entry = corpus().block(block).expect("a vanilla block");
    properties
        .iter()
        .fold(entry.default_state_id, |state, (name, value)| {
            entry
                .with_text(state, name, value)
                .expect("the block has the property value")
        })
}

pub fn test_item_table() -> ItemTable {
    TEST_CORPUS.item_table
}

pub struct TestCorpus {
    pub definitions: (Blocks, Items),
    pub item_table: ItemTable,
}

impl TestCorpus {
    pub fn over(registries: &Registries) -> Self {
        let block_names = Block::ALL
            .iter()
            .map(|entry| entry.as_static_str())
            .collect::<Vec<_>>();
        let (blocks, _) = build_block_definitions(&block_names, read_json_directory(BLOCK_CORPUS))
            .expect("the block corpus loads");
        let items = items_from_files(read_json_directory(ITEM_CORPUS), registries, &blocks)
            .expect("the item corpus loads");
        TestCorpus {
            definitions: (Blocks(Arc::new(blocks)), Items(Arc::new(items.definitions))),
            item_table: items.table,
        }
    }
}

static TEST_CORPUS: LazyLock<TestCorpus> = LazyLock::new(|| TestCorpus::over(test_registries()));

pub fn read_json_directory(directory: &str) -> Vec<(String, Vec<u8>)> {
    let root = workspace_root()
        .expect("the working directory lies inside the workspace")
        .join("assets")
        .join(directory);
    let mut names: Vec<OsString> = fs::read_dir(&root)
        .expect("the corpus directory is readable")
        .map(|entry| {
            entry
                .expect("the corpus directory lists its entries")
                .file_name()
        })
        .filter(|name| !name.to_string_lossy().starts_with('.'))
        .filter(|name| Path::new(name).extension().is_some_and(|ext| ext == "json"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let bytes = fs::read(root.join(&name)).expect("the corpus file is readable");
            (
                Path::new(directory).join(&name).display().to_string(),
                bytes,
            )
        })
        .collect()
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

pub static SWORD_TABLE: LazyLock<ItemTable> = LazyLock::new(|| {
    let sword = item_kind("minecraft:diamond_sword");
    let stick = item_kind("minecraft:stick");
    item_table((0..=sword.0.max(stick.0)).map(|id| {
        if id == sword.0 {
            ("minecraft:diamond_sword".to_owned(), SWORD_COMPONENTS)
        } else if id == stick.0 {
            ("minecraft:stick".to_owned(), STICK_COMPONENTS)
        } else {
            (format!("test:filler_{id}"), "{}")
        }
    }))
});

pub fn item_table<'a>(items: impl IntoIterator<Item = (String, &'a str)>) -> ItemTable {
    let sources: Vec<String> = (0u16..)
        .zip(items)
        .map(|(id, (name, components))| {
            format!(
                r#"{{"format_version": "1.21.130", "minecraft:item": {{"description": {{"identifier": "{name}", "protocol_id": {id}}}, "components": {components}}}}}"#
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
}

pub fn item_kind(name: &str) -> Kind {
    let location = |text| ResourceLocation::read(text).expect("a resource location");
    Kind(
        test_registries()
            .id_of(location("minecraft:item"), location(name))
            .expect("a vanilla item"),
    )
}

pub fn sword() -> ItemStack {
    ItemStack::new(
        item_kind("minecraft:diamond_sword"),
        Count::new(1).expect("a count above zero"),
    )
}
