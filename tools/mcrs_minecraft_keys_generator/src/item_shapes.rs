use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_reports::Names;
use mcrs_minecraft_reports::registries::{self, Entry, Registry, Report, ordered};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::constant_name;
use crate::crate_dirs::CrateDirs;
use crate::error::KeysError;
use crate::key_module::by_protocol_id;
use crate::keys::{ENUM_MACRO, Files, Owner, ValueType};
use crate::shape_file::{
    self, COMPONENT_TYPE, KeyedValue, Node, NodeId, PREDICATE_TYPE, SHAPES, Saved, ShapeFile,
    SwapAnimation,
};
use crate::shapes_file::{self, Table, shapes_file};
use crate::target;

pub(crate) const KEY_CRATE: &str = "mcrs_minecraft_item_component_key";
const HOP_CRATE: &str = "mcrs_minecraft_protocol_translation";
pub(crate) const SHAPE_CRATE: &str = "mcrs_minecraft_item_shape";

const FLAGS_MODULE: &str = "data_component_type_flags";
const COMPONENT_TYPE_MODULE: &str = "component_type";
const NAME_TABLE_MODULE: &str = "name_table";
const FRAME_REGISTRIES: [&str; 2] = ["item", "data_component_type"];

const COMPONENT_TYPE_FILE: &str = "#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]\n\
     pub struct ComponentType(pub u16);\n";

pub fn add_key_files(
    files: &mut Files,
    file: &ShapeFile,
    registries: &Report,
    names: &Names,
    dirs: &CrateDirs,
) -> Result<(), KeysError> {
    let lib = dirs.source(KEY_CRATE, "lib")?;
    let generated = files
        .get(&lib)
        .ok_or_else(|| KeysError::NotGenerated { file: lib.clone() })?;
    let lib_text = with_modules(generated, &[FLAGS_MODULE, COMPONENT_TYPE_MODULE]);
    let flags = flags_file(file, registries)?;
    for (path, text) in [
        (lib, lib_text),
        (dirs.source(KEY_CRATE, FLAGS_MODULE)?, flags),
        (
            dirs.source(KEY_CRATE, COMPONENT_TYPE_MODULE)?,
            COMPONENT_TYPE_FILE.to_owned(),
        ),
        (
            dirs.source(SHAPE_CRATE, "shapes")?,
            shapes_file(file, registries, Table::Native)?,
        ),
        (
            dirs.source(SHAPE_CRATE, NAME_TABLE_MODULE)?,
            name_table_file(file, registries, names)?,
        ),
    ] {
        files.insert(path, text);
    }
    Ok(())
}

