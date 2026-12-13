use std::collections::{BTreeMap, BTreeSet};

use mcrs_minecraft_reports::registries;

use crate::constant_name;

const NAMED_ENTRIES: [(&str, &str); 2] = [
    ("minecraft:sound_event", "minecraft:ambient."),
    ("minecraft:sound_event", "minecraft:music."),
];

const TYPED_READERS: [&str; 3] = [
    "minecraft:command_argument_type",
    "minecraft:command_suggestion_type",
    "minecraft:creative_mode_tab",
];

pub(crate) fn has_typed_reader(registry: &str) -> bool {
    TYPED_READERS.contains(&registry)
}

fn by_protocol_id<'r>(
    registry: &str,
    report: &'r registries::Registry,
) -> Result<Vec<&'r str>, String> {
    let mut by_id: Vec<Option<&str>> = vec![None; report.entries.len()];
    for (name, entry) in &report.entries {
        let slot = by_id.get_mut(usize::from(entry.protocol_id));
        match slot {
            Some(slot @ None) => *slot = Some(name),
            _ => {
                return Err(format!(
                    "{registry}: {name}: protocol id {} is outside 0..{} or taken",
                    entry.protocol_id,
                    report.entries.len()
                ));
            }
        }
    }

    Ok(by_id.into_iter().flatten().collect())
}

pub(crate) fn static_names_module(
    registry: &str,
    report: &registries::Registry,
) -> Result<String, String> {
    let mut out = String::from("use mcrs_minecraft_resource::{ResourceLocation, rl};\n\n");
    let names = by_protocol_id(registry, report)?;
    let constants = constant_name::constants(registry, names.into_iter(), &["ENTRIES"])?;
    for (constant, name) in &constants {
        out.push_str(&format!(
            "pub const {constant}: ResourceLocation<'static> = rl!(\"{name}\");\n"
        ));
    }
    out.push_str("\npub const ENTRIES: &[ResourceLocation<'static>] = &[\n");
    for (constant, _) in &constants {
        out.push_str(&format!("    {constant},\n"));
    }
    out.push_str("];\n");
    Ok(out)
}

pub(crate) fn name_list(
    registry: &str,
    list: &str,
    report: &registries::Registry,
) -> Result<String, String> {
    let mut out = format!("const {list}: &[ResourceLocation<'static>] = &[\n");
    for name in by_protocol_id(registry, report)? {
        out.push_str(&format!("    rl!(\"{name}\"),\n"));
    }
    out.push_str("];\n");
    Ok(out)
}

pub(crate) fn enum_module(
    registry: &str,
    invocation: &str,
    marker: &str,
    report: &registries::Registry,
) -> Result<String, String> {
    let mut out = format!("{invocation} {{\n    pub enum {marker};\n");
    let names = by_protocol_id(registry, report)?;
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for (constant, name) in constant_name::constants(registry, names.into_iter(), &[])? {
        let variant = constant_name::variant(&constant);
        if let Some(other) = seen.insert(variant.clone(), name) {
            return Err(format!(
                "{registry}: {other} and {name} are both the variant {variant}"
            ));
        }
        out.push_str(&format!("    {variant} = \"{name}\",\n"));
    }
    out.push_str("}\n");
    Ok(out)
}

pub(crate) fn reported_keys(
    registry: &str,
    value: &str,
    report: &registries::Registry,
) -> Result<Option<String>, String> {
    by_protocol_id(registry, report)?;
    let named: BTreeSet<String> = report
        .entries
        .keys()
        .filter(|name| {
            NAMED_ENTRIES
                .iter()
                .any(|&(named, prefix)| named == registry && name.starts_with(prefix))
        })
        .cloned()
        .collect();
    if named.is_empty() {
        return Ok(None);
    }
    named_constants(registry, value, "ResourceKey", &named).map(Some)
}

pub(crate) fn named_constants(
    registry: &str,
    value: &str,
    key: &str,
    names: &BTreeSet<String>,
) -> Result<String, String> {
    let mut out = format!("use mcrs_minecraft_resource::{{{key}, rl}};\n\n");
    for (constant, name) in
        constant_name::constants(registry, names.iter().map(String::as_str), &[])?
    {
        out.push_str(&format!(
            "pub const {constant}: {key}<'static, {value}> = {key}::new(rl!(\"{name}\"));\n"
        ));
    }
    Ok(out)
}
