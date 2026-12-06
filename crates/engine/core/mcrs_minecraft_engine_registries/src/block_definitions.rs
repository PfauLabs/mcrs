use bevy_asset::AssetServer;
use bevy_asset::io::AssetSourceId;
use bevy_platform::time::Instant;
use mcrs_minecraft_assets::asset::{CorpusReadError, read_json_corpus};
use mcrs_minecraft_block::definition::{
    BlockDefinitions, CORPUS_DIRECTORY, LoadError, LoadReport, build_block_definitions,
};
use mcrs_minecraft_block_key::block_keys::Block;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BlockLoadError {
    #[error("the default asset source is missing")]
    NoAssetSource,
    #[error(transparent)]
    Corpus(#[from] CorpusReadError),
    #[error(transparent)]
    Definitions(#[from] LoadError),
}

pub fn load_block_definitions(
    asset_server: &AssetServer,
) -> Result<(BlockDefinitions, LoadReport), BlockLoadError> {
    let started = Instant::now();
    let source = asset_server
        .get_source(AssetSourceId::Default)
        .map_err(|_| BlockLoadError::NoAssetSource)?;
    let corpus = read_json_corpus(source.reader(), CORPUS_DIRECTORY)?;
    let (definitions, mut report) = build_block_definitions(
        &Block::ALL
            .iter()
            .map(|entry| entry.as_static_str())
            .collect::<Vec<_>>(),
        corpus,
    )?;
    report.elapsed = started.elapsed();
    Ok((definitions, report))
}
