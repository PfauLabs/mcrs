#[cfg(not(target_family = "wasm"))]
mod corpus_biomes;
#[cfg(not(target_family = "wasm"))]
mod corpus_error;
#[cfg(not(target_family = "wasm"))]
mod empty_block_host;
#[cfg(not(target_family = "wasm"))]
mod registries_over;
#[cfg(not(target_family = "wasm"))]
mod registry_lookup;
mod sorted;
mod sorted_json;
#[cfg(not(target_family = "wasm"))]
mod test_corpus;
#[cfg(not(target_family = "wasm"))]
mod test_registries;

#[cfg(not(target_family = "wasm"))]
pub use corpus_biomes::{Biomes, biome_id, biome_tags, biomes_of, corpus_biomes, corpus_climate};
#[cfg(not(target_family = "wasm"))]
pub use corpus_error::CorpusError;
#[cfg(not(target_family = "wasm"))]
pub use empty_block_host::empty_block_host;
#[cfg(not(target_family = "wasm"))]
pub use registries_over::{biome_registry, preset_ids, registries_over, registry_numbered_as};
#[cfg(not(target_family = "wasm"))]
pub use registry_lookup::RegistryLookup;
pub use sorted::sorted;
pub use sorted_json::sorted_json;
#[cfg(not(target_family = "wasm"))]
pub use test_corpus::{
    SWORD_TABLE, TestCorpus, block_state, block_tags, blocks, corpus, corpus_state_of, item_kind,
    item_table, read_json_directory, sword, test_corpus, test_item_table,
};
#[cfg(not(target_family = "wasm"))]
pub use test_registries::{
    ReadNamedError, Stability, TestLoaded, assets, datapack_report, declared_registries,
    every_registry, from_pack, key_of, load_received, load_registries, loaded_names, read_named,
    registries_declaring, registry_id, sent_by, tag_members, test_additions, test_known_packs,
    test_network, test_packs, test_registries, test_registries_with,
};
