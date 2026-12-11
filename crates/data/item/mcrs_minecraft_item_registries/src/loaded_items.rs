use alloc::string::String;
use alloc::vec::Vec;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_item::ItemDefinitions;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_table::{BakeError, DefinitionFile, ItemTable, bake};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;

use crate::item_definitions::{ItemCorpusError, from_files};
use crate::registry_names::RegistryNames;

pub struct LoadedItems {
    pub definitions: ItemDefinitions,
    pub table: ItemTable,
}

#[derive(Debug, thiserror::Error)]
pub enum LoadedItemsError {
    #[error(transparent)]
    Definitions(#[from] ItemCorpusError),
    #[error(transparent)]
    Table(#[from] BakeError),
    #[error("item {id} of the item corpus is not item {id} of the item registry")]
    ItemIdMismatch { id: u16 },
}

pub fn items_from_files(
    files: Vec<(String, Vec<u8>)>,
    registries: &Registries,
    blocks: &BlockDefinitions,
) -> Result<LoadedItems, LoadedItemsError> {
    let baked = bake(
        files
            .iter()
            .map(|(name, bytes)| DefinitionFile { name, bytes }),
        &RegistryNames::without_items(registries),
    )?;
    check_item_ids(&baked.table, registries)?;
    Ok(LoadedItems {
        definitions: from_files(files, registries, &baked.table, blocks)?,
        table: baked.table,
    })
}

fn check_item_ids(table: &ItemTable, registries: &Registries) -> Result<(), LoadedItemsError> {
    let registry = ResourceLocation::read("minecraft:item")
        .ok()
        .and_then(|key| registries.names_of(key));
    for id in 0..=u16::MAX {
        let corpus = table.name(NameTable::Item, id);
        let registered = registry
            .and_then(|names| names.get(usize::from(id)))
            .map(|name| name.as_location());
        if corpus != registered {
            return Err(LoadedItemsError::ItemIdMismatch { id });
        }
        if corpus.is_none() {
            return Ok(());
        }
    }
    Ok(())
}
