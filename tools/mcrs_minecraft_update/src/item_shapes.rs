use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::constant_name;
use crate::corpus;
use crate::crate_dirs::CrateDirs;
use crate::keys::Files;
use crate::registries::{self, Report, ordered};
use crate::rustfmt;
use crate::shape_file::{
    self, COMPONENT_TYPE, KeyedValue, Node, PREDICATE_TYPE, SHAPES, Saved, ShapeFile, SwapAnimation,
};
use crate::shapes_file::shapes_file;
use crate::target;

pub const KEY_CRATE: &str = "mcrs_minecraft_item_component_key";
pub const SHAPE_CRATE: &str = "mcrs_minecraft_item_shape";

const FLAGS_MODULE: &str = "data_component_type_flags";
const COMPONENT_TYPE_MODULE: &str = "component_type";

const COMPONENT_TYPE_FILE: &str = "#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]\n\
     pub struct ComponentType(pub u16);\n";

pub fn read(root: &Path) -> Result<ShapeFile, String> {
    let path = root.join(SHAPES);
    let text = fs::read_to_string(&path).map_err(|error| corpus::io(&path, error))?;
    shape_file::parse(&text).map_err(|error| format!("{SHAPES}: {error}"))
}

pub fn add_key_files(
    files: &mut Files,
    file: &ShapeFile,
    registries: &Report,
    dirs: &CrateDirs,
) -> Result<(), String> {
    let lib = dirs.source(KEY_CRATE, "lib")?;
    let generated = files
        .get(&lib)
        .ok_or_else(|| format!("{lib}: not generated"))?;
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
    ] {
        let text = rustfmt::rustfmt(&path, &text)?;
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

pub fn check_keys(file: &ShapeFile, registries: &Report) -> Result<(), String> {
    registries::check_keys(
        registries,
        COMPONENT_TYPE,
        &format!("{SHAPES}: types"),
        file.types.keys(),
    )?;
    registries::check_keys(
        registries,
        PREDICATE_TYPE,
        &format!("{SHAPES}: predicates"),
        file.predicates.keys(),
    )
}

struct Flag {
    set: &'static str,
    holds: fn(&ShapeFile, &shape_file::Root) -> Result<bool, String>,
}

const FLAGS: [Flag; 5] = [
    Flag {
        set: "TRANSIENT",
        holds: |_, root| Ok(root.saved == Saved::NotSaved),
    },
    Flag {
        set: "UNIT",
        holds: |_, root| {
            Ok(match &root.node {
                Node::Unit => true,
                Node::SavedNbt(node) => matches!(**node, Node::Unit),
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
        holds: |file, root| reaches_stack(file, &root.node, &mut BTreeSet::new()),
    },
    Flag {
        set: "NBT_WIRE",
        holds: |_, root| Ok(matches!(root.node, Node::Nbt(_) | Node::SavedNbt(_))),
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

fn flags_file(file: &ShapeFile, registries: &Report) -> Result<String, String> {
    check_keys(file, registries)?;
    let mut out = String::from("use crate::data_component_type_keys::DataComponentType;\n\n");
    for flag in &FLAGS {
        out.push_str(&format!("const {}: &[DataComponentType] = &[\n", flag.set));
        for name in ordered(registries, COMPONENT_TYPE)? {
            let root = file
                .types
                .get(name)
                .ok_or_else(|| format!("{SHAPES}: {name}: no shape"))?;
            if (flag.holds)(file, root)? {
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

fn reaches_stack<'f>(
    file: &'f ShapeFile,
    node: &'f Node,
    visited: &mut BTreeSet<&'f str>,
) -> Result<bool, String> {
    let any = |nodes: &[&'f Node], visited: &mut BTreeSet<&'f str>| {
        for node in nodes {
            if reaches_stack(file, node, visited)? {
                return Ok(true);
            }
        }
        Ok(false)
    };
    match node {
        Node::Stack | Node::Slots(_) => Ok(true),
        Node::KeyedMap(map) => Ok(map.value == KeyedValue::Own),
        Node::Use(name) => {
            if visited.insert(name.as_str()) {
                reaches_stack(file, file.named(name)?, visited)
            } else {
                Ok(false)
            }
        }
        Node::Optional(item) | Node::SavedNbt(item) => any(&[&**item], visited),
        Node::List(list) => any(&[&list.item], visited),
        Node::Repeat(repeat) => any(&[&repeat.item], visited),
        Node::Set(item) => any(&[&**item], visited),
        Node::Multimap(multimap) => any(&[&multimap.item], visited),
        Node::Map { key, value } => any(&[&**key, &**value], visited),
        Node::Record { fields, .. } => {
            let fields: Vec<&Node> = fields.iter().map(|field| &field.shape).collect();
            any(&fields, visited)
        }
        Node::Choice(choice) => {
            let cases: Vec<&Node> = choice.cases.iter().collect();
            any(&cases, visited)
        }
        Node::EntryOrInline(entry) => match &entry.inline {
            Some(inline) => any(&[inline], visited),
            None => Ok(false),
        },
        Node::Unit
        | Node::Bool
        | Node::Byte(_)
        | Node::Int(_)
        | Node::FixedInt(_)
        | Node::Long
        | Node::Float(_)
        | Node::Double
        | Node::String(_)
        | Node::Name
        | Node::Entry(_)
        | Node::Word(_)
        | Node::Text
        | Node::Nbt(_)
        | Node::Position
        | Node::Bounds(_)
        | Node::EntrySet(_)
        | Node::TypedNbt(_) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Report {
        registries::parse(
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
            let file = shape_file::parse(text).unwrap();
            let error = check_keys(&file, &report()).unwrap_err();
            assert!(error.ends_with(expected), "{error}");
        }
    }
}
