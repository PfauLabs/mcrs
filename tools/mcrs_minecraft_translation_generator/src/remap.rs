use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;

use std::path::Path;

use serde::Deserialize;

use crate::error::TranslationError;

pub(crate) const PACKET_TABLES: [&str; 9] = [
    "handshake/serverbound",
    "status/clientbound",
    "status/serverbound",
    "login/clientbound",
    "login/serverbound",
    "configuration/clientbound",
    "configuration/serverbound",
    "play/clientbound",
    "play/serverbound",
];

#[derive(Deserialize)]
pub(crate) struct VersionFile {
    pub(crate) protocol_version: i32,
}

#[derive(Deserialize)]
struct SchemaFile {
    protocol: i32,
    releases: Vec<String>,
}

#[derive(Deserialize)]
struct BlocksFile {
    state_count: u32,
    blocks: Vec<BlockRow>,
}

#[derive(Deserialize)]
pub(crate) struct BlockRow {
    name: String,
    first_state: u32,
    default_offset: u32,
    properties: Vec<PropertyRow>,
}

#[derive(Deserialize)]
struct PropertyRow {
    name: String,
    values: Vec<String>,
}

#[derive(Deserialize)]
struct HopFile {
    older: i32,
    newer: i32,
    packets: Vec<PacketRow>,
}

#[derive(Deserialize)]
struct PacketRow {
    state: String,
    direction: String,
    packet: Option<String>,
    older: Option<String>,
    class: String,
    status: String,
}

pub(crate) struct Schema {
    pub(crate) protocol: i32,
    pub(crate) releases: Vec<String>,
    pub(crate) domains: BTreeMap<String, Vec<String>>,
    pub(crate) data_registries: Option<Vec<String>>,
    pub(crate) blocks: Vec<BlockRow>,
    pub(crate) substitutes: Option<Substitutes>,
    pub(crate) renames: Renames,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SubstituteRow {
    Plain(String),
    Mapped(MappedRow),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MappedRow {
    to: String,
    values: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    from: BTreeMap<String, String>,
}

#[derive(Default)]
pub(crate) struct Substitute {
    pub(crate) to: String,
    fixed: BTreeMap<String, String>,
    mapped: BTreeMap<String, BTreeMap<String, String>>,
    renamed: BTreeMap<String, String>,
}

impl Substitute {
    fn source_property<'a>(&'a self, property: &'a str) -> &'a str {
        self.renamed.get(property).map_or(property, String::as_str)
    }
}

type Substitutes = BTreeMap<String, BTreeMap<String, Substitute>>;

type Renames = BTreeMap<String, BTreeMap<String, String>>;

impl Schema {
    pub(crate) fn substitute<'a>(&'a self, registry: &str, key: &'a str) -> &'a str {
        self.substitutes
            .as_ref()
            .and_then(|substitutes| substitutes.get(registry)?.get(key))
            .map_or(key, |row| row.to.as_str())
    }
}

pub(crate) struct Span {
    pub(crate) start: usize,
    pub(crate) len: usize,
}

pub(crate) type Result<T> = std::result::Result<T, TranslationError>;

pub(crate) fn invalid(what: impl std::fmt::Display) -> TranslationError {
    TranslationError::Invalid(what.to_string())
}

pub(crate) fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).map_err(|source| TranslationError::io(path, source))?;
    serde_json::from_slice(&bytes)
        .map_err(|source| TranslationError::json(path.display().to_string(), source))
}

fn block_keys(file: &BlocksFile) -> Result<Vec<String>> {
    let mut keys = Vec::new();
    for block in &file.blocks {
        if usize::try_from(block.first_state).ok() != Some(keys.len()) {
            return Err(invalid(format!(
                "{}: the state ids are not dense",
                block.name
            )));
        }
        let mut combos = vec![block.name.clone()];
        for property in &block.properties {
            combos = combos
                .iter()
                .flat_map(|prefix| {
                    property
                        .values
                        .iter()
                        .map(move |value| format!("{prefix}|{}={value}", property.name))
                })
                .collect();
        }
        keys.extend(combos);
    }
    if usize::try_from(file.state_count).ok() != Some(keys.len()) {
        return Err(invalid("the block state count differs from the rows"));
    }
    Ok(keys)
}

pub(crate) fn read_schema(dir: &Path) -> Result<Schema> {
    let schema: SchemaFile = read_json(&dir.join("schema.json"))?;
    let mut domains: BTreeMap<String, Vec<String>> = read_json(&dir.join("registries.json"))?;
    let packets: BTreeMap<String, Vec<String>> = read_json(&dir.join("packets.json"))?;
    for (table, names) in packets {
        if !PACKET_TABLES.contains(&table.as_str()) {
            return Err(invalid(format!(
                "{}: unknown packet table {table}",
                dir.display()
            )));
        }
        domains.insert(format!("packets:{table}"), names);
    }
    let blocks: BlocksFile = read_json(&dir.join("blocks.json"))?;
    domains.insert("block_state".to_owned(), block_keys(&blocks)?);
    let data_registries = match dir.join("data_registries.json") {
        path if path.is_file() => Some(read_json::<Vec<String>>(&path)?),
        _ => None,
    };
    Ok(Schema {
        protocol: schema.protocol,
        releases: schema.releases,
        domains,
        data_registries,
        blocks: blocks.blocks,
        substitutes: None,
        renames: Renames::new(),
    })
}

fn entry(id: usize) -> Result<u16> {
    id.checked_add(1)
        .and_then(|entry| u16::try_from(entry).ok())
        .ok_or_else(|| invalid(format!("{id}: the id does not fit a table entry")))
}

pub(crate) fn key_index(keys: &[String]) -> HashMap<&str, usize> {
    keys.iter()
        .enumerate()
        .map(|(id, key)| (key.as_str(), id))
        .collect()
}