pub fn historical_protocols(root: &Path, dirs: &CrateDirs) -> Result<Vec<u32>, KeysError> {
    let path = root.join(DELTAS);
    let entries = fs::read_dir(&path).map_err(|source| KeysError::Io {
        path: path.clone(),
        source,
    })?;
    let mut older = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(|source| KeysError::Io {
            path: path.clone(),
            source,
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let pair = name
            .strip_suffix(".json")
            .and_then(|stem| stem.split_once('-'))
            .and_then(|(older, newer)| {
                Some((older.parse::<u32>().ok()?, newer.parse::<u32>().ok()?))
            });
        match pair {
            Some((first, second)) if first.checked_add(1) == Some(second) => {
                older.insert(first);
            }
            _ => return Err(KeysError::DeltaName { name }),
        }
    }
    let Some(&lowest) = older.first() else {
        return Ok(Vec::new());
    };
    if let Some(missing) = (lowest..NATIVE_PROTOCOL).find(|protocol| !older.contains(protocol)) {
        return Err(KeysError::DeltaGap { protocol: missing });
    }
    if older
        .last()
        .is_some_and(|&last| last + 1 != NATIVE_PROTOCOL)
    {
        return Err(KeysError::DeltaGap {
            protocol: NATIVE_PROTOCOL - 1,
        });
    }
    Ok(older
        .into_iter()
        .filter(|protocol| dirs.has(&format!("{HOP_CRATE}_{protocol}")))
        .collect())
}

pub fn add_historical_file(
    files: &mut Files,
    root: &Path,
    native: &str,
    protocols: &[u32],
    dirs: &CrateDirs,
) -> Result<(), KeysError> {
    let mut tables = Vec::with_capacity(protocols.len());
    for &protocol in protocols.iter().rev() {
        let file = crate::parse(&historical_text(root, native, protocol)?)?;
        let report = read_report(root, protocol)?;
        tables.push(shapes_file(&file, &report, Table::Historical { protocol })?);
    }
    let path = dirs.file(SHAPE_CRATE, "generated/historical_shapes.rs")?;
    files.insert(path, shapes_file::historical_file(&tables));
    Ok(())
}

fn with_modules(lib: &str, added: &[&str]) -> String {
    let mut modules: Vec<String> = lib
        .lines()
        .filter_map(|line| line.trim().strip_prefix("pub mod ")?.strip_suffix(';'))
        .chain(added.iter().copied())
        .map(str::to_owned)
        .collect();
    modules.sort();
    modules.dedup();
    target::key_crate_lib_file(&modules)
}

pub(crate) fn check_keys(file: &ShapeFile, registries: &Report) -> Result<(), KeysError> {
    registries::check_keys(
        registries,
        COMPONENT_TYPE,
        &format!("{SHAPES}: types"),
        file.component_names(),
    )?;
    registries::check_keys(
        registries,
        PREDICATE_TYPE,
        &format!("{SHAPES}: predicates"),
        file.predicate_names(),
    )?;
    Ok(())
}

fn name_table_file(
    file: &ShapeFile,
    registries: &Report,
    names: &Names,
) -> Result<String, KeysError> {
    let mut keys = BTreeSet::new();
    for registry in file.registries().chain(FRAME_REGISTRIES) {
        let key = shapes_file::table_key(registry)?;
        if !registries.contains_key(&key) && !names.entries.contains_key(&key) {
            return Err(KeysError::RegistryUnlisted { registry: key });
        }
        keys.insert(key);
    }
    let mut variants = String::new();
    let mut all = String::new();
    let mut arms = String::new();
    for key in &keys {
        let table = shapes_file::name_table(key)?;
        let variant = table.trim_start_matches("NameTable::");
        variants.push_str(&format!("    {variant},\n"));
        all.push_str(&format!("Self::{variant}, "));
        arms.push_str(&format!("            Self::{variant} => rl!({key:?}),\n"));
    }
    Ok(format!(
        "use mcrs_minecraft_resource::ResourceLocation;\n\
         use mcrs_minecraft_resource::rl;\n\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\n\
         #[non_exhaustive]\n\
         pub enum NameTable {{\n{variants}}}\n\n\
         impl NameTable {{\n    \
         pub const ALL: [Self; {}] = [{all}];\n\n    \
         #[must_use]\n    \
         pub const fn registry(self) -> ResourceLocation<'static> {{\n        \
         match self {{\n{arms}        }}\n    }}\n}}\n",
        keys.len()
    ))
}

struct Flag {
    set: &'static str,
    holds: fn(&ShapeFile, shape_file::Root) -> Result<bool, KeysError>,
}

const FLAGS: [Flag; 5] = [
    Flag {
        set: "TRANSIENT",
        holds: |_, root| Ok(root.saved == Saved::NotSaved),
    },
    Flag {
        set: "UNIT",
        holds: |file, root| {
            Ok(match file.node(root.node)? {
                Node::Unit => true,
                Node::SavedNbt(node) => matches!(file.node(*node)?, Node::Unit),
                _ => false,
            })
        },
    },
    Flag {
        set: "IGNORE_SWAP_ANIMATION",
        holds: |_, root| Ok(root.swap_animation == SwapAnimation::Ignore),
    },
    Flag {
        set: "NESTED",
        holds: |file, root| reaches_stack(file, root.node, &mut BTreeSet::new()),
    },
    Flag {
        set: "NBT_WIRE",
        holds: |file, root| {
            Ok(matches!(
                file.node(root.node)?,
                Node::Nbt(_) | Node::SavedNbt(_)
            ))
        },
    },
];

const FLAGS_TAIL: &str =
    "const fn holds(set: &[DataComponentType], kind: DataComponentType) -> bool {
    let mut rest = set;
    while let [first, tail @ ..] = rest {
        if *first as u16 == kind as u16 {
            return true;
        }
        rest = tail;
    }
    false
}

