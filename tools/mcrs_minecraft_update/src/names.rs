use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use mcrs_minecraft_reports::{Datapack, Names};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_zip::Directory;
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::corpus;
use crate::error::UpdateError;

const PREFIX: &str = "data/minecraft/";
const EXPERIMENTAL_PACKS: &str = "datapacks/";
const TAGS: &str = "tags/";
const NAMESPACE: &str = "minecraft:";
const WORLD_PRESET: &str = "minecraft:worldgen/world_preset";
const DIMENSION: &str = "minecraft:dimension";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorldPreset {
    dimensions: BTreeMap<String, IgnoredAny>,
}

pub fn from_jar(jar: &[u8], datapack: &Datapack) -> Result<Names, UpdateError> {
    let mut directories = HashMap::new();
    let mut names = Names::default();
    for (registry, flags) in &datapack.registries {
        let path =
            registry
                .strip_prefix(NAMESPACE)
                .ok_or_else(|| UpdateError::ForeignRegistry {
                    registry: registry.clone(),
                })?;
        directories.insert(path, registry.as_str());
        if flags.elements {
            names.entries.insert(registry.clone(), BTreeSet::new());
        }
    }

    let files = Directory::of(jar)?.read(jar, |name| {
        name.strip_prefix(PREFIX)
            .is_some_and(|path| path.ends_with(".json") && !path.starts_with(EXPERIMENTAL_PACKS))
    })?;
    let mut dimensions = BTreeSet::new();
    for (name, bytes) in files {
        let path = name
            .strip_prefix(PREFIX)
            .and_then(|path| path.strip_suffix(".json"))
            .ok_or_else(|| {
                UpdateError::Invalid(format!("{name}: not a json file of the data pack"))
            })?;
        corpus::check(&name, path)?;
        let (tag, path) = match path.strip_prefix(TAGS) {
            Some(path) => (true, path),
            None => (false, path),
        };
        let Some((registry, below)) = locate(&directories, path) else {
            if tag {
                return Err(UpdateError::TagWithoutRegistry { name });
            }
            continue;
        };
        let identifier = identifier(&name, below)?;
        if tag {
            names
                .tags
                .entry(registry.to_owned())
                .or_default()
                .insert(identifier);
        } else if let Some(entries) = names.entries.get_mut(registry) {
            entries.insert(identifier);
            if registry == WORLD_PRESET {
                let preset: WorldPreset = serde_json::from_slice(&bytes)
                    .map_err(|error| UpdateError::json(&name, error))?;
                for dimension in preset.dimensions.into_keys() {
                    dimensions.insert(identifier_of(&name, &dimension)?);
                }
            }
        }
    }
    if !dimensions.is_empty() {
        names
            .entries
            .entry(DIMENSION.to_owned())
            .or_default()
            .extend(dimensions);
    }
    Ok(names)
}

fn locate<'r, 'p>(
    directories: &HashMap<&str, &'r str>,
    path: &'p str,
) -> Option<(&'r str, &'p str)> {
    path.rmatch_indices('/').find_map(|(slash, _)| {
        let registry = directories.get(&path[..slash])?;
        Some((*registry, &path[slash + 1..]))
    })
}

fn identifier(file: &str, path: &str) -> Result<String, UpdateError> {
    identifier_of(file, &format!("{NAMESPACE}{path}"))
}

fn identifier_of(file: &str, text: &str) -> Result<String, UpdateError> {
    ResourceLocationBuf::read(text)
        .map(|identifier| identifier.as_str().to_owned())
        .map_err(|source| UpdateError::Location {
            file: file.to_owned(),
            source,
        })
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Row {
    registry: String,
    tag: bool,
    name: String,
    added: bool,
}

impl fmt::Display for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.added { '+' } else { '-' };
        let hash = if self.tag { "#" } else { "" };
        write!(f, "{sign}\t{}\t{hash}{}", self.registry, self.name)
    }
}

pub fn diff(old: &Names, new: &Names) -> Vec<Row> {
    let empty = BTreeSet::new();
    let mut rows = Vec::new();
    for (tag, old, new) in [
        (false, &old.entries, &new.entries),
        (true, &old.tags, &new.tags),
    ] {
        let registries: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
        for registry in registries {
            let before = old.get(registry).unwrap_or(&empty);
            let after = new.get(registry).unwrap_or(&empty);
            let row = |name: &String, added| Row {
                registry: registry.clone(),
                tag,
                name: name.clone(),
                added,
            };
            rows.extend(before.difference(after).map(|name| row(name, false)));
            rows.extend(after.difference(before).map(|name| row(name, true)));
        }
    }
    rows.sort();
    rows
}