fn map(from: &[String], to: &[String]) -> Result<Vec<u16>> {
    let index = key_index(to);
    from.iter()
        .map(|key| index.get(key.as_str()).map_or(Ok(0), |&id| entry(id)))
        .collect()
}

fn parse_target(path: &Path, key: &str, text: &str) -> Result<(String, BTreeMap<String, String>)> {
    let bad = |what: &str| invalid(format!("{}: {key}: {text}: {what}", path.display()));
    let Some((base, rest)) = text.split_once('[') else {
        return Ok((text.to_owned(), BTreeMap::new()));
    };
    let list = rest
        .strip_suffix(']')
        .filter(|list| !list.is_empty())
        .ok_or_else(|| bad("the bracket suffix is not a property list"))?;
    let mut fixed = BTreeMap::new();
    for pair in list.split(',') {
        let (property, value) = pair
            .split_once('=')
            .filter(|(property, value)| !property.is_empty() && !value.is_empty())
            .ok_or_else(|| bad("a fixed property is not name=value"))?;
        if fixed
            .insert(property.to_owned(), value.to_owned())
            .is_some()
        {
            return Err(bad("a property is fixed twice"));
        }
    }
    Ok((base.to_owned(), fixed))
}

fn find_block<'a>(blocks: &'a [BlockRow], name: &str) -> Option<&'a BlockRow> {
    blocks.iter().find(|block| block.name == name)
}

fn check_block_rule(
    path: &Path,
    key: &str,
    substitute: &Substitute,
    older: &Schema,
    newer: &Schema,
) -> Result<()> {
    let bad = |what: String| invalid(format!("{}: {key}: {what}", path.display()));
    let target = find_block(&older.blocks, &substitute.to)
        .ok_or_else(|| bad(format!("{} is not a block", substitute.to)))?;
    let source = find_block(&newer.blocks, key).ok_or_else(|| bad("is not a block".to_owned()))?;
    for (property, value) in &substitute.fixed {
        let row = target
            .properties
            .iter()
            .find(|row| row.name == *property)
            .ok_or_else(|| bad(format!("{property} is not a property of {}", target.name)))?;
        if !row.values.contains(value) {
            return Err(bad(format!(
                "{value} is not a value of {property} of {}",
                target.name
            )));
        }
        if substitute.mapped.contains_key(property) {
            return Err(bad(format!("{property} is both fixed and mapped")));
        }
    }
    for (property, values) in &substitute.mapped {
        let (Some(from), Some(to)) = (
            source
                .properties
                .iter()
                .find(|row| row.name == substitute.source_property(property)),
            target.properties.iter().find(|row| row.name == *property),
        ) else {
            return Err(bad(format!("{property} is not a property of both blocks")));
        };
        let covered = values.len() == from.values.len()
            && from.values.iter().all(|value| values.contains_key(value));
        if !covered {
            return Err(bad(format!(
                "the map of {property} does not cover its values"
            )));
        }
        if let Some(value) = values.values().find(|value| !to.values.contains(*value)) {
            return Err(bad(format!(
                "{value} is not a value of {property} of {}",
                target.name
            )));
        }
    }
    if let Some(property) = substitute
        .renamed
        .keys()
        .find(|property| !substitute.mapped.contains_key(*property))
    {
        return Err(bad(format!("{property} is renamed and has no value map")));
    }
    Ok(())
}

fn read_substitutes(path: &Path, older: &Schema, newer: &Schema) -> Result<Option<Substitutes>> {
    if !path.exists() {
        return Ok(None);
    }
    let file: SubstituteFile = read_json(path)?;
    check_substitutes(path, file, older, newer).map(Some)
}

type SubstituteFile = BTreeMap<String, BTreeMap<String, SubstituteRow>>;

fn check_substitutes(
    path: &Path,
    file: SubstituteFile,
    older: &Schema,
    newer: &Schema,
) -> Result<Substitutes> {
    let mut out = Substitutes::new();
    for (registry, rows) in file {
        let (Some(old), Some(new)) = (older.domains.get(&registry), newer.domains.get(&registry))
        else {
            return Err(invalid(format!(
                "{}: {registry} is not a registry of both protocols",
                path.display()
            )));
        };
        if !registry.starts_with("minecraft:") {
            return Err(invalid(format!(
                "{}: {registry} is not a registry",
                path.display()
            )));
        }
        let is_block = registry == BLOCK;
        let mut parsed = BTreeMap::new();
        for (key, row) in rows {
            let (text, mapped, renamed, object) = match row {
                SubstituteRow::Plain(text) => (text, BTreeMap::new(), BTreeMap::new(), false),
                SubstituteRow::Mapped(row) => (row.to, row.values, row.from, true),
            };
            let (to, fixed) = parse_target(path, &key, &text)?;
            if !is_block && (object || !fixed.is_empty()) {
                return Err(invalid(format!(
                    "{}: {key}: only a block has a bracket suffix or a value map",
                    path.display()
                )));
            }
            let shared_values = is_block && object && to == key && old.contains(&key);
            if !new.contains(&key) || (old.contains(&key) && !shared_values) {
                return Err(invalid(format!(
                    "{}: {key} is not a source-only key of {registry}",
                    path.display()
                )));
            }
            if !old.contains(&to) {
                return Err(invalid(format!(
                    "{}: {to} is not a key of {registry} in protocol {}",
                    path.display(),
                    older.protocol
                )));
            }
            let substitute = Substitute {
                to,
                fixed,
                mapped,
                renamed,
            };
            if is_block {
                check_block_rule(path, &key, &substitute, older, newer)?;
            }
            parsed.insert(key, substitute);
        }
        out.insert(registry, parsed);
    }
    Ok(out)
}

fn state_count(block: &BlockRow) -> Result<usize> {
    block
        .properties
        .iter()
        .try_fold(1usize, |count, property| {
            count.checked_mul(property.values.len())
        })
        .ok_or_else(|| invalid(format!("{}: too many states", block.name)))
}

