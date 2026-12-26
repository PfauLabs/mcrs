use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::Path;

use mcrs_minecraft_client_jar::Directory;
use mcrs_minecraft_protocol::configuration::tag_reference;
use mcrs_minecraft_reports::{Datapack, Names};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::UpdateError;
use crate::generator::ServerJar;
use crate::names;
use crate::release;

const ITEM_REGISTRY: &str = "minecraft:item";
const ITEMS_REPORT: &str = "items.json";
const ITEM_COMPONENTS: &str = "minecraft/components/item";
const NAMESPACE: &str = "minecraft:";
const BUNDLED_JARS: &str = "META-INF/versions/";
const DATA_PREFIX: &str = "data/minecraft/";
const RECIPES: &str = "recipe/";
const SPAWN_CONDITIONS: &str = "spawn_conditions";
const WHOLE_REGISTRIES: [&str; 2] = ["minecraft:banner_pattern", "minecraft:damage_type"];
const NETWORK_REGISTRIES: [&str; 34] = [
    "minecraft:banner_pattern",
    "minecraft:block_sound_set",
    "minecraft:block_transformer",
    "minecraft:cat_sound_variant",
    "minecraft:cat_variant",
    "minecraft:chat_type",
    "minecraft:chicken_sound_variant",
    "minecraft:chicken_variant",
    "minecraft:cow_sound_variant",
    "minecraft:cow_variant",
    "minecraft:damage_type",
    "minecraft:decorated_pot_pattern",
    "minecraft:dialog",
    "minecraft:dimension_type",
    "minecraft:dispense_behavior",
    "minecraft:enchantment",
    "minecraft:frog_variant",
    "minecraft:instrument",
    "minecraft:jukebox_song",
    "minecraft:painting_variant",
    "minecraft:pig_sound_variant",
    "minecraft:pig_variant",
    "minecraft:sulfur_cube_archetype",
    "minecraft:test_environment",
    "minecraft:test_instance",
    "minecraft:timeline",
    "minecraft:trim_material",
    "minecraft:trim_pattern",
    "minecraft:wolf_sound_variant",
    "minecraft:wolf_variant",
    "minecraft:world_clock",
    "minecraft:worldgen/biome",
    "minecraft:worldgen/block_state_provider",
    "minecraft:zombie_nautilus_variant",
];
const TRANSLATION_ROOT: &str = "assets/mcrs/protocol_translation";

pub struct Table {
    pub file: &'static str,
    pub text: String,
}

#[derive(Deserialize)]
struct Id {
    protocol_id: u32,
}

#[derive(Deserialize)]
struct Registry {
    entries: BTreeMap<String, Id>,
}

#[derive(Deserialize)]
struct DataPack {
    registries: BTreeMap<String, DataRegistry>,
}

#[derive(Deserialize)]
struct DataRegistry {
    elements: bool,
}

#[derive(Deserialize)]
struct Block {
    #[serde(default)]
    properties: BTreeMap<String, Vec<String>>,
    states: Vec<State>,
}

#[derive(Deserialize)]
struct State {
    id: u32,
    #[serde(default)]
    properties: BTreeMap<String, String>,
    #[serde(default)]
    default: bool,
}

#[derive(Deserialize)]
struct Defaults {
    components: Value,
}

#[derive(Serialize)]
struct PropertyRow<'a> {
    name: &'a str,
    values: &'a [String],
}

#[derive(Serialize)]
struct BlockRow<'a> {
    name: &'a str,
    first_state: u32,
    default_offset: u32,
    properties: Vec<PropertyRow<'a>>,
}

#[derive(Serialize)]
struct JarRow<'a> {
    sha1: &'a str,
    size: u64,
}

#[derive(Serialize)]
struct Schema<'a> {
    protocol: i32,
    release: &'a str,
    releases: &'a [String],
    world_version: i32,
    jar: JarRow<'a>,
    item_defaults: &'a str,
    reports: BTreeMap<String, String>,
}

