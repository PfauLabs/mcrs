#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub use crate::test_registries::{
    assets, datapack_report, declared_registries, every_registry, from_pack, key_of, load_received,
    load_registries, load_stacked, loaded_names, read_named, registries_declaring, sent_by,
    tag_members, test_additions, test_known_packs, test_network, test_packs, test_registries,
    test_registries_with, workspace_root,
};
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub use mcrs_minecraft_registry_load::RegistryLoadError;
