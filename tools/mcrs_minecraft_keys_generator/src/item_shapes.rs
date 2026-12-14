use std::collections::BTreeSet;

use mcrs_minecraft_reports::Names;
use mcrs_minecraft_reports::registries::{self, Report, ordered};

use crate::constant_name;
use crate::crate_dirs::CrateDirs;
use crate::error::KeysError;
use crate::keys::Files;
use crate::shape_file::{
    self, COMPONENT_TYPE, KeyedValue, Node, NodeId, PREDICATE_TYPE, SHAPES, Saved, ShapeFile,
    SwapAnimation,
};
use crate::shapes_file::{self, shapes_file};
use crate::target;

pub(crate) const KEY_CRATE: &str = "mcrs_minecraft_item_component_key";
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
            shapes_file(file, registries)?,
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
        Node::Stack | Node::Slots(_) => Ok(true),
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
