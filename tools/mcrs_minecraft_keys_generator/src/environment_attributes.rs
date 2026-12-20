use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::Deserialize;

use mcrs_minecraft_reports::{ReportError, registries};

use crate::constant_name;
use crate::error::KeysError;

pub const DEFINITIONS: &str = "tools/mcrs_minecraft_keys_generator/environment_attribute.json";
pub const TABLE_FILE: &str =
    "crates/data/world/mcrs_minecraft_environment_attribute/src/attribute_table.rs";
const REGISTRY: &str = "minecraft:environment_attribute";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    types: BTreeMap<String, Storage>,
    attributes: BTreeMap<String, Row>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Storage {
    Plain,
    Heap,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    range: Option<Range>,
    scope: Scope,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Range {
    Named(NamedRange),
    Explicit { min: f32, max: f32 },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum NamedRange {
    Unit,
    NonNegative,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Scope {
    ServerOnly,
    Global,
    Positional,
    Blended,
}

struct Attribute {
    variant: String,
    storage: Storage,
    info: String,
}

pub fn table_impl(report: &registries::Report, json: &str) -> Result<String, KeysError> {
    let table: Table = serde_json::from_str(json).map_err(|source| ReportError::Definitions {
        definitions: DEFINITIONS.to_owned(),
        source,
    })?;
    registries::check_keys(report, REGISTRY, DEFINITIONS, table.attributes.keys())?;
    let mut attributes = Vec::new();
    for name in registries::ordered(report, REGISTRY)? {
        let row = table
            .attributes
            .get(name)
            .ok_or_else(|| ReportError::KeysDiffer {
                definitions: DEFINITIONS.to_owned(),
                registry: REGISTRY.to_owned(),
                missing: vec![name.to_owned()],
                extra: Vec::new(),
            })?;
        let storage =
            *table
                .types
                .get(&row.kind)
                .ok_or_else(|| KeysError::EnvironmentAttributeType {
                    definitions: DEFINITIONS,
                    name: name.to_owned(),
                    kind: row.kind.clone(),
                })?;
        attributes.push(Attribute {
            variant: constant_name::variant(&constant_name::constant(REGISTRY, name)?),
            storage,
            info: info_expression(row),
        });
    }
    let mut out = String::from(
        "use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;\n\
         use mcrs_minecraft_environment_modifier::Bounds;\n\n\
         use crate::kind::{AttributeInfo, AttributeType, Scope, row};\n\n",
    );
    write_info(&mut out, &attributes);
    let plain = subset(&attributes, Storage::Plain);
    let heap = subset(&attributes, Storage::Heap);
    write_subset(&mut out, "PlainAttribute", &plain);
    write_subset(&mut out, "HeapAttribute", &heap);
    out.push_str(
        "impl TryFrom<EnvironmentAttribute> for PlainAttribute {\n\
         type Error = HeapAttribute;\n\n\
         fn try_from(attribute: EnvironmentAttribute) -> Result<Self, HeapAttribute> {\n\
         use EnvironmentAttribute as A;\n\
         match attribute {\n",
    );
    for variant in &plain {
        let _ = writeln!(out, "A::{variant} => Ok(Self::{variant}),");
    }
    for variant in &heap {
        let _ = writeln!(out, "A::{variant} => Err(HeapAttribute::{variant}),");
    }
    out.push_str("}\n}\n}\n");
    Ok(out)
}

fn info_expression(row: &Row) -> String {
    let kind = constant_name::variant(&row.kind.to_ascii_uppercase());
    let range = match &row.range {
        None => "None".to_owned(),
        Some(Range::Named(NamedRange::Unit)) => "Some(Bounds::UNIT)".to_owned(),
        Some(Range::Named(NamedRange::NonNegative)) => "Some(Bounds::NON_NEGATIVE)".to_owned(),
        Some(Range::Explicit { min, max }) => {
            format!("Some(Bounds {{ min: {min:?}, max: {max:?} }})")
        }
    };
    let scope = match row.scope {
        Scope::ServerOnly => "ServerOnly",
        Scope::Global => "Global",
        Scope::Positional => "Positional",
        Scope::Blended => "Blended",
    };
    format!("row(T::{kind}, {range}, S::{scope})")
}

fn write_info(out: &mut String, attributes: &[Attribute]) {
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for attribute in attributes {
        match groups.iter_mut().find(|(info, _)| *info == attribute.info) {
            Some((_, variants)) => variants.push(&attribute.variant),
            None => groups.push((&attribute.info, vec![&attribute.variant])),
        }
    }
    out.push_str(
        "#[must_use]\n\
         pub const fn info(attribute: EnvironmentAttribute) -> AttributeInfo {\n\
         use AttributeType as T;\n\
         use EnvironmentAttribute as A;\n\
         use Scope as S;\n\
         match attribute {\n",
    );
    for (info, variants) in groups {
        let pattern: Vec<String> = variants
            .iter()
            .map(|variant| format!("A::{variant}"))
            .collect();
        let _ = writeln!(out, "{} => {info},", pattern.join(" | "));
    }
    out.push_str("}\n}\n\n");
}

fn subset(attributes: &[Attribute], storage: Storage) -> Vec<&str> {
    attributes
        .iter()
        .filter(|attribute| attribute.storage == storage)
        .map(|attribute| attribute.variant.as_str())
        .collect()
}

fn write_subset(out: &mut String, name: &str, variants: &[&str]) {
    let count = variants.len();
    let _ = write!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]\n\
         pub enum {name} {{\n"
    );
    for variant in variants {
        let _ = writeln!(out, "{variant},");
    }
    let _ = write!(
        out,
        "}}\n\n\
         impl {name} {{\n\
         pub const COUNT: usize = {count};\n\
         pub const ALL: [{name}; {name}::COUNT] = [\n"
    );
    for variant in variants {
        let _ = writeln!(out, "{name}::{variant},");
    }
    let _ = write!(
        out,
        "];\n\n\
         #[must_use]\n\
         pub const fn index(self) -> usize {{\n\
         self as usize\n\
         }}\n\n\
         #[must_use]\n\
         pub fn select<T>(self, table: &[T; {name}::COUNT]) -> &T {{\n\
         match self {{\n"
    );
    for (index, variant) in variants.iter().enumerate() {
        let _ = writeln!(out, "Self::{variant} => &table[{index}],");
    }
    let _ = write!(
        out,
        "}}\n}}\n\n\
         #[must_use]\n\
         pub fn select_mut<T>(self, table: &mut [T; {name}::COUNT]) -> &mut T {{\n\
         match self {{\n"
    );
    for (index, variant) in variants.iter().enumerate() {
        let _ = writeln!(out, "Self::{variant} => &mut table[{index}],");
    }
    let _ = write!(
        out,
        "}}\n}}\n}}\n\n\
         impl From<{name}> for EnvironmentAttribute {{\n\
         fn from(attribute: {name}) -> Self {{\n\
         use EnvironmentAttribute as A;\n\
         match attribute {{\n"
    );
    for variant in variants {
        let _ = writeln!(out, "{name}::{variant} => A::{variant},");
    }
    out.push_str("}\n}\n}\n\n");
}