pub fn tables(
    jar: &ServerJar,
    releases: &[String],
    reports: &Path,
) -> Result<Vec<Table>, UpdateError> {
    let release = jar.version.id.as_str();
    let registries: BTreeMap<String, Registry> = read(reports, "registries.json")?;
    let items = registries
        .get(ITEM_REGISTRY)
        .ok_or_else(|| invalid(release, format!("no {ITEM_REGISTRY} registry")))?;
    let items = ordered(release, ITEM_REGISTRY, &items.entries)?;
    let (source, defaults) = item_defaults(release, reports, &items)?;
    let server = bundled_server(jar)?;
    let names = names::from_jar(&server, &Datapack::read(reports)?)?;
    let tags = core_tags(release, &server, &names, &defaults)?;
    let schema = Schema {
        protocol: jar.version.protocol_version,
        release,
        releases,
        world_version: jar.version.world_version,
        jar: JarRow {
            sha1: &jar.sha1,
            size: jar.size,
        },
        item_defaults: source,
        reports: fingerprints(release, reports)?,
    };
    Ok(vec![
        Table {
            file: "schema.json",
            text: release::pretty(&schema)?,
        },
        Table {
            file: "packets.json",
            text: packets(release, reports)?,
        },
        Table {
            file: "registries.json",
            text: registry_names(release, &registries)?,
        },
        Table {
            file: "data_registries.json",
            text: data_registries(reports)?,
        },
        Table {
            file: "core_entries.json",
            text: core_entries(&names)?,
        },
        Table {
            file: "core_tags.json",
            text: tags,
        },
        Table {
            file: "blocks.json",
            text: blocks(release, reports)?,
        },
        Table {
            file: "item_defaults.json",
            text: defaults,
        },
    ])
}

pub fn write(root: &Path, protocol: i32, tables: &[Table]) -> Result<(), UpdateError> {
    let dir = root.join(TRANSLATION_ROOT).join(protocol.to_string());
    match fs::remove_dir_all(&dir) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(UpdateError::io(&dir, error));
        }
        _ => {}
    }
    fs::create_dir_all(&dir).map_err(|error| UpdateError::io(&dir, error))?;
    for table in tables {
        let path = dir.join(table.file);
        fs::write(&path, &table.text).map_err(|error| UpdateError::io(&path, error))?;
    }
    Ok(())
}

fn invalid(release: &str, what: impl Into<String>) -> UpdateError {
    UpdateError::Table {
        release: release.to_owned(),
        what: what.into(),
    }
}

fn read<T: DeserializeOwned>(reports: &Path, name: &str) -> Result<T, UpdateError> {
    let path = reports.join(name);
    let bytes = fs::read(&path).map_err(|error| UpdateError::io(&path, error))?;
    serde_json::from_slice(&bytes).map_err(|error| UpdateError::json(name, error))
}

fn compact(value: &impl Serialize) -> Result<String, UpdateError> {
    serde_json::to_string(value).map_err(|error| UpdateError::json("a generated row", error))
}

fn object(rows: &[(String, String)]) -> Result<String, UpdateError> {
    let mut text = String::from("{\n");
    for (index, (key, value)) in rows.iter().enumerate() {
        text.push_str(&compact(key)?);
        text.push(':');
        text.push_str(value);
        text.push_str(if index + 1 == rows.len() { "\n" } else { ",\n" });
    }
    text.push_str("}\n");
    Ok(text)
}

fn ordered<'a>(
    release: &str,
    what: &str,
    entries: &'a BTreeMap<String, Id>,
) -> Result<Vec<&'a str>, UpdateError> {
    let mut sorted: Vec<(&str, u32)> = entries
        .iter()
        .map(|(name, id)| (name.as_str(), id.protocol_id))
        .collect();
    sorted.sort_by_key(|&(_, id)| id);
    for (index, &(name, id)) in sorted.iter().enumerate() {
        if usize::try_from(id) != Ok(index) {
            return Err(invalid(
                release,
                format!("{what}: {name} has id {id} where the dense id {index} is due"),
            ));
        }
    }
    Ok(sorted.into_iter().map(|(name, _)| name).collect())
}