fn state_values(block: &BlockRow, offset: usize) -> Result<Vec<&str>> {
    let mut rest = offset;
    let mut values = Vec::with_capacity(block.properties.len());
    for property in block.properties.iter().rev() {
        let len = property.values.len();
        let value = rest
            .checked_rem(len)
            .and_then(|position| property.values.get(position))
            .ok_or_else(|| invalid(format!("{}: {} has no values", block.name, property.name)))?;
        values.push(value.as_str());
        rest = rest.checked_div(len).unwrap_or_default();
    }
    if rest != 0 {
        return Err(invalid(format!(
            "{}: state {offset} is out of range",
            block.name
        )));
    }
    values.reverse();
    Ok(values)
}

fn substitute_state(
    block: &BlockRow,
    offset: usize,
    target: &BlockRow,
    rule: Option<&Substitute>,
) -> Result<usize> {
    let values = state_values(block, offset)?;
    let default = usize::try_from(target.default_offset).map_err(invalid)?;
    let defaults = state_values(target, default)?;
    let mut position = 0usize;
    for (property, default) in target.properties.iter().zip(defaults) {
        let same_name = block
            .properties
            .iter()
            .position(|other| other.name == property.name)
            .and_then(|index| values.get(index).copied());
        let value = rule
            .and_then(|rule| rule.fixed.get(&property.name))
            .map(String::as_str)
            .or_else(|| {
                let rule = rule?;
                let map = rule.mapped.get(&property.name)?;
                let source = rule.source_property(&property.name);
                let index = block
                    .properties
                    .iter()
                    .position(|other| other.name == source)?;
                map.get(*values.get(index)?).map(String::as_str)
            })
            .or(same_name)
            .unwrap_or(default);
        let index = property
            .values
            .iter()
            .position(|other| other == value)
            .ok_or_else(|| {
                invalid(format!(
                    "{}: the value {value} of {} is not a value of {}",
                    block.name, property.name, target.name
                ))
            })?;
        position = position
            .checked_mul(property.values.len())
            .and_then(|position| position.checked_add(index))
            .ok_or_else(|| invalid(format!("{}: too many states", target.name)))?;
    }
    usize::try_from(target.first_state)
        .map_err(invalid)?
        .checked_add(position)
        .ok_or_else(|| invalid(format!("{}: too many states", target.name)))
}

fn substitute_states(
    table: &mut [u16],
    newer: &Schema,
    older: &Schema,
    substitutes: &Substitutes,
) -> Result<()> {
    let overrides = substitutes.get(BLOCK);
    let rows: HashMap<&str, &BlockRow> = older
        .blocks
        .iter()
        .map(|block| (block.name.as_str(), block))
        .collect();
    for block in &newer.blocks {
        let rule = overrides.and_then(|overrides| overrides.get(&block.name));
        let name = rule.map_or(&block.name, |rule| &rule.to);
        let Some(target) = rows.get(name.as_str()) else {
            continue;
        };
        let first = usize::try_from(block.first_state).map_err(invalid)?;
        for offset in 0..state_count(block)? {
            let slot = first
                .checked_add(offset)
                .and_then(|id| table.get_mut(id))
                .ok_or_else(|| invalid(format!("{}: a state has no id", block.name)))?;
            if *slot == 0 {
                *slot = entry(substitute_state(block, offset, target, rule)?)?;
            }
        }
    }
    Ok(())
}

fn substitute(table: &mut [u16], domain: &str, newer: &Schema, older: &Schema) -> Result<()> {
    let Some(substitutes) = &older.substitutes else {
        return Ok(());
    };
    if domain == "block_state" {
        return substitute_states(table, newer, older, substitutes);
    }
    let (Some(keys), Some(targets)) = (newer.domains.get(domain), older.domains.get(domain)) else {
        return Ok(());
    };
    let index = key_index(targets);
    let rows = substitutes.get(domain);
    let blocks = substitutes.get(BLOCK).filter(|_| domain == ITEM);
    for (slot, key) in table.iter_mut().zip(keys) {
        let target = rows
            .and_then(|rows| rows.get(key))
            .or_else(|| blocks.and_then(|blocks| blocks.get(key)))
            .map(|row| &row.to);
        let Some(target) = target.filter(|_| *slot == 0) else {
            continue;
        };
        let id = index.get(target.as_str()).ok_or_else(|| {
            invalid(format!(
                "{domain}: the substitute {target} of {key} has no id"
            ))
        })?;
        *slot = entry(*id)?;
    }
    Ok(())
}

fn step(schemas: &[Schema], domain: &str, from: usize, to: usize) -> Result<Option<Vec<u16>>> {
    let (Some(source), Some(target)) = (schemas.get(from), schemas.get(to)) else {
        return Ok(None);
    };
    let (Some(keys), Some(other)) = (source.domains.get(domain), target.domains.get(domain)) else {
        return Ok(None);
    };
    let mut table = if from.checked_add(1) == Some(to) {
        map(&renamed(keys, domain, &source.renames), other)?
    } else {
        map(keys, other)?
    };
    if to.checked_add(1) == Some(from) {
        substitute(&mut table, domain, source, target)?;
    }
    Ok(Some(table))
}

fn renamed(keys: &[String], domain: &str, renames: &Renames) -> Vec<String> {
    let registry = if domain == "block_state" {
        BLOCK
    } else {
        domain
    };
    let Some(rows) = renames.get(registry) else {
        return keys.to_vec();
    };
    keys.iter()
        .map(|key| {
            let (name, properties) = key
                .find('|')
                .and_then(|at| key.split_at_checked(at))
                .unwrap_or((key.as_str(), ""));
            rows.get(name)
                .map_or_else(|| key.clone(), |newer| format!("{newer}{properties}"))
        })
        .collect()
}

