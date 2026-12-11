use bevy_asset::AssetServer;
use bevy_asset::io::AssetSourceId;
use mcrs_minecraft_assets::asset::{CorpusReadError, read_json_corpus};
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_item::ItemDefinitions;
use mcrs_minecraft_item::definition::CORPUS_DIRECTORY;
use mcrs_minecraft_item_registries::item_definitions::{ItemCorpusError, from_files};
use mcrs_minecraft_item_registries::loaded_items::{
    LoadedItems, LoadedItemsError, items_from_files,
};
use mcrs_minecraft_item_table::{BakeError, ItemTable};
use mcrs_minecraft_registries::Registries;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ItemLoadError {
    #[error("no default asset source")]
    NoAssetSource,
    #[error(transparent)]
    Corpus(#[from] CorpusReadError),
    #[error(transparent)]
    Definitions(#[from] ItemCorpusError),
    #[error(transparent)]
    Table(#[from] BakeError),
    #[error("item {id} of the item corpus is not item {id} of the item registry")]
    ItemIdMismatch { id: u16 },
}

impl From<LoadedItemsError> for ItemLoadError {
    fn from(error: LoadedItemsError) -> Self {
        match error {
            LoadedItemsError::Definitions(error) => Self::Definitions(error),
            LoadedItemsError::Table(error) => Self::Table(error),
            LoadedItemsError::ItemIdMismatch { id } => Self::ItemIdMismatch { id },
        }
    }
}

fn read_corpus(asset_server: &AssetServer) -> Result<Vec<(String, Vec<u8>)>, ItemLoadError> {
    let source = asset_server
        .get_source(AssetSourceId::Default)
        .map_err(|_| ItemLoadError::NoAssetSource)?;
    Ok(read_json_corpus(source.reader(), CORPUS_DIRECTORY)?)
}

pub fn load_item_definitions(
    asset_server: &AssetServer,
    registries: &Registries,
    table: &ItemTable,
    blocks: &BlockDefinitions,
) -> Result<ItemDefinitions, ItemLoadError> {
    Ok(from_files(
        read_corpus(asset_server)?,
        registries,
        table,
        blocks,
    )?)
}

pub fn load_items(
    asset_server: &AssetServer,
    registries: &Registries,
    blocks: &BlockDefinitions,
) -> Result<LoadedItems, ItemLoadError> {
    Ok(items_from_files(
        read_corpus(asset_server)?,
        registries,
        blocks,
    )?)
}
