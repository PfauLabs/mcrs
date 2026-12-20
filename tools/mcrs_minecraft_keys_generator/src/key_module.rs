use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use mcrs_minecraft_reports::registries;

use crate::constant_name;
use crate::crate_dirs::CrateDirs;
use crate::error::KeysError;
use crate::item_shapes::{NATIVE_PROTOCOL, PROTOCOLS, registries_path};
use crate::keys::{Files, Owner, ValueType};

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

fn by_protocol_id<'r>(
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

const PACKED_WIDTH: usize = 92;

const HISTORY_REGISTRIES: [&str; 3] = [
    "minecraft:entity_type",
    "minecraft:data_component_type",
    "minecraft:slot_display",
];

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
        let text = fs::read_to_string(&full).map_err(|source| KeysError::Io { path: full, source })?;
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
        let text = history_text(registry, name, report, protocols)?;
        files
            .get_mut(&path)
            .ok_or_else(|| KeysError::NotGenerated { file: path.clone() })?
            .push_str(&text);
    }
    Ok(())
}

fn history_text(
    registry: &str,
    name: &str,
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
    let mut out = String::from("\nuse mcrs_minecraft_static_registry::KeyOrder;\n");
    for ProtocolRegistries { protocol, lists } in protocols {
        let Some(keys) = lists.get(registry) else {
            continue;
        };
        let mut ids: Vec<Option<usize>> = vec![None; native.len()];
        let mut typed = Vec::with_capacity(keys.len());
        for (old, key) in keys.iter().enumerate() {
            match variants.get(key.as_str()) {
                Some((id, variant)) => {
                    if let Some(slot) = ids.get_mut(*id) {
                        *slot = Some(old);
                    }
                    typed.push(format!("Some({name}::{variant}),"));
                }
                None => typed.push("None,".to_owned()),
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