fn packets(release: &str, reports: &Path) -> Result<String, UpdateError> {
    let report: BTreeMap<String, BTreeMap<String, BTreeMap<String, Id>>> =
        read(reports, "packets.json")?;
    let mut rows = Vec::new();
    for (state, directions) in &report {
        for (direction, packets) in directions {
            let what = format!("{state}/{direction}");
            let names = ordered(release, &what, packets)?;
            rows.push((what, compact(&names)?));
        }
    }
    object(&rows)
}

fn registry_names(
    release: &str,
    registries: &BTreeMap<String, Registry>,
) -> Result<String, UpdateError> {
    let mut rows = Vec::new();
    for (key, registry) in registries {
        let names = ordered(release, key, &registry.entries)?;
        rows.push((key.clone(), compact(&names)?));
    }
    object(&rows)
}

fn data_registries(reports: &Path) -> Result<String, UpdateError> {
    let report: DataPack = read(reports, "datapack.json")?;
    let names: Vec<&str> = report
        .registries
        .iter()
        .filter(|(_, registry)| registry.elements)
        .map(|(name, _)| name.as_str())
        .collect();
    Ok(format!("{}\n", compact(&names)?))
}

fn bundled_server(jar: &ServerJar) -> Result<Vec<u8>, UpdateError> {
    let bundle = fs::read(&jar.path).map_err(|error| UpdateError::io(&jar.path, error))?;
    let (_, server) = Directory::of(&bundle)?
        .read(&bundle, |name| {
            name.starts_with(BUNDLED_JARS) && name.ends_with(".jar")
        })?
        .pop()
        .ok_or_else(|| invalid(&jar.version.id, format!("no jar under {BUNDLED_JARS}")))?;
    Ok(server)
}

fn core_entries(names: &Names) -> Result<String, UpdateError> {
    let rows = names
        .entries
        .iter()
        .filter(|(registry, _)| NETWORK_REGISTRIES.contains(&registry.as_str()))
        .map(|(registry, entries)| Ok((registry.clone(), compact(entries)?)))
        .collect::<Result<Vec<_>, UpdateError>>()?;
    object(&rows)
}

struct CoreTags<'a> {
    release: &'a str,
    names: &'a Names,
    tags: BTreeMap<String, BTreeSet<String>>,
}

impl CoreTags<'_> {
    fn has(&self, registry: &str, tag: &str) -> bool {
        (self.names.tags.get(registry)).is_some_and(|tags| tags.contains(tag))
    }

    fn walk(
        &mut self,
        file: &str,
        field: &str,
        value: &Value,
        kind: Option<&str>,
    ) -> Result<(), UpdateError> {
        match value {
            Value::Object(object) => {
                let kind = object.get("type").and_then(Value::as_str);
                for (field, value) in object {
                    if field != SPAWN_CONDITIONS {
                        self.walk(file, field, value, kind)?;
                    }
                }
            }
            Value::Array(values) => {
                for value in values {
                    self.walk(file, field, value, kind)?;
                }
            }
            Value::String(text) => self.read(file, field, text, kind)?,
            _ => {}
        }
        Ok(())
    }

    fn read(
        &mut self,
        file: &str,
        field: &str,
        text: &str,
        kind: Option<&str>,
    ) -> Result<(), UpdateError> {
        let Some(reference) = tag_reference(field, text, kind) else {
            return Ok(());
        };
        let tag = reference.tag.as_str();
        let recipe = file.starts_with(RECIPES);
        let registry = if recipe {
            Some(ITEM_REGISTRY)
        } else {
            reference.registry
        };
        if let Some(registry) = registry.filter(|registry| self.has(registry, tag)) {
            let tags = self.tags.entry(registry.to_owned()).or_default();
            tags.insert(tag.to_owned());
            return Ok(());
        }
        let unread = self.names.tags.iter().any(|(registry, tags)| {
            !WHOLE_REGISTRIES.contains(&registry.as_str()) && tags.contains(tag)
        });
        if unread && !WHOLE_REGISTRIES.iter().any(|whole| self.has(whole, tag)) {
            return Err(invalid(
                self.release,
                format!("{file}: the field {field} names the tag {tag} of an unknown registry"),
            ));
        }
        Ok(())
    }
}