fn push(blob: &mut Vec<u8>, entries: &[u16]) -> Span {
    let start = blob.len() / 2;
    for entry in entries {
        blob.extend_from_slice(&entry.to_le_bytes());
    }
    Span {
        start,
        len: entries.len(),
    }
}

fn span_literal(span: Option<&Span>) -> String {
    match span {
        None => "None".to_owned(),
        Some(span) => format!("Some(Span {{ start: {}, len: {} }})", span.start, span.len),
    }
}

fn chain(schemas: &[Schema], domain: &str, from: usize, to: usize) -> Result<Option<Vec<u16>>> {
    let path: Vec<usize> = if from <= to {
        (from..=to).collect()
    } else {
        (to..=from).rev().collect()
    };
    let Some(first) = schemas
        .get(from)
        .and_then(|schema| schema.domains.get(domain))
    else {
        return Ok(None);
    };
    let mut composed: Vec<Option<usize>> = (0..first.len()).map(Some).collect();
    for hop in path.windows(2) {
        let (Some(&a), Some(&b)) = (hop.first(), hop.get(1)) else {
            continue;
        };
        let Some(table) = step(schemas, domain, a, b)? else {
            return Ok(None);
        };
        for slot in &mut composed {
            *slot = slot
                .and_then(|id| table.get(id).copied())
                .and_then(|next| usize::from(next).checked_sub(1));
        }
    }
    composed
        .into_iter()
        .map(|id| id.map_or(Ok(0), entry))
        .collect::<Result<Vec<u16>>>()
        .map(Some)
}

#[derive(Default)]
pub(crate) struct Generated {
    pub(crate) blob: Vec<u8>,
    pub(crate) up: String,
    pub(crate) down: String,
    pub(crate) to_native: String,
    pub(crate) from_native: String,
    pub(crate) sizes: String,
}

impl Generated {
    pub(crate) fn domain(&mut self, schemas: &[Schema], native: usize, domain: &str) -> Result<()> {
        let mut ups = Vec::new();
        let mut downs = Vec::new();
        for newer in 1..schemas.len() {
            let older = newer.saturating_sub(1);
            let forward =
                step(schemas, domain, older, newer)?.map(|table| push(&mut self.blob, &table));
            let backward =
                step(schemas, domain, newer, older)?.map(|table| push(&mut self.blob, &table));
            ups.push(span_literal(forward.as_ref()));
            downs.push(span_literal(backward.as_ref()));
        }
        let mut stars_to = Vec::new();
        let mut stars_from = Vec::new();
        for index in 0..schemas.len() {
            let (to, from) = if index == native {
                (None, None)
            } else {
                (
                    chain(schemas, domain, index, native)?
                        .map(|table| push(&mut self.blob, &table)),
                    chain(schemas, domain, native, index)?
                        .map(|table| push(&mut self.blob, &table)),
                )
            };
            stars_to.push(span_literal(to.as_ref()));
            stars_from.push(span_literal(from.as_ref()));
        }
        let lens: Vec<String> = schemas
            .iter()
            .map(|schema| match schema.domains.get(domain) {
                None => Ok("None".to_owned()),
                Some(keys) => u32::try_from(keys.len())
                    .map(|len| format!("Some({len})"))
                    .map_err(invalid),
            })
            .collect::<Result<_>>()?;
        writeln!(self.up, "[{}],", ups.join(", ")).map_err(invalid)?;
        writeln!(self.down, "[{}],", downs.join(", ")).map_err(invalid)?;
        writeln!(self.to_native, "[{}],", stars_to.join(", ")).map_err(invalid)?;
        writeln!(self.from_native, "[{}],", stars_from.join(", ")).map_err(invalid)?;
        writeln!(self.sizes, "[{}],", lens.join(", ")).map_err(invalid)
    }
}

pub(crate) fn packet_ids(schemas: &[Schema], side: &str) -> Result<String> {
    let mut out = String::from(
        "use mcrs_minecraft_protocol::table::PacketNames;\nuse mcrs_minecraft_protocol::{ConnectionState, PacketSide};\n",
    );
    for schema in schemas {
        writeln!(out, "pub mod v{} {{", schema.protocol).map_err(invalid)?;
        for table in PACKET_TABLES.iter().filter(|table| table.ends_with(side)) {
            let Some(names) = schema.domains.get(&format!("packets:{table}")) else {
                continue;
            };
            writeln!(out, "pub mod {} {{", table.replace('/', "_")).map_err(invalid)?;
            for (id, name) in names.iter().enumerate() {
                let name = name.strip_prefix("minecraft:").unwrap_or(name);
                writeln!(
                    out,
                    "pub const {}: i32 = {id};",
                    name.to_uppercase().replace('/', "_")
                )
                .map_err(invalid)?;
            }
            writeln!(out, "}}").map_err(invalid)?;
        }
        writeln!(out, "}}").map_err(invalid)?;
    }
    for schema in schemas {
        writeln!(
            out,
            "pub static PACKET_NAMES_{}: &[PacketNames] = &[",
            schema.protocol
        )
        .map_err(invalid)?;
        for table in PACKET_TABLES.iter().filter(|table| table.ends_with(side)) {
            let Some(names) = schema.domains.get(&format!("packets:{table}")) else {
                continue;
            };
            let names = names
                .iter()
                .map(|name| format!("{:?}", name.strip_prefix("minecraft:").unwrap_or(name)))
                .collect::<Vec<_>>()
                .join(", ");
            let (state, table_side) = table_variants(table)?;
            writeln!(
                out,
                "PacketNames {{ state: ConnectionState::{state}, side: PacketSide::{table_side}, names: &[{names}] }},"
            )
            .map_err(invalid)?;
        }
        writeln!(out, "];").map_err(invalid)?;
    }
    Ok(out)
}

