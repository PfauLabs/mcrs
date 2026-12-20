use std::collections::{BTreeMap, BTreeSet};

use mcrs_minecraft_reports::registries;

use crate::constant_name;
use crate::error::KeysError;

const NAMED_ENTRIES: [(&str, &str); 2] = [
    ("minecraft:sound_event", "minecraft:ambient."),
    ("minecraft:sound_event", "minecraft:music."),
];

const TYPED_READERS: [&str; 3] = [
    "minecraft:command_argument_type",
    "minecraft:command_suggestion_type",
    "minecraft:creative_mode_tab",
];

const ENUM_ATTRIBUTES: [(&str, &str); 1] = [(
    "minecraft:entity_type",
    "#[cfg_attr(feature = \"bevy\", derive(bevy_ecs::component::Component))]",
)];

pub(crate) fn has_typed_reader(registry: &str) -> bool {
    TYPED_READERS.contains(&registry)
}

pub(crate) fn by_protocol_id<'r>(
    registry: &str,
    report: &'r registries::Registry,
) -> Result<Vec<&'r str>, KeysError> {
    let mut by_id: Vec<Option<&str>> = vec![None; report.entries.len()];
    for (name, entry) in &report.entries {
        let slot = by_id.get_mut(usize::from(entry.protocol_id));
        match slot {
            Some(slot @ None) => *slot = Some(name),
            _ => {
                return Err(KeysError::ProtocolIdTaken {
                    registry: registry.to_owned(),
                    name: name.clone(),
                    id: entry.protocol_id,
                    len: report.entries.len(),
                });
            }
        }
    }

    Ok(by_id.into_iter().flatten().collect())
}

pub(crate) fn static_names_module(
    registry: &str,
    report: &registries::Registry,
) -> Result<String, KeysError> {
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
) -> Result<String, KeysError> {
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
) -> Result<String, KeysError> {
    let mut out = format!(
        "use mcrs_minecraft_resource::{{Registered, RegistryKey, rl}};\n\n{invocation} {{\n"
    );
    for (_, attribute) in ENUM_ATTRIBUTES
        .iter()
        .filter(|(owner, _)| *owner == registry)
    {
        out.push_str(&format!("    {attribute}\n"));
    }
    out.push_str(&format!("    pub enum {marker};\n"));
    let names = by_protocol_id(registry, report)?;
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for (constant, name) in constant_name::constants(registry, names.into_iter(), &[])? {
        let variant = constant_name::variant(&constant);
        if let Some(other) = seen.insert(variant.clone(), name) {
            return Err(KeysError::VariantTwice {
                registry: registry.to_owned(),
                first: other.to_owned(),
                second: name.to_owned(),
                variant,
            });
        }
        out.push_str(&format!("    {variant} = \"{name}\",\n"));
    }
    out.push_str(&format!(
        "}}\n\nimpl Registered for {marker} {{\n    \
             const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!(\"{registry}\"));\n\
         }}\n"
    ));
    Ok(out)
}

pub(crate) fn reported_keys(
    registry: &str,
    value: &str,
    report: &registries::Registry,
) -> Result<Option<String>, KeysError> {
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
) -> Result<String, KeysError> {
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
