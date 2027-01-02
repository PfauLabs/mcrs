#![expect(
    clippy::unwrap_used,
    reason = "test support reports a failure by panicking"
)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use mcrs_minecraft_client_jar::{OBJECTS, PinnedGroup, is_resource, pinned_assets, resolve};
use mcrs_minecraft_dev_machine::workspace_root;
use mcrs_minecraft_entity_library::{EntityPack, host_properties};
use mcrs_minecraft_resource_set::block_entity_model::BlockEntityModels;
use mcrs_minecraft_resource_set::resource_set::{BLOCK_ENTITY_DIRECTORIES, ResourceSet};
use mcrs_zip::Files;

static RESOURCES: LazyLock<Arc<ResourceSet>> = LazyLock::new(|| {
    let set = ResourceSet::from_files(resource_files().iter().cloned()).unwrap();
    let assets = workspace_root().unwrap().join("assets");
    let mut layer = HashMap::new();
    for directory in BLOCK_ENTITY_DIRECTORIES {
        read_tree(&assets, directory, &mut layer);
    }
    Arc::new(set.with_block_entity_models(BlockEntityModels::from_files(&layer).models))
});

#[must_use]
pub fn resource_files() -> &'static Files {
    static FILES: LazyLock<Files> = LazyLock::new(|| {
        let mut files = resolve(is_resource).unwrap();
        for group in PinnedGroup::ALL {
            let layer = pinned_assets(group, OBJECTS);
            assert!(layer.failures.is_empty(), "{:?}", layer.failures);
            let layer = layer.files;
            files.retain(|(name, _)| layer.iter().all(|(above, _)| above != name));
            files.extend(layer);
        }
        files
    });
    &FILES
}

#[must_use]
pub fn resource_set() -> &'static ResourceSet {
    &RESOURCES
}

#[must_use]
pub fn shared_resource_set() -> Arc<ResourceSet> {
    Arc::clone(&RESOURCES)
}

#[must_use]
pub fn entity_pack() -> &'static EntityPack {
    static PACK: LazyLock<EntityPack> =
        LazyLock::new(|| EntityPack::read(resource_set().files(), &host_properties().unwrap()));
    &PACK
}

fn read_tree(root: &Path, directory: &str, files: &mut HashMap<String, Vec<u8>>) {
    let mut pending = vec![root.join(directory)];
    while let Some(at) = pending.pop() {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let key = path.strip_prefix(root).unwrap().to_string_lossy();
            files.insert(key.replace('\\', "/"), std::fs::read(&path).unwrap());
        }
    }
}