fn table_variants(table: &str) -> Result<(&'static str, &'static str)> {
    let (state, side) = table
        .split_once('/')
        .ok_or_else(|| invalid(format!("{table}: a packet table is state/side")))?;
    let state = match state {
        "handshake" => "Handshaking",
        "status" => "Status",
        "login" => "Login",
        "configuration" => "Configuration",
        "play" => "Game",
        _ => return Err(invalid(format!("{table}: unknown connection state"))),
    };
    let side = match side {
        "clientbound" => "Clientbound",
        "serverbound" => "Serverbound",
        _ => return Err(invalid(format!("{table}: unknown packet side"))),
    };
    Ok((state, side))
}

const GATED_TABLES: [(&str, &str, &str); 4] = [
    (
        "configuration",
        "clientbound-down",
        "configuration/clientbound",
    ),
    (
        "configuration",
        "serverbound-up",
        "configuration/serverbound",
    ),
    ("play", "clientbound-down", "play/clientbound"),
    ("play", "serverbound-up", "play/serverbound"),
];

pub(crate) fn check_hop_complete(translation: &Path, older: &Schema, newer: &Schema) -> Result<()> {
    let path = translation.join(format!(
        "manifest/hops/{}-{}.json",
        older.protocol, newer.protocol
    ));
    if !path.exists() {
        return Err(invalid(format!(
            "{}: the hop has no manifest",
            path.display()
        )));
    }
    let hop: HopFile = read_json(&path)?;
    if hop.older != older.protocol || hop.newer != newer.protocol {
        return Err(invalid(format!(
            "{}: the hop names other protocols",
            path.display()
        )));
    }
    let done = |row: &PacketRow| {
        row.class != "unclassified"
            && matches!(row.status.as_str(), "implemented" | "tested" | "n/a")
    };
    for (state, direction, table) in GATED_TABLES {
        let key = format!("packets:{table}");
        let rows: Vec<&PacketRow> = hop
            .packets
            .iter()
            .filter(|row| row.state == state && row.direction == direction)
            .collect();
        let newer_names = newer
            .domains
            .get(&key)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let older_names = older
            .domains
            .get(&key)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let covered = newer_names.iter().all(|name| {
            rows.iter()
                .any(|row| row.packet.as_deref() == Some(name.as_str()) && done(row))
        }) && older_names.iter().all(|name| {
            rows.iter()
                .any(|row| row.older.as_deref() == Some(name.as_str()) && done(row))
                || newer_names.contains(name)
        });
        if !covered {
            return Err(invalid(format!(
                "{}: the hop has a {table} packet with no rule",
                path.display()
            )));
        }
    }
    if hop.packets.iter().all(done) {
        Ok(())
    } else {
        Err(invalid(format!(
            "{}: the hop has a packet with no rule",
            path.display()
        )))
    }
}

pub(crate) fn attach_substitutes(translation: &Path, schemas: &mut [Schema]) -> Result<()> {
    for newer in 1..schemas.len() {
        let older = newer.saturating_sub(1);
        let (mut substitutes, renames) = match (schemas.get(older), schemas.get(newer)) {
            (Some(old), Some(new)) => {
                let pair = format!("{}-{}.json", old.protocol, new.protocol);
                (
                    read_substitutes(
                        &translation.join(format!("manifest/substitutes/{pair}")),
                        old,
                        new,
                    )?,
                    read_renames(
                        &translation.join(format!("manifest/renames/{pair}")),
                        old,
                        new,
                    )?,
                )
            }
            _ => continue,
        };
        if !renames.is_empty() {
            let rows = substitutes.get_or_insert_with(Substitutes::new);
            for (registry, pairs) in &renames {
                let registry_rows = rows.entry(registry.clone()).or_default();
                for (newer_key, older_key) in pairs {
                    let row = Substitute {
                        to: older_key.clone(),
                        ..Substitute::default()
                    };
                    if registry_rows.insert(newer_key.clone(), row).is_some() {
                        return Err(invalid(format!(
                            "{registry}: {newer_key} is a rename and a substitute"
                        )));
                    }
                }
            }
        }
        if let Some(old) = schemas.get_mut(older) {
            old.substitutes = substitutes;
            old.renames = renames
                .into_iter()
                .map(|(registry, pairs)| {
                    let inverse = pairs.into_iter().map(|(newer, older)| (older, newer));
                    (registry, inverse.collect())
                })
                .collect();
        }
    }
    Ok(())
}

fn read_renames(path: &Path, older: &Schema, newer: &Schema) -> Result<Renames> {
    if !path.exists() {
        return Ok(Renames::new());
    }
    let file: Renames = read_json(path)?;
    for (registry, pairs) in &file {
        let (Some(old), Some(new)) = (older.domains.get(registry), newer.domains.get(registry))
        else {
            return Err(invalid(format!(
                "{}: {registry} is not a registry of both protocols",
                path.display()
            )));
        };
        for (newer_key, older_key) in pairs {
            if !new.contains(newer_key) || old.contains(newer_key) {
                return Err(invalid(format!(
                    "{}: {newer_key} is not a source-only key of {registry}",
                    path.display()
                )));
            }
            if !old.contains(older_key) || new.contains(older_key) {
                return Err(invalid(format!(
                    "{}: {older_key} is not a key of {registry} that only protocol {} has",
                    path.display(),
                    older.protocol
                )));
            }
        }
    }
    Ok(file)
}

pub(crate) fn empty_sounds(schemas: &[Schema]) -> String {
    key_ids(
        schemas,
        "minecraft:sound_event",
        "minecraft:intentionally_empty",
    )
}

pub(crate) fn falling_blocks(schemas: &[Schema]) -> String {
    key_ids(schemas, "minecraft:entity_type", "minecraft:falling_block")
}

