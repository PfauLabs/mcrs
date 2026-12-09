#[cfg(not(target_family = "wasm"))]
mod test_corpus;
#[cfg(not(target_family = "wasm"))]
mod test_registries;

#[cfg(not(target_family = "wasm"))]
pub use test_corpus::{read_json_directory, test_corpus, test_item_table};
#[cfg(not(target_family = "wasm"))]
pub use test_registries::{
    assets, datapack_report, declared_registries, every_registry, from_pack, key_of, load_received,
    load_registries, load_stacked, loaded_names, read_named, registries_declaring, sent_by,
    tag_members, test_additions, test_known_packs, test_network, test_packs, test_registries,
    test_registries_with, workspace_root,
};