impl DataComponentType {
    #[must_use]
    pub const fn is_persistent(self) -> bool {
        !holds(TRANSIENT, self)
    }

    #[must_use]
    pub const fn is_unit(self) -> bool {
        holds(UNIT, self)
    }

    #[must_use]
    pub const fn ignores_swap_animation(self) -> bool {
        holds(IGNORE_SWAP_ANIMATION, self)
    }

    #[must_use]
    pub const fn is_nested(self) -> bool {
        holds(NESTED, self)
    }

    #[must_use]
    pub const fn is_nbt_wire(self) -> bool {
        holds(NBT_WIRE, self)
    }
}
";

fn flags_file(file: &ShapeFile, registries: &Report) -> Result<String, KeysError> {
    check_keys(file, registries)?;
    let mut out = String::from("use crate::data_component_type_keys::DataComponentType;\n\n");
    for flag in &FLAGS {
        out.push_str(&format!("const {}: &[DataComponentType] = &[\n", flag.set));
        for name in ordered(registries, COMPONENT_TYPE)? {
            if (flag.holds)(file, file.component(name)?)? {
                let variant =
                    constant_name::variant(&constant_name::constant(COMPONENT_TYPE, name)?);
                out.push_str(&format!("    DataComponentType::{variant},\n"));
            }
        }
        out.push_str("];\n\n");
    }
    out.push_str(FLAGS_TAIL);
    Ok(out)
}

fn reaches_stack(
    file: &ShapeFile,
    node: NodeId,
    visited: &mut BTreeSet<NodeId>,
) -> Result<bool, KeysError> {
    if !visited.insert(node) {
        return Ok(false);
    }
    match file.node(node)? {
        Node::Stack | Node::WireStack(_) | Node::Slots(_) => Ok(true),
        Node::KeyedMap(map) => Ok(map.value == KeyedValue::Own),
        Node::Use(name) => reaches_stack(file, file.named(name)?, visited),
        other => {
            for child in other.children() {
                if reaches_stack(file, child.node, visited)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

pub(crate) const PROTOCOLS: &str = "assets/mcrs/protocol_translation";
pub(crate) const DELTAS: &str = "assets/mcrs/protocol_translation/manifest/shapes";
pub(crate) const NATIVE_PROTOCOL: u32 = VERSION.protocol_version.cast_unsigned();

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ShapeDelta {
    older: u32,
    newer: u32,
    #[serde(default)]
    changed: BTreeMap<String, Box<RawValue>>,
    #[serde(default)]
    added: BTreeMap<String, Box<RawValue>>,
    #[serde(default)]
    nodes: BTreeMap<String, Box<RawValue>>,
}

#[derive(Default)]
pub(crate) struct Nodes(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Nodes {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Ordered;
        impl<'de> serde::de::Visitor<'de> for Ordered {
            type Value = Nodes;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a map of named nodes")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Nodes, A::Error> {
                let mut nodes = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    nodes.push(entry);
                }
                Ok(Nodes(nodes))
            }
        }
        deserializer.deserialize_map(Ordered)
    }
}

impl Serialize for Nodes {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(name, node)| (name, node)))
    }
}