fn key_ids(schemas: &[Schema], domain: &str, key: &str) -> String {
    let ids: Vec<String> = schemas
        .iter()
        .map(|schema| {
            schema
                .domains
                .get(domain)
                .and_then(|names| names.iter().position(|name| name == key))
                .map_or_else(|| "None".to_owned(), |id| format!("Some({id})"))
        })
        .collect();
    ids.join(", ")
}

pub(crate) const BLOCK: &str = "minecraft:block";
pub(crate) const ITEM: &str = "minecraft:item";
const SOUND_EVENT: &str = "minecraft:sound_event";
const FLUID: &str = "minecraft:fluid";
const KEY_MAPPED_REGISTRIES: [&str; 8] = [
    "minecraft:block",
    "minecraft:item",
    "minecraft:entity_type",
    "minecraft:sound_event",
    "minecraft:particle_type",
    "minecraft:mob_effect",
    "minecraft:potion",
    "minecraft:map_decoration_type",
];

pub(crate) fn source_only_sounds(schemas: &[Schema]) -> Result<String> {
    let mut rows = String::new();
    let mut len = 0usize;
    for from in 1..schemas.len() {
        let keys = schemas
            .get(from)
            .and_then(|schema| schema.domains.get(SOUND_EVENT));
        let Some(keys) = keys else {
            continue;
        };
        let Some(table) = chain(schemas, SOUND_EVENT, from, from.saturating_sub(1))? else {
            continue;
        };
        for (id, _) in table.iter().enumerate().filter(|(_, entry)| **entry == 0) {
            let key = keys
                .get(id)
                .ok_or_else(|| invalid(format!("{SOUND_EVENT}: {id} has no key")))?;
            writeln!(
                rows,
                "SourceOnlySound {{ from: {from}, id: {id}, key: {key:?} }},"
            )
            .map_err(invalid)?;
            len = len.saturating_add(1);
        }
    }
    Ok(format!(
        "pub(crate) struct SourceOnlySound {{ pub(crate) from: usize, pub(crate) id: u32, pub(crate) key: &'static str }}\n\
         pub(crate) static SOURCE_ONLY_SOUNDS: [SourceOnlySound; {len}] = [\n{rows}];\n"
    ))
}

pub(crate) fn older_only_sounds(schemas: &[Schema]) -> Result<String> {
    let mut rows = String::new();
    let mut len = 0usize;
    for from in 0..schemas.len().saturating_sub(1) {
        let keys = schemas
            .get(from)
            .and_then(|schema| schema.domains.get(SOUND_EVENT));
        let Some(keys) = keys else {
            continue;
        };
        let Some(table) = chain(schemas, SOUND_EVENT, from, from.saturating_add(1))? else {
            continue;
        };
        for (id, _) in table.iter().enumerate().filter(|(_, entry)| **entry == 0) {
            let key = keys
                .get(id)
                .ok_or_else(|| invalid(format!("{SOUND_EVENT}: {id} has no key")))?;
            writeln!(
                rows,
                "SourceOnlySound {{ from: {from}, id: {id}, key: {key:?} }},"
            )
            .map_err(invalid)?;
            len = len.saturating_add(1);
        }
    }
    Ok(format!(
        "pub(crate) static OLDER_ONLY_SOUNDS: [SourceOnlySound; {len}] = [\n{rows}];\n"
    ))
}

pub(crate) fn key_substitutes(older: &Schema) -> Result<String> {
    let mut targets: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    let tables = older
        .substitutes
        .iter()
        .flatten()
        .filter(|(registry, _)| KEY_MAPPED_REGISTRIES.contains(&registry.as_str()));
    for (registry, rows) in tables {
        for (key, target) in rows {
            targets.insert((key, registry), &target.to);
        }
    }
    let mut rows = String::new();
    for ((key, registry), target) in &targets {
        writeln!(
            rows,
            "KeySubstitute {{ key: {key:?}, registry: {registry:?}, substitute: {target:?} }},"
        )
        .map_err(invalid)?;
    }
    Ok(format!(
        "use mcrs_minecraft_protocol_translation_rules::KeySubstitute;\n\
         pub(crate) static KEY_SUBSTITUTES: [KeySubstitute; {}] = [\n{rows}];\n",
        targets.len()
    ))
}

pub(crate) fn key_renames(older: &Schema) -> Result<String> {
    let mut rows = String::new();
    let mut len = 0usize;
    for (registry, pairs) in &older.renames {
        for (key, target) in pairs {
            writeln!(
                rows,
                "KeySubstitute {{ key: {key:?}, registry: {registry:?}, substitute: {target:?} }},"
            )
            .map_err(invalid)?;
            len = len.saturating_add(1);
        }
    }
    if len == 0 {
        return Ok(String::new());
    }
    Ok(format!(
        "pub(crate) static KEY_RENAMES: [KeySubstitute; {len}] = [\n{rows}];\n"
    ))
}