fn core_tags(
    release: &str,
    server: &[u8],
    names: &Names,
    item_defaults: &str,
) -> Result<String, UpdateError> {
    let mut directories: Vec<String> = NETWORK_REGISTRIES
        .iter()
        .filter_map(|registry| registry.strip_prefix(NAMESPACE))
        .map(|path| format!("{path}/"))
        .collect();
    directories.push(RECIPES.to_owned());
    let files = Directory::of(server)?.read(server, |name| {
        name.strip_prefix(DATA_PREFIX).is_some_and(|path| {
            path.ends_with(".json") && directories.iter().any(|below| path.starts_with(below))
        })
    })?;
    let mut core = CoreTags {
        release,
        names,
        tags: BTreeMap::new(),
    };
    for (name, bytes) in files {
        let file = name.strip_prefix(DATA_PREFIX).unwrap_or(&name);
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|error| UpdateError::json(&name, error))?;
        core.walk(file, "", &value, None)?;
    }
    let defaults: Value = serde_json::from_str(item_defaults)
        .map_err(|error| UpdateError::json("item_defaults.json", error))?;
    core.walk("item_defaults.json", "", &defaults, None)?;
    let rows = core
        .tags
        .iter()
        .map(|(registry, tags)| Ok((registry.clone(), compact(tags)?)))
        .collect::<Result<Vec<_>, UpdateError>>()?;
    object(&rows)
}

fn block_row<'a>(
    release: &str,
    name: &'a str,
    block: &'a Block,
) -> Result<BlockRow<'a>, UpdateError> {
    let mut states: Vec<&State> = block.states.iter().collect();
    states.sort_by_key(|state| state.id);
    let first = states
        .first()
        .map(|state| state.id)
        .ok_or_else(|| invalid(release, format!("{name} has no state")))?;
    let count = block
        .properties
        .values()
        .try_fold(1usize, |count, values| count.checked_mul(values.len()))
        .filter(|&count| count == states.len())
        .ok_or_else(|| {
            invalid(
                release,
                format!("{name}: the states are not the product of the properties"),
            )
        })?;
    let mut stride = count;
    let columns: Vec<(&String, &Vec<String>, usize)> = block
        .properties
        .iter()
        .map(|(property, values)| {
            stride /= values.len();
            (property, values, stride)
        })
        .collect();
    let mut default_offset = None;
    for (index, state) in states.iter().enumerate() {
        let offset = u32::try_from(index)
            .map_err(|_| invalid(release, format!("{name}: too many states")))?;
        if first.checked_add(offset) != Some(state.id) {
            return Err(invalid(release, format!("{name}: state ids are not dense")));
        }
        if state.properties.len() != columns.len() {
            return Err(invalid(
                release,
                format!(
                    "{name}: state {} has other properties than the block",
                    state.id
                ),
            ));
        }
        for &(property, values, stride) in &columns {
            let expected = values.get(index / stride % values.len());
            if state.properties.get(property) != expected {
                return Err(invalid(
                    release,
                    format!(
                        "{name}: state {} breaks the property order at {property}",
                        state.id
                    ),
                ));
            }
        }
        if state.default && default_offset.replace(offset).is_some() {
            return Err(invalid(release, format!("{name}: two default states")));
        }
    }
    let default_offset =
        default_offset.ok_or_else(|| invalid(release, format!("{name}: no default state")))?;
    Ok(BlockRow {
        name,
        first_state: first,
        default_offset,
        properties: columns
            .iter()
            .map(|&(name, values, _)| PropertyRow { name, values })
            .collect(),
    })
}

