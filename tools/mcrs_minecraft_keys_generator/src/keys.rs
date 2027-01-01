use std::collections::{BTreeMap, BTreeSet};

use mcrs_minecraft_reports::{Datapack, Names, registries};

use crate::constant_name;
use crate::crate_dirs::CrateDirs;
use crate::error::KeysError;
use crate::key_module;
use crate::target::{self, CATALOG_CRATE, CrateKind, KEYS_CRATE, REGISTRY_KEYS, Target};

pub type Files = BTreeMap<String, String>;

pub struct Owner {
    pub registry: &'static str,
    pub krate: &'static str,
    pub value: ValueType,
    pub constants: Constants,
}

#[derive(Clone, Copy)]
pub enum Constants {
    None,
    Keys,
    Tags,
    Both,
}

impl Constants {
    pub(crate) fn keys(self) -> bool {
        matches!(self, Constants::Keys | Constants::Both)
    }

    pub(crate) fn tags(self) -> bool {
        matches!(self, Constants::Tags | Constants::Both)
    }
}

pub enum ValueType {
    Enum(&'static str),
    NoStdEnum(&'static str),
    Marker(&'static str),
    Reported(&'static str),
}

#[derive(Default)]
pub struct Crates {
    pub above_catalog: BTreeSet<String>,
    pub own_lists: BTreeSet<String>,
    pub key_crates: BTreeSet<String>,
}

const NO_CONSTANTS: [&str; 2] = ["minecraft:recipe", "minecraft:advancement"];

pub(crate) const ENUM_MACRO: &str = "mcrs_minecraft_registries::static_registry!";

const KEY_CRATE_ENUM_MACRO: &str = "mcrs_minecraft_static_registry::static_registry!";

const UNNAMED_ENTRIES: [(&str, &str); 2] = [
    ("minecraft:loot_table", "minecraft:blocks/"),
    ("minecraft:loot_table", "minecraft:entities/"),
];

const NO_STD_ENUM_MACRO: &str = "#[cfg(feature = \"std\")]\n\
     use mcrs_minecraft_static_registry::static_registry;\n\
     #[cfg(not(feature = \"std\"))]\n\
     use mcrs_minecraft_static_registry::static_registry_core as static_registry;\n\
     \n\
     static_registry!";

#[expect(
    clippy::too_many_lines,
    reason = "checks the owners, then builds every registry's key module and the owning crates' files in one pass, so each error reads against its check"
)]
pub fn generate(
    registries: &registries::Report,
    datapack: &Datapack,
    names: &Names,
    owners: &[Owner],
    crates: &Crates,
    dirs: &CrateDirs,
) -> Result<Files, KeysError> {
    let named = registries
        .keys()
        .chain(names.entries.keys())
        .chain(names.tags.keys())
        .map(String::as_str)
        .chain(owners.iter().map(|owner| owner.registry));
    for registry in named {
        if !datapack.registries.contains_key(registry) {
            return Err(KeysError::NotInDatapack {
                registry: registry.to_owned(),
            });
        }
    }
    let mut owner_of: BTreeMap<&str, &Owner> = BTreeMap::new();
    for owner in owners {
        if owner.krate == KEYS_CRATE || owner.krate == CATALOG_CRATE {
            return Err(KeysError::CannotOwn {
                registry: owner.registry.to_owned(),
                krate: owner.krate.to_owned(),
            });
        }
        if owner_of.insert(owner.registry, owner).is_some() {
            return Err(KeysError::OwnedTwice {
                registry: owner.registry.to_owned(),
            });
        }
    }

    let mut files = Files::new();
    let mut targets: BTreeMap<String, Target> = BTreeMap::new();
    targets.insert(
        KEYS_CRATE.to_owned(),
        Target::new(KEYS_CRATE, CrateKind::Plain),
    );
    let mut statics: Vec<(u16, String)> = Vec::new();
    let mut lists: Vec<String> = Vec::new();
    let mut static_owners: BTreeSet<String> = BTreeSet::new();
    let mut claimed: BTreeMap<String, &str> = ["registry", "lib", "keys"]
        .into_iter()
        .map(|name| (name.to_owned(), "src"))
        .collect();
    for (registry, flags) in &datapack.registries {
        let module = constant_name::identity(registry)?;
        let tags = names.tags.get(registry).filter(|tags| !tags.is_empty());
        let tag_claims = tags.map(|_| [format!("{module}_tag"), format!("{module}_tags")]);
        for claim in std::iter::once(&module).chain(tag_claims.iter().flatten()) {
            if let Some(other) = claimed.insert(claim.clone(), registry) {
                return Err(KeysError::NameClaimed {
                    first: other.to_owned(),
                    second: registry.clone(),
                    claim: claim.clone(),
                });
            }
        }

        let report = registries.get(registry);
        let entries = names.entries.get(registry);
        if report.is_some() && entries.is_some() {
            return Err(KeysError::EntriesInBothReports {
                registry: registry.clone(),
            });
        }
        if flags.elements && report.is_none() && entries.is_none() {
            return Err(KeysError::NoNamedEntries {
                registry: registry.clone(),
            });
        }

        let owner = owner_of.get(registry.as_str());
        let krate = owner.map_or(KEYS_CRATE, |owner| owner.krate);
        let kind = if crates.key_crates.contains(krate) {
            CrateKind::Key
        } else {
            CrateKind::Plain
        };
        let enum_macro = if kind == CrateKind::Key {
            KEY_CRATE_ENUM_MACRO
        } else {
            ENUM_MACRO
        };
        let static_entries = report.is_some_and(|report| !report.entries.is_empty());
        let wanted = match owner {
            Some(owner) => owner.constants,
            None if report.is_some() && key_module::has_typed_reader(registry) => Constants::Keys,
            None => Constants::None,
        };
        let enumerated = match owner.map(|owner| &owner.value) {
            Some(ValueType::Enum(_) | ValueType::NoStdEnum(_)) if !wanted.keys() => {
                return Err(KeysError::EnumWithoutKeys {
                    registry: registry.clone(),
                });
            }
            Some(ValueType::Enum(name)) if static_entries => Some((*name, enum_macro)),
            Some(ValueType::NoStdEnum(name)) if static_entries => Some((*name, NO_STD_ENUM_MACRO)),
            Some(ValueType::Enum(_) | ValueType::NoStdEnum(_)) => {
                return Err(KeysError::EnumWithoutEntries {
                    registry: registry.clone(),
                });
            }
            Some(ValueType::Reported(_)) if !static_entries => {
                return Err(KeysError::ReportedWithoutEntries {
                    registry: registry.clone(),
                });
            }
            Some(ValueType::Marker(_)) if static_entries => {
                return Err(KeysError::MarkerWithEntries {
                    registry: registry.clone(),
                });
            }
            _ => None,
        };
        let value = owner.map(|owner| match owner.value {
            ValueType::Enum(name) | ValueType::NoStdEnum(name) => {
                format!("crate::{module}_keys::{name}")
            }
            ValueType::Marker(name) | ValueType::Reported(name) => {
                format!("crate::{REGISTRY_KEYS}::{name}")
            }
        });
        let value = value.as_deref();
        let marker = owner.and_then(|owner| match owner.value {
            ValueType::Marker(name) | ValueType::Reported(name) => Some(name),
            _ => None,
        });
        let reported = matches!(
            owner.map(|owner| &owner.value),
            Some(ValueType::Reported(_))
        );
        let target = targets
            .entry(krate.to_owned())
            .or_insert_with(|| Target::new(krate, kind));
        let key = module.to_ascii_uppercase();
        if owner.is_some() || report.is_some() {
            definition_text(
                &mut target.definitions,
                registry,
                &key,
                value,
                marker,
                enumerated.is_none(),
            );
        }

        let text = match (report, entries, value) {
            (Some(report), _, Some(value)) if reported && wanted.keys() => {
                key_module::reported_keys(registry, value, report)?
            }
            (Some(_), _, _) if reported => None,
            (Some(report), _, _) if !report.entries.is_empty() && wanted.keys() => {
                if let Some((name, invocation)) = enumerated {
                    Some(key_module::enum_module(registry, invocation, name, report)?)
                } else {
                    Some(key_module::static_names_module(registry, report)?)
                }
            }
            (None, Some(entries), Some(value))
                if wanted.keys() && !NO_CONSTANTS.contains(&registry.as_str()) =>
            {
                let named = nameable(registry, entries);
                if named.is_empty() {
                    None
                } else {
                    Some(key_module::named_constants(
                        registry,
                        value,
                        "ResourceKey",
                        &named,
                    )?)
                }
            }
            _ => None,
        };
        if let Some(report) = report {
            if crates.above_catalog.contains(krate) && !crates.own_lists.contains(krate) {
                return Err(KeysError::CatalogCannotList {
                    registry: registry.clone(),
                    krate: krate.to_owned(),
                    catalog: CATALOG_CRATE,
                });
            }
            let entries_module = target.entries_module(&module);
            if reported && crates.own_lists.contains(krate) {
                return Err(KeysError::OwnListCannotBeReported {
                    registry: registry.clone(),
                    krate: krate.to_owned(),
                });
            }
            let entries = match enumerated {
                _ if report.entries.is_empty() => None,
                Some((name, _)) => Some(format!("{entries_module}::{name}::ENTRIES")),
                None if wanted.keys() || reported => Some(format!("{entries_module}::ENTRIES")),
                None => None,
            };
            if crates.own_lists.contains(krate) {
                let entries =
                    entries.map_or_else(|| "&[]".to_owned(), |entries| format!("crate::{entries}"));
                target.statics.push((
                    report.protocol_id,
                    format!("    ({key}.location(), {entries}),\n"),
                ));
            } else {
                let entries = match entries {
                    Some(entries) => target.path(&entries),
                    None if report.entries.is_empty() => "&[]".to_owned(),
                    None => {
                        let list = format!("{key}_ENTRIES");
                        lists.push(key_module::name_list(registry, &list, report)?);
                        list
                    }
                };
                let names = match enumerated {
                    _ if reported => "Names::Reported".to_owned(),
                    Some((name, _)) if !report.entries.is_empty() => format!(
                        "listed!(enum {})",
                        target.path(&format!("{entries_module}::{name}"))
                    ),
                    _ => format!("listed!(list {entries})"),
                };
                let location = if target.owned() {
                    format!("{}.location()", target.key_path(&key))
                } else {
                    target.key_path(&key)
                };
                statics.push((report.protocol_id, format!("    ({location}, {names}),\n")));
                static_owners.insert(krate.to_owned());
            }
        }
        if let Some(text) = text {
            let entries_module = target.entries_module(&module);
            files.insert(target.source(&entries_module, dirs)?, text);
            target.modules.push(entries_module);
        }
        if let (Some(tags), Some(value)) = (tags.filter(|_| wanted.tags()), value) {
            let tags_module = format!("{module}_tag_keys");
            files.insert(
                target.source(&tags_module, dirs)?,
                key_module::named_constants(registry, value, "TagKey", tags)?,
            );
            target.modules.push(tags_module);
        }
    }

    for target in targets.values_mut() {
        target.modules.sort();
        if target.kind == CrateKind::Key {
            target.modules.push(REGISTRY_KEYS.to_owned());
            target.modules.sort();
            files.insert(
                target.source("lib", dirs)?,
                target::key_crate_lib_file(&target.modules),
            );
            files.insert(
                target.source(REGISTRY_KEYS, dirs)?,
                target::registry_keys_file(target),
            );
        } else if target.owned() {
            files.insert(
                target.source(REGISTRY_KEYS, dirs)?,
                target::registry_keys_file(target),
            );
        } else {
            files.insert(
                target.source("registry", dirs)?,
                target::registry_file(target),
            );
            target.modules.push("registry".to_owned());
            target.modules.sort();
            files.insert(
                target.source("lib", dirs)?,
                target::lib_file(&target.modules),
            );
        }
    }
    statics.sort_by_key(|&(protocol_id, _)| protocol_id);
    let statics: Vec<String> = statics.into_iter().map(|(_, line)| line).collect();
    files.insert(
        dirs.source(CATALOG_CRATE, "lib")?,
        catalog_file(&statics, &lists),
    );
    files.insert(
        dirs.file(CATALOG_CRATE, "Cargo.toml")?,
        catalog_manifest(&static_owners),
    );
    Ok(files)
}

fn definition_text(
    out: &mut String,
    registry: &str,
    key: &str,
    value: Option<&str>,
    marker: Option<&str>,
    with_impl: bool,
) {
    if let Some(value) = value {
        if !out.is_empty() {
            out.push('\n');
        }
        if let Some(marker) = marker {
            out.push_str(&format!("pub enum {marker} {{}}\n\n"));
        }
        out.push_str(&format!(
            "pub const {key}: RegistryKey<{value}> = <{value} as Registered>::REGISTRY;\n"
        ));
        if with_impl {
            out.push_str(&format!(
                "impl Registered for {value} {{\n    \
                     const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!(\"{registry}\"));\n\
                 }}\n"
            ));
        }
    } else {
        out.push_str(&format!(
            "pub const {key}: ResourceLocation<'static> = rl!(\"{registry}\");\n"
        ));
    }
}

fn nameable(registry: &str, entries: &BTreeSet<String>) -> BTreeSet<String> {
    entries
        .iter()
        .filter(|name| {
            !UNNAMED_ENTRIES
                .iter()
                .any(|&(unnamed, prefix)| unnamed == registry && name.starts_with(prefix))
        })
        .cloned()
        .collect()
}

fn catalog_file(statics: &[String], lists: &[String]) -> String {
    let imports = if lists.is_empty() {
        "ResourceLocation"
    } else {
        "{ResourceLocation, rl}"
    };
    let mut out = format!(
        "use mcrs_minecraft_resource::{imports};\n\
         \n\
         #[derive(Clone, Copy, Debug)]\n\
         pub enum Names {{\n    \
             Listed {{\n        \
                 names: &'static [ResourceLocation<'static>],\n        \
                 id: fn(ResourceLocation<'_>) -> Option<u16>,\n    \
             }},\n    \
             Reported,\n\
         }}\n\
         \n\
         fn place_in(names: &[ResourceLocation<'static>], name: ResourceLocation<'_>) -> Option<u16> {{\n    \
             u16::try_from(names.iter().position(|known| *known == name)?).ok()\n\
         }}\n\
         \n\
         macro_rules! listed {{\n    \
             (enum $registry:ty) => {{\n        \
                 Names::Listed {{ names: <$registry>::ENTRIES, id: |name| <$registry>::get(name).map(|entry| entry as u16) }}\n    \
             }};\n    \
             (list $names:expr) => {{\n        \
                 Names::Listed {{ names: $names, id: |name| place_in($names, name) }}\n    \
             }};\n\
         }}\n\
         \n\
         pub const STATIC_REGISTRIES: &[(ResourceLocation<'static>, Names)] = &[\n",
    );
    for line in statics {
        out.push_str(line);
    }
    out.push_str("];\n");
    for list in lists {
        out.push('\n');
        out.push_str(list);
    }
    out
}

fn catalog_manifest(static_owners: &BTreeSet<String>) -> String {
    let mut out = format!(
        "[package]\n\
         name = \"{CATALOG_CRATE}\"\n\
         description = \"The STATIC_REGISTRIES table: the entry locations of every static registry\"\n\
         version.workspace = true\n\
         edition.workspace = true\n\
         \n\
         [lib]\n\
         test = false\n\
         doctest = false\n\
         \n\
         [lints]\n\
         workspace = true\n\
         \n\
         [dependencies]\n\
         mcrs_minecraft_resource.workspace = true\n"
    );
    for krate in static_owners {
        out.push_str(&format!("{krate}.workspace = true\n"));
    }
    out
}