pub(crate) fn block_rules(older: &Schema, newer: &Schema) -> Result<String> {
    let overrides = older
        .substitutes
        .as_ref()
        .and_then(|substitutes| substitutes.get(BLOCK));
    let rows: HashMap<&str, &BlockRow> = older
        .blocks
        .iter()
        .map(|block| (block.name.as_str(), block))
        .collect();
    let mut rules: BTreeMap<&str, String> = BTreeMap::new();
    for block in &newer.blocks {
        let rule = overrides.and_then(|overrides| overrides.get(&block.name));
        let name = rule.map_or(&block.name, |rule| &rule.to);
        let Some(target) = rows.get(name.as_str()) else {
            continue;
        };
        let dropped: Vec<&str> = block
            .properties
            .iter()
            .filter(|property| {
                !target
                    .properties
                    .iter()
                    .any(|other| other.name == property.name)
            })
            .map(|property| property.name.as_str())
            .collect();
        let fixed: Vec<String> = rule
            .into_iter()
            .flat_map(|rule| &rule.fixed)
            .map(|(property, value)| {
                format!("FixedProperty {{ property: {property:?}, value: {value:?} }}")
            })
            .collect();
        let mut mapped = Vec::new();
        for (rule, property, values) in rule.into_iter().flat_map(|rule| {
            rule.mapped
                .iter()
                .map(move |(property, values)| (rule, property, values))
        }) {
            let from = rule.source_property(property);
            let source = state_values(
                block,
                usize::try_from(block.default_offset).map_err(invalid)?,
            )?;
            let default = block
                .properties
                .iter()
                .position(|row| row.name == from)
                .and_then(|index| source.get(index))
                .ok_or_else(|| invalid(format!("{}: {property} has no default", block.name)))?;
            let pairs: Vec<String> = values
                .iter()
                .map(|(from, to)| format!("MappedValue {{ from: {from:?}, to: {to:?} }}"))
                .collect();
            mapped.push(format!(
                "MappedProperty {{ property: {property:?}, source: {from:?}, default: {default:?}, values: &[{}] }}",
                pairs.join(", ")
            ));
        }
        if dropped.is_empty() && fixed.is_empty() && mapped.is_empty() {
            continue;
        }
        rules.insert(
            block.name.as_str(),
            format!(
                "BlockRule {{ block: {:?}, dropped: &{dropped:?}, fixed: &[{}], mapped: &[{}] }},\n",
                block.name,
                fixed.join(", "),
                mapped.join(", ")
            ),
        );
    }
    let len = rules.len();
    let rules: String = rules.into_values().collect();
    let used: Vec<&str> = [
        "BlockRule",
        "FixedProperty",
        "MappedProperty",
        "MappedValue",
    ]
    .into_iter()
    .filter(|name| name == &"BlockRule" || rules.contains(&format!("{name} {{")))
    .collect();
    let used = used.join(", ");
    Ok(format!(
        "use mcrs_minecraft_protocol_translation_rules::{{{used}}};\n\
         pub(crate) static BLOCK_RULES: [BlockRule; {len}] = [\n{rules}];\n"
    ))
}

const BLOCK_ENTITY_TYPE: &str = "minecraft:block_entity_type";
const BED_ENTITY: &str = "minecraft:bed";
const BED_SUFFIX: &str = "_bed";

pub(crate) fn bed_states(older: &Schema, newer: &Schema) -> Result<String> {
    let has = |schema: &Schema| {
        schema
            .domains
            .get(BLOCK_ENTITY_TYPE)
            .is_some_and(|keys| keys.iter().any(|key| key == BED_ENTITY))
    };
    if !has(older) || has(newer) {
        return Ok(String::new());
    }
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for block in newer
        .blocks
        .iter()
        .filter(|block| block.name.ends_with(BED_SUFFIX))
    {
        let first = usize::try_from(block.first_state).map_err(invalid)?;
        let len = state_count(block)?;
        match ranges.last_mut() {
            Some((start, count)) if start.checked_add(*count) == Some(first) => {
                *count = count
                    .checked_add(len)
                    .ok_or_else(|| invalid("too many bed states"))?;
            }
            _ => ranges.push((first, len)),
        }
    }
    let rows: String = ranges
        .iter()
        .map(|(first, len)| format!("StateRange {{ first: {first}, len: {len} }},\n"))
        .collect();
    Ok(format!(
        "pub(crate) struct StateRange {{ pub(crate) first: u32, pub(crate) len: u32 }}\n\
         pub(crate) static BED_STATES: [StateRange; {}] = [\n{rows}];\n",
        ranges.len()
    ))
}

pub(crate) fn source_only_entity_blocks(older: &Schema, newer: &Schema) -> Result<String> {
    let keys = |schema: &Schema, domain: &str| -> Vec<String> {
        schema.domains.get(domain).cloned().unwrap_or_default()
    };
    let known: BTreeSet<String> = keys(older, BLOCK_ENTITY_TYPE).into_iter().collect();
    let blocks = keys(newer, BLOCK);
    let ids: BTreeSet<usize> = keys(newer, BLOCK_ENTITY_TYPE)
        .iter()
        .filter(|key| !known.contains(*key))
        .filter_map(|key| blocks.iter().position(|block| block == key))
        .collect();
    let ids: Vec<usize> = ids.into_iter().collect();
    Ok(format!(
        "pub static NEW_ENTITY_BLOCKS: [u32; {}] = {ids:?};\n",
        ids.len()
    ))
}

pub(crate) fn flowing_fluids(schemas: &[Schema]) -> Result<String> {
    let mut rows = String::new();
    let mut len = 0usize;
    for (schema, keys) in schemas
        .iter()
        .enumerate()
        .filter_map(|(index, schema)| Some((index, schema.domains.get(FLUID)?)))
    {
        let index = key_index(keys);
        for (flowing, key) in keys.iter().enumerate() {
            let Some((namespace, path)) = key.split_once(':') else {
                continue;
            };
            let Some(still) = path
                .strip_prefix("flowing_")
                .and_then(|still| index.get(format!("{namespace}:{still}").as_str()))
            else {
                continue;
            };
            writeln!(
                rows,
                "FlowingFluid {{ schema: {schema}, still: {still}, flowing: {flowing} }},"
            )
            .map_err(invalid)?;
            len = len.saturating_add(1);
        }
    }
    Ok(format!(
        "pub(crate) struct FlowingFluid {{ pub(crate) schema: usize, pub(crate) still: u32, pub(crate) flowing: u32 }}\n\
         pub(crate) static FLOWING_FLUIDS: [FlowingFluid; {len}] = [\n{rows}];\n"
    ))
}
#[cfg(test)]
mod tests {
    use super::*;

    fn block(name: &str, first_state: u32, properties: &[(&str, &[&str])]) -> BlockRow {
        BlockRow {
            name: name.to_owned(),
            first_state,
            default_offset: 0,
            properties: properties
                .iter()
                .map(|(name, values)| PropertyRow {
                    name: (*name).to_owned(),
                    values: values.iter().map(|value| (*value).to_owned()).collect(),
                })
                .collect(),
        }
    }