type Roots = BTreeMap<String, Box<RawValue>>;

#[derive(Deserialize, Serialize)]
pub(crate) struct RawFile {
    nodes: Nodes,
    predicates: Roots,
    roots: Box<RawValue>,
    types: Roots,
}

pub(crate) fn delta_path(older: u32) -> String {
    format!("{DELTAS}/{older}-{}.json", older + 1)
}

pub(crate) fn registries_path(protocol: u32) -> String {
    format!("{PROTOCOLS}/{protocol}/registries.json")
}

fn read_text(root: &Path, relative: &str) -> Result<String, KeysError> {
    let path = root.join(relative);
    fs::read_to_string(&path).map_err(|source| KeysError::Io { path, source })
}

pub(crate) fn read_delta(root: &Path, older: u32) -> Result<ShapeDelta, KeysError> {
    let path = delta_path(older);
    let delta: ShapeDelta =
        serde_json::from_str(&read_text(root, &path)?).map_err(|source| KeysError::DeltaParse {
            path: path.clone(),
            source,
        })?;
    if (delta.older, delta.newer) != (older, older + 1) {
        return Err(KeysError::DeltaSchemas {
            path,
            older: delta.older,
            newer: delta.newer,
        });
    }
    Ok(delta)
}

pub(crate) fn read_report(root: &Path, protocol: u32) -> Result<Report, KeysError> {
    let path = registries_path(protocol);
    let lists: BTreeMap<String, Vec<String>> = serde_json::from_str(&read_text(root, &path)?)
        .map_err(|source| KeysError::DeltaParse { path, source })?;
    Ok(lists
        .into_iter()
        .filter(|(registry, _)| registry == COMPONENT_TYPE || registry == PREDICATE_TYPE)
        .map(|(registry, names)| (registry, ordered_registry(names)))
        .collect())
}

fn ordered_registry(names: Vec<String>) -> Registry {
    Registry {
        default: None,
        protocol_id: 0,
        entries: names
            .into_iter()
            .zip(0..)
            .map(|(name, protocol_id)| (name, Entry { protocol_id }))
            .collect(),
    }
}

fn names(report: &Report, registry: &str) -> BTreeSet<String> {
    report
        .get(registry)
        .map(|registry| registry.entries.keys().cloned().collect())
        .unwrap_or_default()
}

pub(crate) fn historical_text(
    root: &Path,
    native: &str,
    protocol: u32,
) -> Result<String, KeysError> {
    let mut file: RawFile =
        serde_json::from_str(native).map_err(|source| KeysError::ShapeParse { source })?;
    for older in (protocol..NATIVE_PROTOCOL).rev() {
        let delta = read_delta(root, older)?;
        let report = read_report(root, older)?;
        delta.apply(&mut file, &report)?;
    }
    serde_json::to_string(&file).map_err(|source| KeysError::ShapeParse { source })
}

impl ShapeDelta {
    pub(crate) fn apply(&self, file: &mut RawFile, report: &Report) -> Result<(), KeysError> {
        let protocol = self.older;
        let known = names(report, COMPONENT_TYPE);
        let types = &mut file.types;
        for (name, shape) in &self.changed {
            check_known(protocol, name, &known)?;
            let held = types
                .get(name)
                .ok_or_else(|| KeysError::DeltaChangesAbsent {
                    protocol,
                    name: name.clone(),
                })?;
            if same(held, shape) {
                return Err(KeysError::DeltaNoOp {
                    protocol,
                    name: name.clone(),
                });
            }
            types.insert(name.clone(), shape.clone());
        }
        for (name, shape) in &self.added {
            check_known(protocol, name, &known)?;
            if types.insert(name.clone(), shape.clone()).is_some() {
                return Err(KeysError::DeltaAddsPresent {
                    protocol,
                    name: name.clone(),
                });
            }
        }
        types.retain(|name, _| known.contains(name));
        for (name, shape) in &self.nodes {
            let held = file
                .nodes
                .0
                .iter_mut()
                .find_map(|(held, node)| (held == name).then_some(node))
                .ok_or_else(|| KeysError::DeltaChangesAbsentNode {
                    protocol,
                    name: name.clone(),
                })?;
            if same(held, shape) {
                return Err(KeysError::DeltaNoOp {
                    protocol,
                    name: name.clone(),
                });
            }
            held.clone_from(shape);
        }
        let predicates = names(report, PREDICATE_TYPE);
        file.predicates.retain(|name, _| predicates.contains(name));
        Ok(())
    }
}

