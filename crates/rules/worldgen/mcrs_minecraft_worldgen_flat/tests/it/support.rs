use std::path::PathBuf;
use std::sync::LazyLock;

use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_heightmap::{HeightmapPredicates, heightmap_predicates};
use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
use mcrs_minecraft_worldgen_flat::{FlatGenerator, FlatSettings};
use serde::Deserialize;

#[derive(Deserialize)]
struct DimensionFile {
    generator: FlatGenerator,
}

pub fn fixture_dir(pack: &str, namespace: &str) -> PathBuf {
    std::path::Path::new("../../../..")
        .join("docs/spec/fixtures/flat-generator")
        .join(pack)
        .join("data")
        .join(namespace)
        .join("dimension")
}

pub fn fixture_generator(pack: &str, namespace: &str, name: &str) -> Option<FlatGenerator> {
    let path = fixture_dir(pack, namespace).join(format!("{name}.json"));
    let text = std::fs::read_to_string(path).ok()?;
    let dimension: DimensionFile = serde_json::from_str(&text).ok()?;
    Some(dimension.generator)
}

pub fn fixture_settings(pack: &str, namespace: &str, name: &str) -> Option<FlatSettings> {
    let generator = fixture_generator(pack, namespace, name)?;
    FlatSettings::read(&generator.settings, blocks(), test_registries()).ok()
}

pub fn blocks() -> &'static BlockDefinitions {
    &test_corpus().0.0
}

pub fn predicates() -> Option<&'static HeightmapPredicates> {
    static PREDICATES: LazyLock<Option<HeightmapPredicates>> = LazyLock::new(|| {
        let tags = test_registries().tags::<Block>()?;
        Some(heightmap_predicates(&test_corpus().0, &tags))
    });
    PREDICATES.as_ref()
}
