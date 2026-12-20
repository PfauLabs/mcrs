use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use mcrs_minecraft_wire::Hex;
use serde::Deserialize;

use crate::error::UpdateError;

const PACKET_TABLES: [&str; 9] = [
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

const FINGERPRINTED: [&str; 3] = ["packets.json", "registries.json", "blocks.json"];

#[derive(Deserialize)]
struct VersionFile {
    protocol_version: i32,
}

#[derive(Deserialize)]
struct SchemaFile {
    protocol: i32,
    release: String,
    releases: Vec<String>,
    reports: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct BlocksFile {
    state_count: u32,
    blocks: Vec<BlockRow>,
}

#[derive(Deserialize)]
struct BlockRow {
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

struct Schema {
    protocol: i32,
    release: String,
    releases: Vec<String>,
    fingerprint: [[u8; 32]; 3],
    domains: BTreeMap<String, Vec<String>>,
    data_registries: Option<Vec<String>>,
    blocks: Vec<BlockRow>,
    substitutes: Option<Substitutes>,
    renames: Renames,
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
}

#[derive(Default)]
struct Substitute {
    to: String,
    fixed: BTreeMap<String, String>,
    mapped: BTreeMap<String, BTreeMap<String, String>>,
}

type Substitutes = BTreeMap<String, BTreeMap<String, Substitute>>;

type Renames = BTreeMap<String, BTreeMap<String, String>>;

struct Span {
    start: usize,
    len: usize,
}

type Result<T> = std::result::Result<T, UpdateError>;

fn invalid(what: impl std::fmt::Display) -> UpdateError {
    UpdateError::Invalid(what.to_string())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).map_err(|source| UpdateError::io(path, source))?;
    serde_json::from_slice(&bytes)
        .map_err(|source| UpdateError::json(path.display().to_string(), source))
}

fn digest(hex: &str) -> Result<[u8; 32]> {
    let mut out = [0u8; 32];
    let pairs = hex.as_bytes().as_chunks::<2>();
    if !pairs.1.is_empty() || pairs.0.len() != out.len() {
        return Err(invalid(format!("{hex} is not a SHA-256 digest")));
    }
    for (slot, pair) in out.iter_mut().zip(pairs.0) {
        let [high, low] = pair.map(Hex::digit);
        let (Some(high), Some(low)) = (high, low) else {
            return Err(invalid(format!("{hex} is not a SHA-256 digest")));
        };
        *slot = high << 4 | low;
    }
    Ok(out)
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

fn read_schema(dir: &Path) -> Result<Schema> {
    let schema: SchemaFile = read_json(&dir.join("schema.json"))?;
    let mut fingerprint = [[0u8; 32]; 3];
    for (slot, report) in fingerprint.iter_mut().zip(FINGERPRINTED) {
        let hex = schema
            .reports
            .get(report)
            .ok_or_else(|| invalid(format!("{}: no fingerprint of {report}", dir.display())))?;
        *slot = digest(hex)?;
    }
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
        release: schema.release,
        releases: schema.releases,
        fingerprint,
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

fn key_index(keys: &[String]) -> HashMap<&str, usize> {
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
            source.properties.iter().find(|row| row.name == *property),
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
            let (text, mapped, object) = match row {
                SubstituteRow::Plain(text) => (text, BTreeMap::new(), false),
                SubstituteRow::Mapped(row) => (row.to, row.values, true),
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
            let substitute = Substitute { to, fixed, mapped };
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
                let map = rule?.mapped.get(&property.name)?;
                map.get(same_name?).map(String::as_str)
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
struct Generated {
    blob: Vec<u8>,
    up: String,
    down: String,
    to_native: String,
    from_native: String,
    sizes: String,
}

impl Generated {
    fn domain(&mut self, schemas: &[Schema], native: usize, domain: &str) -> Result<()> {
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

fn packet_ids(schemas: &[Schema]) -> Result<String> {
    let mut out = String::new();
    for schema in schemas {
        writeln!(out, "pub mod v{} {{", schema.protocol).map_err(invalid)?;
        for table in PACKET_TABLES {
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
    Ok(out)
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

fn hop_complete(translation: &Path, older: &Schema, newer: &Schema) -> Result<bool> {
    let path = translation.join(format!(
        "manifest/hops/{}-{}.json",
        older.protocol, newer.protocol
    ));
    if !path.exists() {
        return Ok(false);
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
            return Ok(false);
        }
    }
    Ok(hop.packets.iter().all(done))
}

fn attach_substitutes(translation: &Path, schemas: &mut [Schema]) -> Result<()> {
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

fn empty_sounds(schemas: &[Schema]) -> String {
    let ids: Vec<String> = schemas
        .iter()
        .map(|schema| {
            schema
                .domains
                .get("minecraft:sound_event")
                .and_then(|names| {
                    names
                        .iter()
                        .position(|name| name == "minecraft:intentionally_empty")
                })
                .map_or_else(|| "None".to_owned(), |id| format!("Some({id})"))
        })
        .collect();
    ids.join(", ")
}

const BLOCK: &str = "minecraft:block";
const ITEM: &str = "minecraft:item";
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

fn source_only_sounds(schemas: &[Schema], native: usize) -> Result<String> {
    let keys = schemas
        .get(native)
        .and_then(|schema| schema.domains.get(SOUND_EVENT))
        .ok_or_else(|| invalid("the native schema has no sound events"))?;
    let mut rows = String::new();
    let mut len = 0usize;
    for schema in (0..schemas.len()).filter(|index| *index != native) {
        let Some(table) = chain(schemas, SOUND_EVENT, native, schema)? else {
            continue;
        };
        for (id, _) in table.iter().enumerate().filter(|(_, entry)| **entry == 0) {
            let key = keys
                .get(id)
                .ok_or_else(|| invalid(format!("{SOUND_EVENT}: {id} has no key")))?;
            writeln!(
                rows,
                "SourceOnlySound {{ schema: {schema}, id: {id}, key: {key:?} }},"
            )
            .map_err(invalid)?;
            len = len.saturating_add(1);
        }
    }
    Ok(format!(
        "pub(crate) struct SourceOnlySound {{ pub(crate) schema: usize, pub(crate) id: u32, pub(crate) key: &'static str }}\n\
         pub(crate) static SOURCE_ONLY_SOUNDS: [SourceOnlySound; {len}] = [\n{rows}];\n"
    ))
}

fn key_substitutes(older: &Schema) -> Result<String> {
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

fn key_renames(older: &Schema) -> Result<String> {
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

fn pair_sounds(older: &Schema, newer: &Schema) -> Result<String> {
    let (Some(old), Some(new)) = (
        older.domains.get(SOUND_EVENT),
        newer.domains.get(SOUND_EVENT),
    ) else {
        return Err(invalid("a schema of the pair has no sound events"));
    };
    let substituted = older
        .substitutes
        .as_ref()
        .and_then(|substitutes| substitutes.get(SOUND_EVENT));
    let mut keys: Vec<&str> = new
        .iter()
        .filter(|key| {
            !old.contains(key) && !substituted.is_some_and(|rows| rows.contains_key(*key))
        })
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    Ok(format!(
        "pub(crate) static SOURCE_ONLY_SOUNDS: [&str; {}] = {keys:?};\n",
        keys.len()
    ))
}

fn block_rules(older: &Schema, newer: &Schema) -> Result<String> {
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
        for (property, values) in rule.into_iter().flat_map(|rule| &rule.mapped) {
            let source = state_values(
                block,
                usize::try_from(block.default_offset).map_err(invalid)?,
            )?;
            let default = block
                .properties
                .iter()
                .position(|row| row.name == *property)
                .and_then(|index| source.get(index))
                .ok_or_else(|| invalid(format!("{}: {property} has no default", block.name)))?;
            let pairs: Vec<String> = values
                .iter()
                .map(|(from, to)| format!("MappedValue {{ from: {from:?}, to: {to:?} }}"))
                .collect();
            mapped.push(format!(
                "MappedProperty {{ property: {property:?}, default: {default:?}, values: &[{}] }}",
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

fn bed_states(older: &Schema, newer: &Schema) -> Result<String> {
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

fn source_only_entity_blocks(older: &Schema, newer: &Schema) -> Result<String> {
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
    if ids.is_empty() {
        return Ok(String::new());
    }
    let ids: Vec<usize> = ids.into_iter().collect();
    Ok(format!(
        "pub(crate) static SOURCE_ONLY_ENTITY_BLOCKS: [u32; {}] = {ids:?};\n",
        ids.len()
    ))
}

fn flowing_fluids(schemas: &[Schema]) -> Result<String> {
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

fn rustfmt_io(source: io::Error) -> UpdateError {
    UpdateError::io("rustfmt", source)
}

const GENERATED_HEADER: &str = "// @generated by mcrs_minecraft_update; do not edit.\n";

fn rustfmt(source: &str) -> Result<Vec<u8>> {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(rustfmt_io)?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| invalid("rustfmt has no standard input"))?;
    stdin
        .write_all(GENERATED_HEADER.as_bytes())
        .and_then(|()| stdin.write_all(source.as_bytes()))
        .map_err(rustfmt_io)?;
    drop(stdin);
    let formatted = child.wait_with_output().map_err(rustfmt_io)?;
    if !formatted.status.success() {
        return Err(invalid(format!("rustfmt failed: {}", formatted.status)));
    }
    Ok(formatted.stdout)
}

pub struct Output {
    pub path: String,
    pub bytes: Vec<u8>,
}

pub const TABLES: &str =
    "crates/data/protocol/mcrs_minecraft_protocol_translation_core/generated/tables.rs";
pub const PACKET_IDS: &str =
    "crates/data/protocol/mcrs_minecraft_protocol_translation_core/generated/packet_ids.rs";
pub const REGISTRY_IDS: &str =
    "crates/data/protocol/mcrs_minecraft_protocol_translation_core/generated/registry_ids.rs";
const HOP_CRATES: &str = "crates/data/protocol";
pub const ENDPOINT_RELEASES: &str =
    "crates/wire/mcrs_minecraft_protocol/generated/endpoint_releases.rs";
pub const REMAP_BIN: &str = "assets/mcrs/protocol_translation/remap.bin";
const REMAP_BIN_FROM_GENERATED: &str = "../../../../../assets/mcrs/protocol_translation/remap.bin";

const ID_REGISTRIES: [&str; 20] = [
    "minecraft:command_argument_type",
    "minecraft:attribute",
    "minecraft:block_entity_type",
    "minecraft:consume_effect_type",
    "minecraft:data_component_predicate_type",
    "minecraft:data_component_type",
    "minecraft:custom_stat",
    "minecraft:debug_subscription",
    "minecraft:entity_type",
    "minecraft:entity_sub_predicate_type",
    "minecraft:particle_type",
    "minecraft:decorated_pot_pattern",
    "minecraft:worldgen/carver",
    "minecraft:worldgen/carver_type",
    "minecraft:worldgen/feature",
    "minecraft:worldgen/feature_type",
    "minecraft:worldgen/material_condition",
    "minecraft:worldgen/material_condition_type",
    "minecraft:worldgen/material_rule",
    "minecraft:worldgen/material_rule_type",
];

struct NameTableRow {
    registry: &'static str,
    variant: &'static str,
}

const fn name_table(registry: &'static str, variant: &'static str) -> NameTableRow {
    NameTableRow { registry, variant }
}

const NAME_TABLES: [NameTableRow; 7] = [
    name_table("minecraft:attribute", "Attribute"),
    name_table("minecraft:block_entity_type", "BlockEntityType"),
    name_table("minecraft:consume_effect_type", "ConsumeEffectType"),
    name_table(
        "minecraft:data_component_predicate_type",
        "DataComponentPredicateType",
    ),
    name_table("minecraft:data_component_type", "DataComponentType"),
    name_table("minecraft:decorated_pot_pattern", "DecoratedPotPattern"),
    name_table("minecraft:entity_type", "EntityType"),
];

fn module_name(registry: &str) -> String {
    registry
        .split_once(':')
        .map_or(registry, |(_, path)| path)
        .replace('/', "_")
}

const NAMED_ITEMS: [&str; 1] = ["minecraft:brick"];

fn constant_name(key: &str) -> String {
    let path = key.split_once(':').map_or(key, |(_, path)| path);
    path.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn registry_ids(schemas: &[Schema]) -> Result<String> {
    let mut out = String::new();
    for schema in schemas {
        writeln!(out, "pub mod v{} {{", schema.protocol).map_err(invalid)?;
        for registry in ID_REGISTRIES {
            let Some(keys) = schema.domains.get(registry) else {
                continue;
            };
            let module = module_name(registry);
            let kind = if registry == DATA_COMPONENT_TYPE {
                "u16"
            } else {
                "u32"
            };
            let mut names = BTreeSet::new();
            writeln!(out, "pub mod {module} {{").map_err(invalid)?;
            for (id, key) in keys.iter().enumerate() {
                let name = constant_name(key);
                if name.starts_with(|c: char| c.is_ascii_digit()) || !names.insert(name.clone()) {
                    return Err(invalid(format!(
                        "{key}: the constant name {name} is not unique"
                    )));
                }
                writeln!(out, "pub const {name}: {kind} = {id};").map_err(invalid)?;
            }
            writeln!(out, "pub const KEYS: [&str; {}] = {keys:?};", keys.len()).map_err(invalid)?;
            writeln!(out, "}}").map_err(invalid)?;
        }
        writeln!(out, "pub mod item {{").map_err(invalid)?;
        for key in NAMED_ITEMS {
            let id = registry_id(schema, "minecraft:item", key)?;
            writeln!(out, "pub const {}: u32 = {id};", constant_name(key)).map_err(invalid)?;
        }
        writeln!(out, "}}").map_err(invalid)?;
        writeln!(
            out,
            "pub fn keys(table: {NAME_TABLE}) -> Option<&'static [&'static str]> {{\nmatch table {{"
        )
        .map_err(invalid)?;
        for row in &NAME_TABLES {
            if schema.domains.contains_key(row.registry) {
                let module = module_name(row.registry);
                let variant = row.variant;
                writeln!(out, "{NAME_TABLE}::{variant} => Some(&{module}::KEYS),")
                    .map_err(invalid)?;
            }
        }
        writeln!(out, "_ => None,\n}}\n}}\n}}").map_err(invalid)?;
    }
    Ok(out)
}

const NAME_TABLE: &str = "mcrs_minecraft_item_shape::NameTable";

const LAYOUT_CRATE: &str = "crates/data/protocol/mcrs_minecraft_protocol_layout";
const PARTICLE_TYPE: &str = "minecraft:particle_type";
const COMMAND_ARGUMENT_TYPE: &str = "minecraft:command_argument_type";
const FIRST_PARTICLE_TABLE: i32 = 773;
const COMMAND_ARGUMENT_TABLE: i32 = 778;

struct ParticleRow {
    name: &'static str,
    options: &'static str,
    since: i32,
}

const fn particle(name: &'static str, options: &'static str, since: i32) -> ParticleRow {
    ParticleRow {
        name,
        options,
        since,
    }
}

const PARTICLE_OPTIONS: [ParticleRow; 24] = [
    particle("minecraft:block", "BlockState", 773),
    particle("minecraft:block_marker", "BlockState", 773),
    particle("minecraft:dragon_breath", "Fixed(4)", 773),
    particle("minecraft:dust", "Fixed(8)", 773),
    particle("minecraft:dust_color_transition", "Fixed(12)", 773),
    particle("minecraft:effect", "Fixed(8)", 773),
    particle("minecraft:entity_effect", "Fixed(4)", 773),
    particle("minecraft:falling_dust", "BlockState", 773),
    particle("minecraft:tinted_leaves", "Fixed(4)", 773),
    particle("minecraft:sculk_charge", "Fixed(4)", 773),
    particle("minecraft:flash", "Fixed(4)", 773),
    particle("minecraft:instant_effect", "Fixed(8)", 773),
    particle("minecraft:item", "Stack", 773),
    particle("minecraft:vibration", "Vibration", 773),
    particle("minecraft:trail", "Trail", 773),
    particle("minecraft:shriek", "VarInt", 773),
    particle("minecraft:dust_pillar", "BlockState", 773),
    particle("minecraft:block_crumble", "BlockState", 773),
    particle("minecraft:geyser", "Fixed(4)", 776),
    particle("minecraft:geyser_base", "Fixed(8)", 776),
    particle("minecraft:geyser_poof", "Fixed(8)", 776),
    particle("minecraft:geyser_plume", "Fixed(4)", 776),
    particle("minecraft:current_down", "Fixed(4)", 778),
    particle("minecraft:bubble_column_up", "Fixed(4)", 778),
];

struct ArgumentRow {
    name: &'static str,
    form: &'static str,
}

const fn argument(name: &'static str, form: &'static str) -> ArgumentRow {
    ArgumentRow { name, form }
}

const COMMAND_ARGUMENT_FORMS: [ArgumentRow; 19] = [
    argument("minecraft:context_float_provider", "VarInt"),
    argument("minecraft:context_int_provider", "VarInt"),
    argument("minecraft:double", "Range(8)"),
    argument("minecraft:entity", "Flags"),
    argument("minecraft:float", "Range(4)"),
    argument("minecraft:integer", "Range(4)"),
    argument("minecraft:long", "Range(8)"),
    argument("minecraft:loot_modifier", "VarInt"),
    argument("minecraft:loot_predicate", "VarInt"),
    argument("minecraft:loot_table", "VarInt"),
    argument("minecraft:pattern", "Pattern"),
    argument("minecraft:resource", "Registry"),
    argument("minecraft:resource_or_tag", "Registry"),
    argument("minecraft:resource_selector", "Registry"),
    argument("minecraft:score_holder", "Bool"),
    argument("minecraft:slot_source", "VarInt"),
    argument("minecraft:time", "Range(4)"),
    argument("minecraft:vec2", "Bool"),
    argument("minecraft:vec3", "Bool"),
];

fn registry_id(schema: &Schema, registry: &str, key: &str) -> Result<usize> {
    schema
        .domains
        .get(registry)
        .and_then(|keys| keys.iter().position(|name| name == key))
        .ok_or_else(|| invalid(format!("{key}: not in {registry} of {}", schema.protocol)))
}

fn particle_tables(schemas: &[Schema]) -> Result<String> {
    let mut out = String::new();
    let mut previous: Option<(i32, String)> = None;
    for schema in schemas
        .iter()
        .filter(|schema| schema.protocol >= FIRST_PARTICLE_TABLE)
    {
        let mut rows = Vec::new();
        for row in PARTICLE_OPTIONS
            .iter()
            .filter(|row| row.since <= schema.protocol)
        {
            rows.push((registry_id(schema, PARTICLE_TYPE, row.name)?, row.options));
        }
        rows.sort_unstable();
        let mut body = String::new();
        for (id, options) in rows {
            writeln!(
                body,
                "ParticleForm {{ id: {id}, options: ParticleOptions::{options} }},"
            )
            .map_err(invalid)?;
        }
        let protocol = schema.protocol;
        let same = previous
            .as_ref()
            .filter(|(_, rows)| *rows == body)
            .map(|(older, _)| *older);
        let table = match same {
            Some(older) => format!("PARTICLES_{older}"),
            None => format!("ParticleTable::new(&[\n{body}])"),
        };
        writeln!(
            out,
            "pub const PARTICLES_{protocol}: ParticleTable = {table};"
        )
        .map_err(invalid)?;
        if same.is_none() {
            previous = Some((protocol, body));
        }
    }
    Ok(out)
}

fn command_arguments(schemas: &[Schema]) -> Result<String> {
    let schema = schemas
        .iter()
        .find(|schema| schema.protocol == COMMAND_ARGUMENT_TABLE)
        .ok_or_else(|| invalid(format!("no schema of {COMMAND_ARGUMENT_TABLE}")))?;
    let count = registry_keys(schema, COMMAND_ARGUMENT_TYPE)?.len();
    let mut rows = Vec::new();
    for row in &COMMAND_ARGUMENT_FORMS {
        rows.push((
            registry_id(schema, COMMAND_ARGUMENT_TYPE, row.name)?,
            row.form,
        ));
    }
    rows.sort_unstable();
    let mut out = format!(
        "pub const COMMAND_ARGUMENTS_{COMMAND_ARGUMENT_TABLE}: ArgumentTable = ArgumentTable::new(\n{count},\n&[\n"
    );
    for (id, form) in rows {
        writeln!(
            out,
            "ArgumentRow {{ id: {id}, form: ArgumentForm::{form} }},"
        )
        .map_err(invalid)?;
    }
    out.push_str("],\n);\n");
    Ok(out)
}

const DATA_COMPONENT_TYPE: &str = "minecraft:data_component_type";
const ENVIRONMENT_ATTRIBUTE: &str = "minecraft:environment_attribute";
const POT_DECORATIONS: &str = "minecraft:pot_decorations";
const ENTITY_DATA: &str = "minecraft:entity_data";
const ENTITY_TYPE: &str = "minecraft:entity_type";
const POT_SIDES: [&str; 4] = ["back", "left", "right", "front"];
const BRICK: &str = "minecraft:brick";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DefaultRules {
    renamed: BTreeMap<String, String>,
    ignored: BTreeSet<String>,
    var_int: BTreeSet<String>,
    #[serde(default)]
    substitutes_only: bool,
    #[serde(default)]
    holder: BTreeMap<String, String>,
}

const DEFAULT_MASK_BITS: usize = 128;
const STACK_CRATE: &str = "mcrs_minecraft_protocol_translation_stack";
const IDS_PATH: &str = "mcrs_minecraft_protocol_translation_core::ids";

type ItemDefaults = BTreeMap<String, BTreeMap<String, serde_json::Value>>;

fn older_item<'a>(
    older: &'a Schema,
    index: &HashMap<&str, usize>,
    key: &'a str,
) -> Option<&'a str> {
    if index.contains_key(key) {
        return Some(key);
    }
    let substitutes = older.substitutes.as_ref()?;
    [ITEM, BLOCK]
        .iter()
        .find_map(|registry| substitutes.get(*registry)?.get(key))
        .map(|row| row.to.as_str())
}

fn mapped_default(
    older: &Schema,
    index: &HashMap<&str, usize>,
    component: &str,
    value: &serde_json::Value,
) -> serde_json::Value {
    let serde_json::Value::Object(sides) = value else {
        return value.clone();
    };
    if component == ENTITY_DATA {
        let mut mapped = sides.clone();
        let entity = sides.get("id").and_then(serde_json::Value::as_str);
        let substitute = entity.and_then(|key| {
            older
                .substitutes
                .as_ref()?
                .get(ENTITY_TYPE)?
                .get(key)
                .map(|row| row.to.clone())
        });
        if let Some(substitute) = substitute {
            mapped.insert("id".to_owned(), serde_json::Value::String(substitute));
        }
        return serde_json::Value::Object(mapped);
    }
    if component != POT_DECORATIONS {
        return value.clone();
    }
    POT_SIDES
        .iter()
        .map(|side| {
            let key = sides
                .get(*side)
                .and_then(|stack| stack.get("id"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or(BRICK);
            serde_json::Value::String(older_item(older, index, key).unwrap_or(key).to_owned())
        })
        .collect()
}

fn registry_keys<'a>(schema: &'a Schema, registry: &str) -> Result<&'a Vec<String>> {
    schema
        .domains
        .get(registry)
        .ok_or_else(|| invalid(format!("{}: no {registry}", schema.protocol)))
}

fn default_patches(translation: &Path, older: &Schema, newer: &Schema) -> Result<String> {
    let rules_path = translation.join(format!(
        "manifest/defaults/{}-{}.json",
        older.protocol, newer.protocol
    ));
    if !rules_path.exists() {
        return Ok(String::new());
    }
    let rules: DefaultRules = read_json(&rules_path)?;
    let read = |schema: &Schema| -> Result<ItemDefaults> {
        read_json(&translation.join(format!("{}/item_defaults.json", schema.protocol)))
    };
    let (old_defaults, new_defaults) = (read(older)?, read(newer)?);
    let (old_items, new_items) = (registry_keys(older, ITEM)?, registry_keys(newer, ITEM)?);
    let (old_types, new_types) = (
        registry_keys(older, DATA_COMPONENT_TYPE)?,
        registry_keys(newer, DATA_COMPONENT_TYPE)?,
    );
    let item_index = key_index(old_items);
    let new_type_index = key_index(new_types);
    let mut compared: Vec<(usize, &str, &str)> = Vec::new();
    for (id, old) in old_types.iter().enumerate() {
        let new = rules
            .renamed
            .iter()
            .find(|(_, renamed)| *renamed == old)
            .map_or(old.as_str(), |(new, _)| new.as_str());
        if new_type_index.contains_key(new)
            && !rules.ignored.contains(new)
            && !rules.ignored.contains(old)
        {
            if id >= DEFAULT_MASK_BITS {
                return Err(invalid(format!("{old}: the id is out of the default mask")));
            }
            compared.push((id, new, old));
        }
    }
    let mut rows = String::new();
    let mut len = 0usize;
    for (item, key) in new_items.iter().enumerate() {
        if rules.substitutes_only && item_index.contains_key(key.as_str()) {
            continue;
        }
        let target = older_item(older, &item_index, key)
            .ok_or_else(|| invalid(format!("{key}: no item of {} for it", older.protocol)))?;
        let (Some(new), Some(old)) = (new_defaults.get(key), old_defaults.get(target)) else {
            return Err(invalid(format!("{key}: no default components")));
        };
        for &(component, new_type, old_type) in &compared {
            let mapped = new
                .get(new_type)
                .map(|value| mapped_default(older, &item_index, new_type, value));
            let current = old.get(old_type);
            if mapped.as_ref() == current {
                continue;
            }
            let holder = rules.holder.get(old_type).map_or("", String::as_str);
            let value = match mapped {
                None => "DefaultValue::Remove".to_owned(),
                Some(serde_json::Value::Number(number)) if rules.var_int.contains(old_type) => {
                    let value = number
                        .as_u64()
                        .and_then(|value| u32::try_from(value).ok())
                        .ok_or_else(|| invalid(format!("{key}: {old_type} is not a VarInt")))?;
                    format!("DefaultValue::VarInt({value})")
                }
                Some(serde_json::Value::String(entry)) if !holder.is_empty() => {
                    format!("DefaultValue::Holder {{ registry: {holder:?}, key: {entry:?} }}")
                }
                Some(_) => {
                    return Err(invalid(format!(
                        "{key}: the default of {old_type} has no wire encoding"
                    )));
                }
            };
            writeln!(
                rows,
                "DefaultPatch {{ item: {item}, component: {component}, value: {value} }},"
            )
            .map_err(invalid)?;
            len = len.saturating_add(1);
        }
    }
    Ok(format!(
        "use {STACK_CRATE}::{{DefaultPatch, DefaultValue}};\n\
         pub(crate) static DEFAULT_PATCHES: [DefaultPatch; {len}] = [\n{rows}];\n"
    ))
}

fn hover_defaults(translation: &Path, older: &Schema, newer: &Schema) -> Result<String> {
    let defaults: ItemDefaults =
        read_json(&translation.join(format!("{}/item_defaults.json", newer.protocol)))?;
    let items = registry_keys(newer, ITEM)?;
    let known = registry_keys(older, DATA_COMPONENT_TYPE)?;
    let mut rows = String::new();
    let mut len = 0usize;
    for component in registry_keys(newer, DATA_COMPONENT_TYPE)? {
        if known.contains(component) {
            continue;
        }
        let mut listed: Vec<&str> = Vec::new();
        for item in items {
            let item_defaults = defaults
                .get(item)
                .ok_or_else(|| invalid(format!("{item}: no default components")))?;
            if item_defaults.contains_key(component) {
                listed.push(item);
            }
        }
        listed.sort_unstable();
        let set = if listed.len() == items.len() {
            "DefaultItems::Every".to_owned()
        } else {
            format!("DefaultItems::Listed(&{listed:?})")
        };
        writeln!(
            rows,
            "ComponentDefaults {{ component: {component:?}, items: {set} }},"
        )
        .map_err(invalid)?;
        len = len.saturating_add(1);
    }
    if len == 0 {
        return Ok(String::new());
    }
    Ok(format!(
        "use mcrs_minecraft_protocol_translation_rules::{{ComponentDefaults, DefaultItems}};\n\
         pub(crate) static HOVER_DEFAULTS: [ComponentDefaults; {len}] = [\n{rows}];\n"
    ))
}

const SOURCE_ONLY_ENTITY_BLOCK_HOPS: [i32; 1] = [775];

const REMOVED_DEFAULT_HOPS: [i32; 3] = [773, 774, 776];

fn removed_defaults(translation: &Path, older: &Schema, newer: &Schema) -> Result<String> {
    let defaults: ItemDefaults =
        read_json(&translation.join(format!("{}/item_defaults.json", newer.protocol)))?;
    let items = registry_keys(newer, ITEM)?;
    let known = registry_keys(older, DATA_COMPONENT_TYPE)?;
    let mut rows = String::new();
    let mut len = 0usize;
    for (component, key) in registry_keys(newer, DATA_COMPONENT_TYPE)?
        .iter()
        .enumerate()
    {
        if known.contains(key) {
            continue;
        }
        let mut listed: Vec<usize> = Vec::new();
        for (item, item_key) in items.iter().enumerate() {
            let item_defaults = defaults
                .get(item_key)
                .ok_or_else(|| invalid(format!("{item_key}: no default components")))?;
            if item_defaults.contains_key(key) {
                listed.push(item);
            }
        }
        if listed.is_empty() {
            continue;
        }
        let set = if listed.len() == items.len() {
            "RemovedItems::Every".to_owned()
        } else {
            format!("RemovedItems::Listed(&{listed:?})")
        };
        writeln!(
            rows,
            "RemovedDefault {{ component: {component}, items: {set} }},"
        )
        .map_err(invalid)?;
        len = len.saturating_add(1);
    }
    Ok(format!(
        "use {STACK_CRATE}::{{RemovedDefault, RemovedItems}};\n\
         pub(crate) static REMOVED_DEFAULTS: [RemovedDefault; {len}] = [\n{rows}];\n"
    ))
}

const ITEM_PACKET_FIELDS: [&str; 10] = [
    "set_cursor_item",
    "set_player_inventory",
    "set_equipment",
    "container_set_content",
    "container_set_slot",
    "merchant_offers",
    "update_recipes",
    "recipe_book_add",
    "place_ghost_recipe",
    "update_advancements",
];

fn item_packet_ids(schema: &Schema, alias: &str) -> Result<String> {
    let mut out = String::from("ItemPacketIds {\n");
    for field in ITEM_PACKET_FIELDS {
        registry_id(
            schema,
            "packets:play/clientbound",
            &format!("minecraft:{field}"),
        )?;
        writeln!(out, "{field}: {alias}::{},", field.to_uppercase()).map_err(invalid)?;
    }
    out.push('}');
    Ok(out)
}

fn item_packets(older: &Schema, newer: &Schema) -> Result<String> {
    Ok(format!(
        "use {STACK_CRATE}::{{ItemPacketIds, ItemPackets}};\n\
         use {IDS_PATH}::v{}::play_clientbound as source_play;\n\
         use {IDS_PATH}::v{}::play_clientbound as target_play;\n\
         pub(crate) const ITEM_PACKETS: ItemPackets = ItemPackets {{\n\
         source: {},\n\
         target: {},\n\
         }};\n",
        newer.protocol,
        older.protocol,
        item_packet_ids(newer, "source_play")?,
        item_packet_ids(older, "target_play")?,
    ))
}

struct SourceOnlyList {
    hop: i32,
    name: &'static str,
    registries: &'static [&'static str],
}

const fn source_only(
    hop: i32,
    name: &'static str,
    registries: &'static [&'static str],
) -> SourceOnlyList {
    SourceOnlyList {
        hop,
        name,
        registries,
    }
}

const SOURCE_ONLY_LISTS: [SourceOnlyList; 7] = [
    source_only(
        773,
        "SOURCE_ONLY_COMPONENTS",
        &["minecraft:enchantment_effect_component_type"],
    ),
    source_only(
        773,
        "SOURCE_ONLY_TYPES",
        &[
            "minecraft:enchantment_entity_effect_type",
            "minecraft:enchantment_location_based_effect_type",
            "minecraft:enchantment_level_based_value_type",
            "minecraft:enchantment_value_effect_type",
        ],
    ),
    source_only(774, "SOURCE_ONLY_ATTRIBUTES", &[ENVIRONMENT_ATTRIBUTE]),
    source_only(
        774,
        "SOURCE_ONLY_TEST_ENVIRONMENTS",
        &["minecraft:test_environment_definition_type"],
    ),
    source_only(776, "SOURCE_ONLY_ATTRIBUTES", &[ENVIRONMENT_ATTRIBUTE]),
    source_only(777, "SOURCE_ONLY_COMPONENTS", &[DATA_COMPONENT_TYPE]),
    source_only(777, "SOURCE_ONLY_ATTRIBUTES", &[ENVIRONMENT_ATTRIBUTE]),
];

fn source_only_lists(older: &Schema, newer: &Schema) -> Result<String> {
    let mut out = String::new();
    for list in SOURCE_ONLY_LISTS
        .iter()
        .filter(|list| list.hop == older.protocol)
    {
        let mut keys = BTreeSet::new();
        for registry in list.registries {
            let known: BTreeSet<&String> = older
                .domains
                .get(*registry)
                .map(|keys| keys.iter().collect())
                .unwrap_or_default();
            keys.extend(
                registry_keys(newer, registry)?
                    .iter()
                    .filter(|key| !known.contains(key)),
            );
        }
        let keys: Vec<&String> = keys.into_iter().collect();
        writeln!(
            out,
            "pub(crate) const {}: [&str; {}] = {keys:?};",
            list.name,
            keys.len()
        )
        .map_err(invalid)?;
    }
    Ok(out)
}

fn hop_tables(translation: &Path, older: &Schema, newer: &Schema) -> Result<String> {
    let mut source = format!(
        "pub(crate) const HOP_COMPLETE: bool = {};\n",
        hop_complete(translation, older, newer)?
    );
    source.push_str(&key_substitutes(older)?);
    source.push_str(&key_renames(older)?);
    source.push_str(&pair_sounds(older, newer)?);
    source.push_str(&block_rules(older, newer)?);
    source.push_str(&bed_states(older, newer)?);
    if SOURCE_ONLY_ENTITY_BLOCK_HOPS.contains(&older.protocol) {
        source.push_str(&source_only_entity_blocks(older, newer)?);
    }
    source.push_str(&default_patches(translation, older, newer)?);
    source.push_str(&hover_defaults(translation, older, newer)?);
    if REMOVED_DEFAULT_HOPS.contains(&older.protocol) {
        source.push_str(&removed_defaults(translation, older, newer)?);
    }
    source.push_str(&item_packets(older, newer)?);
    source.push_str(&source_only_lists(older, newer)?);
    Ok(source)
}

fn hop_crate(root: &Path, older: &Schema) -> Option<String> {
    let krate = format!(
        "{HOP_CRATES}/mcrs_minecraft_protocol_translation_{}",
        older.protocol
    );
    root.join(&krate).is_dir().then_some(krate)
}

fn hop_outputs(root: &Path, translation: &Path, schemas: &[Schema]) -> Result<Vec<Output>> {
    let mut outputs = Vec::new();
    for pair in schemas.windows(2) {
        let [older, newer] = pair else {
            continue;
        };
        let Some(krate) = hop_crate(root, older) else {
            continue;
        };
        outputs.push(Output {
            path: format!("{krate}/generated/tables.rs"),
            bytes: rustfmt(&hop_tables(translation, older, newer)?)?,
        });
    }
    Ok(outputs)
}

fn read_schemas(translation: &Path) -> Result<Vec<Schema>> {
    let mut schemas = Vec::new();
    let directory = |source| UpdateError::io(translation, source);
    for entry in fs::read_dir(translation).map_err(directory)? {
        let path = entry.map_err(directory)?.path();
        let protocol = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.parse::<i32>().ok());
        let Some(protocol) = protocol.filter(|_| path.is_dir()) else {
            continue;
        };
        let schema = read_schema(&path)?;
        if schema.protocol != protocol {
            return Err(invalid(format!(
                "{}: the directory names another protocol than {}",
                path.display(),
                schema.protocol
            )));
        }
        schemas.push(schema);
    }
    schemas.sort_by_key(|schema| schema.protocol);
    Ok(schemas)
}

fn schema_rows(schemas: &[Schema]) -> Result<String> {
    let mut rows = String::new();
    for (index, schema) in schemas.iter().enumerate() {
        let [packets, registries, blocks] = &schema.fingerprint;
        let data_registries = match &schema.data_registries {
            Some(names) => format!("Some(&{names:?})"),
            None => "None".to_owned(),
        };
        writeln!(
            rows,
            "SchemaRow {{ index: {index}, protocol: {}, release: {:?}, fingerprint: Fingerprint {{ packets: {packets:?}, registries: {registries:?}, blocks: {blocks:?} }}, data_registries: {data_registries} }},",
            schema.protocol, schema.release,
        )
        .map_err(invalid)?;
    }
    Ok(rows)
}

fn endpoint_releases(root: &Path, schemas: &[Schema], native: &Schema) -> Result<String> {
    let mut rows: Vec<(String, &Schema)> = schemas
        .windows(2)
        .rev()
        .filter_map(|pair| match pair {
            [older, _] => hop_crate(root, older).map(|_| (format!("V{}", older.protocol), older)),
            _ => None,
        })
        .collect();
    rows.push(("NATIVE".to_owned(), native));
    let mut out = String::new();
    for (prefix, schema) in rows {
        let (Some(first), Some(last)) = (schema.releases.first(), schema.releases.last()) else {
            return Err(invalid(format!(
                "the schema of protocol {} lists no release",
                schema.protocol
            )));
        };
        writeln!(out, "pub(crate) const {prefix}_FIRST: &str = {first:?};").map_err(invalid)?;
        writeln!(out, "pub(crate) const {prefix}_LAST: &str = {last:?};").map_err(invalid)?;
    }
    Ok(out)
}

pub fn generate(root: &Path) -> Result<Vec<Output>> {
    let translation = root.join("assets/mcrs/protocol_translation");
    let version: VersionFile = read_json(&root.join("assets/minecraft/version.json"))?;

    let mut schemas = read_schemas(&translation)?;
    attach_substitutes(&translation, &mut schemas)?;
    let native = schemas
        .iter()
        .position(|schema| schema.protocol == version.protocol_version)
        .ok_or_else(|| invalid("the protocol of version.json has no translation schema"))?;

    let mut domains: BTreeSet<&str> = BTreeSet::new();
    for schema in &schemas {
        domains.extend(
            schema
                .domains
                .keys()
                .filter(|key| key.starts_with("minecraft:"))
                .map(String::as_str),
        );
    }
    let registries: Vec<&str> = domains.into_iter().collect();
    let mut order: Vec<String> = registries.iter().map(|name| (*name).to_owned()).collect();
    order.push("block_state".to_owned());
    order.extend(PACKET_TABLES.iter().map(|table| format!("packets:{table}")));

    let mut out = Generated::default();
    for domain in &order {
        out.domain(&schemas, native, domain)?;
    }

    let rows = schema_rows(&schemas)?;
    let native_schema = schemas
        .get(native)
        .ok_or_else(|| invalid("the native schema has no row"))?;
    let releases = endpoint_releases(root, &schemas, native_schema)?;

    let count = schemas.len();
    let hops = count.saturating_sub(1);
    let domain_count = order.len();
    let mut source = format!(
        "pub(crate) const SCHEMA_COUNT: usize = {count};\n\
         pub(crate) const HOPS: usize = {hops};\n\
         pub(crate) const DOMAINS: usize = {domain_count};\n\
         pub(crate) static SCHEMA_ROWS: [SchemaRow; SCHEMA_COUNT] = [\n{rows}];\n\
         pub(crate) const NATIVE: usize = {native};\n\
         pub(crate) static REGISTRY_NAMES: [&str; {}] = {registries:?};\n\
         pub(crate) static DOMAIN_LENS: [[Option<u32>; SCHEMA_COUNT]; DOMAINS] = [\n{}];\n\
         pub(crate) static UP: [[Option<Span>; HOPS]; DOMAINS] = [\n{}];\n\
         pub(crate) static DOWN: [[Option<Span>; HOPS]; DOMAINS] = [\n{}];\n\
         pub(crate) static TO_NATIVE: [[Option<Span>; SCHEMA_COUNT]; DOMAINS] = [\n{}];\n\
         pub(crate) static FROM_NATIVE: [[Option<Span>; SCHEMA_COUNT]; DOMAINS] = [\n{}];\n\
         pub(crate) static ENTRIES: &[u8] = include_bytes!(\"{REMAP_BIN_FROM_GENERATED}\");\n\
         pub(crate) static EMPTY_SOUND: [Option<u32>; SCHEMA_COUNT] = [{}];\n",
        registries.len(),
        out.sizes,
        out.up,
        out.down,
        out.to_native,
        out.from_native,
        empty_sounds(&schemas),
    );
    source.push_str(&source_only_sounds(&schemas, native)?);
    source.push_str(&flowing_fluids(&schemas)?);
    let mut outputs = vec![
        Output {
            path: TABLES.to_owned(),
            bytes: rustfmt(&source)?,
        },
        Output {
            path: PACKET_IDS.to_owned(),
            bytes: rustfmt(&packet_ids(&schemas)?)?,
        },
        Output {
            path: REGISTRY_IDS.to_owned(),
            bytes: rustfmt(&registry_ids(&schemas)?)?,
        },
        Output {
            path: format!("{LAYOUT_CRATE}/generated/particles.rs"),
            bytes: rustfmt(&particle_tables(&schemas)?)?,
        },
        Output {
            path: format!("{LAYOUT_CRATE}/generated/command_arguments.rs"),
            bytes: rustfmt(&command_arguments(&schemas)?)?,
        },
        Output {
            path: ENDPOINT_RELEASES.to_owned(),
            bytes: rustfmt(&releases)?,
        },
        Output {
            path: REMAP_BIN.to_owned(),
            bytes: out.blob,
        },
    ];
    outputs.extend(hop_outputs(root, &translation, &schemas)?);
    Ok(outputs)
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
            release: String::new(),
            releases: Vec::new(),
            fingerprint: [[0; 32]; 3],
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