fn check_known(protocol: u32, name: &str, known: &BTreeSet<String>) -> Result<(), KeysError> {
    if known.contains(name) {
        Ok(())
    } else {
        Err(KeysError::DeltaUnknownRoot {
            protocol,
            name: name.to_owned(),
        })
    }
}

fn same(left: &RawValue, right: &RawValue) -> bool {
    compact(left.get()) == compact(right.get())
}

fn compact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut quoted, mut escaped) = (false, false);
    for symbol in text.chars() {
        if quoted {
            out.push(symbol);
            match (escaped, symbol) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => quoted = false,
                _ => {}
            }
        } else if !symbol.is_whitespace() {
            quoted = symbol == '"';
            out.push(symbol);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Report {
        serde_json::from_str(
            r#"{
                "minecraft:data_component_type": {"protocol_id": 0, "entries": {
                    "minecraft:a": {"protocol_id": 0}, "minecraft:b": {"protocol_id": 1}
                }},
                "minecraft:data_component_predicate_type": {"protocol_id": 1, "entries": {
                    "minecraft:p": {"protocol_id": 0}
                }}
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn an_entry_without_a_shape_and_a_shape_without_an_entry_stop_generation() {
        let cases = [
            (
                r#"{"types": {"minecraft:a": "unit", "minecraft:c": "unit"},
                    "predicates": {"minecraft:p": "unit"}, "nodes": {}}"#,
                r#"types: the keys differ from the registry minecraft:data_component_type: missing ["minecraft:b"], extra ["minecraft:c"]"#,
            ),
            (
                r#"{"types": {"minecraft:a": "unit", "minecraft:b": "unit"},
                    "predicates": {"minecraft:q": "unit"}, "nodes": {}}"#,
                r#"predicates: the keys differ from the registry minecraft:data_component_predicate_type: missing ["minecraft:p"], extra ["minecraft:q"]"#,
            ),
        ];
        for (text, expected) in cases {
            let file = crate::parse(text).unwrap();
            let error = check_keys(&file, &report()).unwrap_err();
            assert!(error.to_string().ends_with(expected), "{error}");
        }
    }

    #[test]
    fn a_registry_that_no_report_lists_stops_generation() {
        let file = crate::parse(
            r#"{"types": {}, "predicates": {}, "nodes": {"a": {"entry_set": "invented"}}}"#,
        )
        .unwrap();
        let error = name_table_file(&file, &report(), &Names::default()).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!(
                "{SHAPES}: the registry minecraft:invented is not in registries.json and not in names.json"
            )
        );
    }

    #[test]
    fn a_node_that_reaches_itself_with_no_level_between_stops_generation() {
        let cases = [
            (r#"{"a": {"optional": {"use": "a"}}}"#, Some("a")),
            (
                r#"{"a": {"choice": {"tag": "bool", "cases": ["unit", {"use": "b"}]}},
                    "b": {"list": {"item": {"use": "a"}, "single": "bare"}}}"#,
                Some("a, b"),
            ),
            (
                r#"{"a": {"entry_or_inline": {"registry": "r", "inline": {"use": "b"}}},
                    "b": {"record": [{"name": "x", "shape": {"optional": {"use": "a"}}}]}}"#,
                None,
            ),
        ];
        for (nodes, cycle) in cases {
            let text = format!(r#"{{"types": {{}}, "predicates": {{}}, "nodes": {nodes}}}"#);
            let checked = crate::parse(&text).unwrap().check_levels();
            let expected = cycle.map(|path| {
                format!("{SHAPES}: nodes: {path}: the node reaches itself with no level between")
            });
            assert_eq!(
                checked.err().map(|error| error.to_string()),
                expected,
                "{nodes}"
            );
        }
    }
}