fn blocks(release: &str, reports: &Path) -> Result<String, UpdateError> {
    let report: BTreeMap<String, Block> = read(reports, "blocks.json")?;
    let mut rows = report
        .iter()
        .map(|(name, block)| block_row(release, name, block))
        .collect::<Result<Vec<_>, _>>()?;
    rows.sort_by_key(|row| row.first_state);
    let mut next = 0u32;
    let mut lines = Vec::with_capacity(rows.len());
    for row in &rows {
        if row.first_state != next {
            return Err(invalid(
                release,
                format!("{}: the state ids are not dense", row.name),
            ));
        }
        let count: usize = row
            .properties
            .iter()
            .map(|property| property.values.len())
            .product();
        next = u32::try_from(count)
            .ok()
            .and_then(|count| next.checked_add(count))
            .ok_or_else(|| invalid(release, "the state count overflows"))?;
        lines.push(compact(row)?);
    }
    Ok(format!(
        "{{\"state_count\":{next},\"blocks\":[\n{}\n]}}\n",
        lines.join(",\n")
    ))
}

fn item_defaults(
    release: &str,
    reports: &Path,
    items: &[&str],
) -> Result<(&'static str, String), UpdateError> {
    let mut rows = Vec::with_capacity(items.len());
    let source = if reports.join(ITEMS_REPORT).is_file() {
        let report: BTreeMap<String, Defaults> = read(reports, ITEMS_REPORT)?;
        for &item in items {
            let defaults = report
                .get(item)
                .ok_or_else(|| invalid(release, format!("{ITEMS_REPORT} has no {item}")))?;
            rows.push((item.to_owned(), compact(&defaults.components)?));
        }
        ITEMS_REPORT
    } else if reports.join(ITEM_COMPONENTS).is_dir() {
        for &item in items {
            let path = item.strip_prefix(NAMESPACE).ok_or_else(|| {
                invalid(release, format!("{item} is not in the minecraft namespace"))
            })?;
            let defaults: Defaults = read(reports, &format!("{ITEM_COMPONENTS}/{path}.json"))?;
            rows.push((item.to_owned(), compact(&defaults.components)?));
        }
        ITEM_COMPONENTS
    } else {
        return Err(invalid(
            release,
            format!("neither {ITEMS_REPORT} nor {ITEM_COMPONENTS} exists"),
        ));
    };
    Ok((source, object(&rows)?))
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            _ = write!(hex, "{byte:02x}");
            hex
        })
}

fn fingerprints(release: &str, reports: &Path) -> Result<BTreeMap<String, String>, UpdateError> {
    let mut prints = BTreeMap::new();
    let entries = fs::read_dir(reports).map_err(|error| UpdateError::io(reports, error))?;
    for entry in entries {
        let path = entry
            .map_err(|error| UpdateError::io(reports, error))?
            .path();
        let name = path.file_name().and_then(|name| name.to_str());
        if let Some(name) = name.filter(|name| name.ends_with(".json")) {
            let bytes = fs::read(&path).map_err(|error| UpdateError::io(&path, error))?;
            prints.insert(name.to_owned(), sha256_hex(&bytes));
        }
    }
    let components = reports.join(ITEM_COMPONENTS);
    if components.is_dir() {
        let mut listing = BTreeMap::new();
        let entries =
            fs::read_dir(&components).map_err(|error| UpdateError::io(&components, error))?;
        for entry in entries {
            let path = entry
                .map_err(|error| UpdateError::io(&components, error))?
                .path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| invalid(release, "a component file has no name"))?
                .to_owned();
            let bytes = fs::read(&path).map_err(|error| UpdateError::io(&path, error))?;
            listing.insert(name, sha256_hex(&bytes));
        }
        let listing: String = listing
            .iter()
            .map(|(name, hash)| format!("{name} {hash}\n"))
            .collect();
        prints.insert(ITEM_COMPONENTS.to_owned(), sha256_hex(listing.as_bytes()));
    }
    Ok(prints)
}
