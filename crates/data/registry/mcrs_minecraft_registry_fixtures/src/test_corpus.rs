#![expect(
    clippy::expect_used,
    reason = "test support reports a failure by panicking"
)]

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
use mcrs_minecraft_registries::Tags;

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
    &test_corpus().0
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
    &loaded_corpus().0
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

pub fn block_and_props(text: &str) -> Option<(&str, Vec<(&str, &str)>)> {
    let Some((block, props)) = text.trim().split_once('[') else {
        return Some((text.trim(), Vec::new()));
    };
    let props = props
        .strip_suffix(']')?
        .split(',')
        .map(|pair| {
            let (name, value) = pair.split_once('=')?;
            Some((name.trim(), value.trim()))
        })
        .collect::<Option<Vec<_>>>()?;
    Some((block, props))
}

pub fn block_state_in(blocks: &BlockDefinitions, text: &str) -> Option<BlockStateId> {
    let (name, props) = block_and_props(text)?;
    let entry = if name.contains(':') {
        blocks.block(name)?
    } else {
        blocks.block(&format!("minecraft:{name}"))?
    };
    props
        .into_iter()
        .try_fold(entry.default_state_id, |state, (key, value)| {
            entry.with_text(state, key, value)
        })
}

pub fn test_item_table() -> ItemTable {
    loaded_corpus().1
}

fn loaded_corpus() -> &'static ((Blocks, Items), ItemTable) {
    static CORPUS: OnceLock<((Blocks, Items), ItemTable)> = OnceLock::new();
    CORPUS.get_or_init(|| {
        let registries = test_registries();
        let block_names = Block::ALL
            .iter()
            .map(|entry| entry.as_static_str())
            .collect::<Vec<_>>();
        let (blocks, _) = build_block_definitions(&block_names, read_json_directory(BLOCK_CORPUS))
            .expect("the block corpus loads");
        let items = items_from_files(read_json_directory(ITEM_CORPUS), registries, &blocks)
            .expect("the item corpus loads");
        (
            (Blocks(Arc::new(blocks)), Items(Arc::new(items.definitions))),
            items.table,
        )
    })
}

pub fn read_json_directory(directory: &str) -> Vec<(String, Vec<u8>)> {
    let root = Path::new(concat!(env!("MCRS_WORKSPACE_ROOT"), "/assets")).join(directory);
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
});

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