#[cfg(test)]
mod delta_tests {
    use super::*;

    fn report() -> Report {
        let lists = [
            (COMPONENT_TYPE, vec!["minecraft:a", "minecraft:b"]),
            (PREDICATE_TYPE, vec!["minecraft:p"]),
        ];
        lists
            .into_iter()
            .map(|(registry, names)| {
                let names = names.into_iter().map(str::to_owned).collect();
                (registry.to_owned(), ordered_registry(names))
            })
            .collect()
    }

    fn file() -> RawFile {
        serde_json::from_str(
            r#"{"nodes": {}, "roots": {},
                "types": {"minecraft:a": {"bool": {}}, "minecraft:b": {"unit": {}}, "minecraft:c": {"unit": {}}},
                "predicates": {"minecraft:p": {"unit": {}}, "minecraft:q": {"unit": {}}}}"#,
        )
        .unwrap()
    }

    fn written(file: &RawFile) -> String {
        serde_json::to_string(file).unwrap()
    }

    fn delta(text: &str) -> ShapeDelta {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn an_empty_delta_keeps_the_roots_that_the_older_registry_lists() {
        let mut held = file();
        delta(r#"{"older": 1, "newer": 2}"#)
            .apply(&mut held, &report())
            .unwrap();
        assert_eq!(
            written(&held),
            r#"{"nodes":{},"predicates":{"minecraft:p":{"unit": {}}},"roots":{},"types":{"minecraft:a":{"bool": {}},"minecraft:b":{"unit": {}}}}"#
        );
    }

    #[test]
    fn a_delta_replaces_and_adds_roots() {
        let mut held = file();
        let text = r#"{"older": 1, "newer": 2, "changed": {"minecraft:a": {"unit": {}}}}"#;
        delta(text).apply(&mut held, &report()).unwrap();
        assert_eq!(held.types["minecraft:a"].get(), r#"{"unit": {}}"#);
        let mut held = file();
        held.types.remove("minecraft:b");
        let text = r#"{"older": 1, "newer": 2, "added": {"minecraft:b": {"bool": {}}}}"#;
        delta(text).apply(&mut held, &report()).unwrap();
        assert_eq!(held.types["minecraft:b"].get(), r#"{"bool": {}}"#);
    }

    #[test]
    fn a_delta_that_does_nothing_or_names_a_wrong_root_is_an_error() {
        let cases = [
            (
                r#"{"older": 1, "newer": 2, "changed": {"minecraft:a": {"bool":{ }}}}"#,
                "1: minecraft:a: the entry changes nothing",
            ),
            (
                r#"{"older": 1, "newer": 2, "changed": {"minecraft:c": {"bool": {}}}}"#,
                "1: minecraft:c: not in the registry",
            ),
            (
                r#"{"older": 1, "newer": 2, "added": {"minecraft:a": {"unit": {}}}}"#,
                "1: minecraft:a: the file of the newer protocol has the root already",
            ),
        ];
        for (text, expected) in cases {
            let error = delta(text).apply(&mut file(), &report()).unwrap_err();
            assert!(error.to_string().ends_with(expected), "{error}");
        }
    }

    #[test]
    fn a_misnamed_or_gapped_chain_of_delta_files_is_an_error() {
        let cases = [
            (
                &["777-778.json", "776-778.json"][..],
                "776-778.json: not a delta named <n>-<n+1>.json",
            ),
            (
                &["775-776.json", "777-778.json"][..],
                ": no delta for 776, but one exists below it",
            ),
            (
                &["776-777.json"][..],
                ": no delta for 777, but one exists below it",
            ),
        ];
        for (index, (names, expected)) in cases.into_iter().enumerate() {
            let root = std::env::temp_dir()
                .join(format!("mcrs-delta-chain-{}-{index}", std::process::id()));
            let deltas = root.join(DELTAS);
            fs::create_dir_all(&deltas).unwrap();
            for name in names {
                fs::write(deltas.join(name), "").unwrap();
            }
            let error = historical_protocols(&root, &std::iter::empty().collect()).unwrap_err();
            fs::remove_dir_all(&root).unwrap();
            assert!(error.to_string().ends_with(expected), "{error}");
        }
    }
}

const PACKED_WIDTH: usize = 92;

const HISTORY_REGISTRIES: [&str; 22] = [
    "minecraft:entity_type",
    "minecraft:item",
    "minecraft:data_component_type",
    "minecraft:slot_display",
    "minecraft:particle_type",
    "minecraft:block_entity_type",
    "minecraft:attribute",
    "minecraft:custom_stat",
    "minecraft:data_component_predicate_type",
    "minecraft:entity_sub_predicate_type",
    "minecraft:consume_effect_type",
    "minecraft:worldgen/carver_type",
    "minecraft:worldgen/feature_type",
    "minecraft:worldgen/material_condition_type",
    "minecraft:worldgen/material_rule_type",
    "minecraft:environment_attribute",
    "minecraft:test_environment_definition_type",
    "minecraft:enchantment_effect_component_type",
    "minecraft:enchantment_entity_effect_type",
    "minecraft:enchantment_location_based_effect_type",
    "minecraft:enchantment_level_based_value_type",
    "minecraft:enchantment_value_effect_type",
];

const RENAMED_HISTORY: [(&str, &str, u32); 4] = [
    (
        "minecraft:worldgen/carver_type",
        "minecraft:worldgen/carver",
        776,
    ),
    (
        "minecraft:worldgen/feature_type",
        "minecraft:worldgen/feature",
        776,
    ),
    (
        "minecraft:worldgen/material_condition_type",
        "minecraft:worldgen/material_condition",
        776,
    ),
    (
        "minecraft:worldgen/material_rule_type",
        "minecraft:worldgen/material_rule",
        776,
    ),
];

fn older_name(registry: &str, protocol: u32) -> Option<&'static str> {
    RENAMED_HISTORY
        .iter()
        .find(|&&(name, _, since)| name == registry && since == protocol)
        .map(|&(_, older, _)| older)
}

pub struct ProtocolRegistries {
    pub protocol: u32,
    pub lists: BTreeMap<String, Vec<String>>,
}

pub fn protocol_registries(root: &Path) -> Result<Vec<ProtocolRegistries>, KeysError> {
    let path = root.join(PROTOCOLS);
    let entries = fs::read_dir(&path).map_err(|source| KeysError::Io {
        path: path.clone(),
        source,
    })?;
    let mut protocols = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(|source| KeysError::Io {
            path: path.clone(),
            source,
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Ok(protocol) = name.parse::<u32>()
            && protocol < NATIVE_PROTOCOL
        {
            protocols.insert(protocol);
        }
    }
    let mut out = Vec::with_capacity(protocols.len());
    for protocol in protocols {
        let relative = registries_path(protocol);
        let full = root.join(&relative);
        let text =
            fs::read_to_string(&full).map_err(|source| KeysError::Io { path: full, source })?;
        let lists = serde_json::from_str(&text).map_err(|source| KeysError::DeltaParse {
            path: relative,
            source,
        })?;
        out.push(ProtocolRegistries { protocol, lists });
    }
    Ok(out)
}

pub fn add_history(
    files: &mut Files,
    owners: &[Owner],
    registries: &registries::Report,
    protocols: &[ProtocolRegistries],
    dirs: &CrateDirs,
) -> Result<(), KeysError> {
    for registry in HISTORY_REGISTRIES {
        let owner = owners
            .iter()
            .find(|owner| owner.registry == registry)
            .ok_or_else(|| KeysError::NotGenerated {
                file: registry.to_owned(),
            })?;
        let (ValueType::Enum(name) | ValueType::NoStdEnum(name)) = owner.value else {
            return Err(KeysError::NotGenerated {
                file: registry.to_owned(),
            });
        };
        let report = registries
            .get(registry)
            .ok_or_else(|| KeysError::NotGenerated {
                file: registry.to_owned(),
            })?;
        let module = constant_name::identity(registry)?;
        let path = dirs.source(owner.krate, &format!("{module}_keys"))?;
        let file = files
            .get_mut(&path)
            .ok_or_else(|| KeysError::NotGenerated { file: path.clone() })?;
        let key_order = if file.contains(ENUM_MACRO) {
            "mcrs_minecraft_registries::static_key::KeyOrder"
        } else {
            "mcrs_minecraft_static_registry::KeyOrder"
        };
        file.push_str(&history_text(registry, name, key_order, report, protocols)?);
    }
    Ok(())
}

fn history_text(
    registry: &str,
    name: &str,
    key_order: &str,
    report: &registries::Registry,
    protocols: &[ProtocolRegistries],
) -> Result<String, KeysError> {
    let native = by_protocol_id(registry, report)?;
    let variants: BTreeMap<&str, (usize, String)> =
        constant_name::constants(registry, native.iter().copied(), &[])?
            .into_iter()
            .enumerate()
            .map(|(id, (constant, key))| (key, (id, constant_name::variant(&constant))))
            .collect();
    let stem = constant_name::identity(registry)?.to_ascii_uppercase();
    let mut out = format!("\nuse {key_order};\n");
    for ProtocolRegistries { protocol, lists } in protocols {
        let Some(keys) = lists
            .get(registry)
            .or_else(|| lists.get(older_name(registry, *protocol)?))
        else {
            continue;
        };
        let mut ids: Vec<Option<usize>> = vec![None; native.len()];
        let mut typed = Vec::with_capacity(keys.len());
        let mut retired = String::new();
        for (old, key) in keys.iter().enumerate() {
            match variants.get(key.as_str()) {
                Some((id, variant)) => {
                    if let Some(slot) = ids.get_mut(*id) {
                        *slot = Some(old);
                    }
                    typed.push(format!("Some({name}::{variant}),"));
                }
                None => {
                    typed.push("None,".to_owned());
                    let constant = constant_name::constant(registry, key)?;
                    retired.push_str(&format!(
                        "\npub const {constant}_{protocol}: u32 = {old};\n"
                    ));
                }
            }
        }
        let names: Vec<String> = keys.iter().map(|key| format!("{key:?},")).collect();
        let ids: Vec<String> = ids
            .iter()
            .map(|id| id.map_or_else(|| "None,".to_owned(), |id| format!("Some({id}),")))
            .collect();
        out.push_str(&format!(
            "\n#[rustfmt::skip]\npub static {stem}_{protocol}: KeyOrder<{name}> = KeyOrder::new(\n    &[\n{}    ],\n    &[\n{}    ],\n    &[\n{}    ],\n);\n",
            packed(&names),
            packed(&typed),
            packed(&ids),
        ));
        out.push_str(&retired);
    }
    Ok(out)
}

fn packed(items: &[String]) -> String {
    let mut out = String::new();
    let mut line = String::new();
    for item in items {
        if !line.is_empty() && line.len() + item.len() + 1 > PACKED_WIDTH {
            out.push_str(&format!("        {line}\n"));
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(item);
    }
    if !line.is_empty() {
        out.push_str(&format!("        {line}\n"));
    }
    out
}
