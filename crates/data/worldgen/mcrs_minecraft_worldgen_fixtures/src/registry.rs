use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_builtin as builtin;
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::built_json::built_json;
use crate::corpus_path::{corpus_path, packs, worldgen_dir};
use crate::files_with_extension::json_files;
use crate::reencode::reencode;

fn id_of(base: &Path, path: &Path) -> ResourceLocationBuf {
    let relative = path.strip_prefix(base).expect("the file is under the base");
    let name = relative
        .with_extension("")
        .to_string_lossy()
        .replace('\\', "/");
    ResourceLocationBuf::read(&format!("minecraft:{name}")).expect("a corpus path is a valid id")
}

fn worldgen_roots() -> impl Iterator<Item = PathBuf> {
    std::iter::once(worldgen_dir()).chain(
        packs()
            .into_iter()
            .map(|pack| pack.join("minecraft/worldgen")),
    )
}

fn entries(folder: &str) -> BTreeMap<ResourceLocationBuf, Vec<u8>> {
    let mut entries = BTreeMap::new();
    let mut shipped: BTreeMap<ResourceLocationBuf, PathBuf> = BTreeMap::new();
    let mut from_packs = Vec::new();
    for (at, root) in worldgen_roots().enumerate() {
        let base = root.join(folder);
        if !base.is_dir() {
            continue;
        }
        for path in json_files(&base) {
            let id = id_of(&base, &path);
            if let Some(first) = shipped.insert(id.clone(), path.clone()) {
                panic!(
                    "{id} is shipped by both {} and {}",
                    first.display(),
                    path.display()
                );
            }
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            if at == 0 {
                entries.insert(id, bytes);
            } else {
                from_packs.push((id, bytes));
            }
        }
    }
    entries.extend(built_json(folder));
    entries.extend(from_packs);
    entries
}

pub fn registry<T: DeserializeOwned>(folder: &str) -> BTreeMap<ResourceLocationBuf, T> {
    entries(folder)
        .into_iter()
        .map(|(id, bytes)| {
            let parsed =
                serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{folder}/{id}: {e}"));
            (id, parsed)
        })
        .collect()
}

pub fn read<T: DeserializeOwned>(folder: &str, id: &ResourceLocationBuf) -> T {
    let path = format!("{}/worldgen/{folder}/{}.json", id.namespace(), id.path());
    let bytes = packs()
        .into_iter()
        .find_map(|root| std::fs::read(root.join(&path)).ok())
        .or_else(|| builtin::asset(&path))
        .or_else(|| built_json(folder).remove(id))
        .or_else(|| std::fs::read(corpus_path(&path)).ok())
        .unwrap_or_else(|| panic!("{path} is neither shipped nor built in"));
    serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"))
}

pub fn round_trips<T: DeserializeOwned + serde::Serialize>(folder: &str) -> usize {
    let entries = entries(folder);
    for (id, bytes) in &entries {
        let raw: serde_json::Value =
            serde_json::from_slice(bytes).unwrap_or_else(|e| panic!("{folder}/{id}: {e}"));
        let parsed: T =
            serde_json::from_slice(bytes).unwrap_or_else(|e| panic!("{folder}/{id}: {e}"));
        assert_eq!(reencode(&parsed), raw, "{folder}/{id} does not round-trip");
    }
    entries.len()
}