    const FACING: [&str; 4] = ["north", "south", "west", "east"];

    fn schema(protocol: i32, blocks: Vec<BlockRow>, items: &[&str]) -> Schema {
        let names = |blocks: &[BlockRow]| blocks.iter().map(|b| b.name.clone()).collect();
        let mut domains = BTreeMap::new();
        domains.insert(BLOCK.to_owned(), names(&blocks));
        domains.insert(
            ITEM.to_owned(),
            items.iter().map(|item| (*item).to_owned()).collect(),
        );
        Schema {
            protocol,
            releases: Vec::new(),
            domains,
            data_registries: None,
            blocks,
            substitutes: None,
            renames: Renames::new(),
        }
    }

    fn pair() -> (Schema, Schema) {
        let older = schema(
            777,
            vec![
                block("minecraft:snow", 0, &[("layers", &["1", "2", "3"])]),
                block(
                    "minecraft:cocoa",
                    3,
                    &[("age", &["0", "1", "2"]), ("facing", &FACING)],
                ),
            ],
            &["minecraft:stick"],
        );
        let newer = schema(
            778,
            vec![
                block("minecraft:snow", 0, &[("layers", &["1", "2", "3"])]),
                block(
                    "minecraft:cocoa",
                    3,
                    &[("age", &["0", "1", "2"]), ("facing", &FACING)],
                ),
                block(
                    "minecraft:bed",
                    15,
                    &[("facing", &FACING), ("part", &["head", "foot"])],
                ),
            ],
            &["minecraft:stick", "minecraft:bed_item"],
        );
        (older, newer)
    }

    const REVERSED: &str = r#"{"north":"south","south":"north","west":"east","east":"west"}"#;

    #[test]
    fn substitute_rows_are_validated_against_both_blocks() {
        let (older, newer) = pair();
        let cases = [
            (
                r#"{"minecraft:block":{"minecraft:bed":"minecraft:snow[layers=3]"}}"#,
                None,
            ),
            (
                &format!(
                    r#"{{"minecraft:block":{{"minecraft:bed":{{"to":"minecraft:cocoa","values":{{"facing":{REVERSED}}}}}}}}}"#
                ),
                None,
            ),
            (
                r#"{"minecraft:block":{"minecraft:bed":"minecraft:snow[depth=3]"}}"#,
                Some("depth is not a property"),
            ),
            (
                r#"{"minecraft:block":{"minecraft:bed":"minecraft:snow[layers=9]"}}"#,
                Some("9 is not a value"),
            ),
            (
                r#"{"minecraft:block":{"minecraft:bed":"minecraft:snow[layers]"}}"#,
                Some("not name=value"),
            ),
            (
                r#"{"minecraft:block":{"minecraft:bed":"minecraft:snow[layers=1,layers=2]"}}"#,
                Some("fixed twice"),
            ),
            (
                &format!(
                    r#"{{"minecraft:block":{{"minecraft:bed":{{"to":"minecraft:snow","values":{{"facing":{REVERSED}}}}}}}}}"#
                ),
                Some("not a property of both"),
            ),
            (
                r#"{"minecraft:block":{"minecraft:bed":{"to":"minecraft:cocoa","values":{"facing":{"north":"south"}}}}}"#,
                Some("does not cover"),
            ),
            (
                r#"{"minecraft:block":{"minecraft:bed":{"to":"minecraft:cocoa","values":{"facing":{"north":"up","south":"north","west":"east","east":"west"}}}}}"#,
                Some("up is not a value"),
            ),
            (
                r#"{"minecraft:block":{"minecraft:bed":{"to":"minecraft:cocoa[facing=north]","values":{"facing":{"north":"south","south":"north","west":"east","east":"west"}}}}}"#,
                Some("both fixed and mapped"),
            ),
            (
                r#"{"minecraft:item":{"minecraft:bed_item":"minecraft:stick[x=1]"}}"#,
                Some("only a block"),
            ),
            (
                r#"{"minecraft:item":{"minecraft:bed_item":{"to":"minecraft:stick","values":{}}}}"#,
                Some("only a block"),
            ),
        ];
        for (text, error) in cases {
            let file: SubstituteFile = serde_json::from_str(text).unwrap();
            let result = check_substitutes(Path::new("rows.json"), file, &older, &newer);
            match (result, error) {
                (Ok(_), None) => {}
                (Err(found), Some(part)) => {
                    assert!(found.to_string().contains(part), "{text}: {found}");
                }
                (result, _) => panic!("{text}: {:?}", result.map(|_| ())),
            }
        }
    }

    #[test]
    fn a_state_takes_fixed_then_mapped_then_same_name_then_default() {
        let (older, _) = pair();
        let source = block(
            "minecraft:shelf",
            40,
            &[("facing", &FACING), ("flag", &["true", "false"])],
        );
        let target = older.blocks.get(1).unwrap();
        let rule = |fixed: &[(&str, &str)], mapped: bool| Substitute {
            to: target.name.clone(),
            fixed: fixed
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            mapped: if mapped {
                BTreeMap::from([("facing".to_owned(), serde_json::from_str(REVERSED).unwrap())])
            } else {
                BTreeMap::new()
            },
            renamed: BTreeMap::new(),
        };
        let west_true = 4;
        let cases = [
            (None, 3 + 2),
            (Some(rule(&[], true)), 3 + 3),
            (Some(rule(&[("age", "2")], true)), 3 + 2 * 4 + 3),
            (Some(rule(&[("facing", "south")], false)), 3 + 1),
        ];
        for (rule, state) in cases {
            let found = substitute_state(&source, west_true, target, rule.as_ref()).unwrap();
            assert_eq!(found, state);
        }
    }
}
