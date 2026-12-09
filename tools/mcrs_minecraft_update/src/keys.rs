use std::collections::{BTreeMap, BTreeSet};

use mcrs_minecraft_reports::{Datapack, Names, registries};

use crate::constant_name;
use crate::crate_dirs::CrateDirs;
use crate::key_module;
use crate::owner::{Constants, Crates, Owner, ValueType};
use crate::target::{self, CATALOG_CRATE, KEYS_CRATE, REGISTRY_KEYS, Target};

pub type Files = BTreeMap<String, String>;

pub const NO_CONSTANTS: [&str; 2] = ["minecraft:recipe", "minecraft:advancement"];

const ENUM_MACRO: &str = "mcrs_minecraft_registries::static_registry!";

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
) -> Result<Files, String> {
    let named = registries
        .keys()
        .chain(names.entries.keys())
        .chain(names.tags.keys())
        .map(String::as_str)
        .chain(owners.iter().map(|owner| owner.registry));
    for registry in named {
        if !datapack.registries.contains_key(registry) {
            return Err(format!("{registry}: not a registry of datapack.json"));
        }
    }
    let mut owner_of: BTreeMap<&str, &Owner> = BTreeMap::new();
    for owner in owners {
        if owner.krate == KEYS_CRATE || owner.krate == CATALOG_CRATE {
            return Err(format!(
                "{}: {} cannot own a registry",
                owner.registry, owner.krate
            ));
        }
        if owner_of.insert(owner.registry, owner).is_some() {
            return Err(format!("{}: owned twice", owner.registry));
        }
    }

    let mut files = Files::new();
    let mut targets: BTreeMap<String, Target> = BTreeMap::new();
    targets.insert(KEYS_CRATE.to_owned(), Target::new(KEYS_CRATE, false));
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
                return Err(format!("{other} and {registry} are both named {claim}"));
            }
        }

        let report = registries.get(registry);
        let entries = names.entries.get(registry);
        if report.is_some() && entries.is_some() {
            return Err(format!(
                "{registry}: a registry of registries.json also has entries in names.json"
            ));
        }
        if flags.elements && report.is_none() && entries.is_none() {
            return Err(format!("{registry}: names.json lists no entries for it"));
        }

        let owner = owner_of.get(registry.as_str());
        let krate = owner.map_or(KEYS_CRATE, |owner| owner.krate);
        let key_crate = crates.key_crates.contains(krate);
        let enum_macro = if key_crate {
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
                return Err(format!(
                    "{registry}: an enum is the identity of a static registry, so its row needs the keys"
                ));
            }
            Some(ValueType::Enum(name)) if static_entries => Some((*name, enum_macro)),
            Some(ValueType::NoStdEnum(name)) if static_entries => Some((*name, NO_STD_ENUM_MACRO)),
            Some(ValueType::Enum(_) | ValueType::NoStdEnum(_)) => {
                return Err(format!(
                    "{registry}: only a static registry with entries is keyed by an enum of them"
                ));
            }
            Some(ValueType::Reported(_)) if !static_entries => {
                return Err(format!(
                    "{registry}: only a static registry with entries reads its names from the registry report"
                ));
            }
            Some(ValueType::Marker(_)) if static_entries => {
                return Err(format!(
                    "{registry}: a static registry with entries is keyed by an enum of them"
                ));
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
            .or_insert_with(|| Target::new(krate, key_crate));
        let key = module.to_ascii_uppercase();
        if owner.is_some() || report.is_some() {
            definition_text(&mut target.definitions, registry, &key, value, marker);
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
                return Err(format!(
                    "{registry}: {krate} owns this static registry and depends on {CATALOG_CRATE}, \
                     so the catalog cannot list it"
                ));
            }
            let entries_module = target.entries_module(&module);
            if reported && crates.own_lists.contains(krate) {
                return Err(format!(
                    "{registry}: {krate} lists its own static registries, so the catalog cannot read \
                     the names of this registry from the registry report"
                ));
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
                let names = self::names(reported, &entries);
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
        if target.key_crate {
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
) {
    if let Some(value) = value {
        if !out.is_empty() {
            out.push('\n');
        }
        if let Some(marker) = marker {
            out.push_str(&format!("pub enum {marker} {{}}\n\n"));
        }
        out.push_str(&format!(
            "pub const {key}: RegistryKey<{value}> = <{value} as Registered>::REGISTRY;\n\
             impl Registered for {value} {{\n    \
                 const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!(\"{registry}\"));\n\
             }}\n"
        ));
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

fn names(reported: bool, entries: &str) -> String {
    if reported {
        "Names::Reported".to_owned()
    } else {
        format!("Names::Listed({entries})")
    }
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
             Listed(&'static [ResourceLocation<'static>]),\n    \
             Reported,\n\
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_fixture::{
        BLOCK, CATALOG_LIB, CATALOG_MANIFEST, Data, Statics, assert_refused, dirs, food_owns,
        generated, in_keys_crate, owned, reports,
    };
    use crate::key_writer;
    use crate::testing::scratch;
    use std::collections::BTreeMap;
    use std::collections::BTreeSet;
    use std::fs;

    #[test]
    fn a_small_report_generates_these_files() {
        let files = generated(
            &[
                ("minecraft:block", BLOCK),
                (
                    "minecraft:creative_mode_tab",
                    &[
                        ("minecraft:building_blocks", 0),
                        ("minecraft:colored_blocks", 1),
                    ],
                ),
            ],
            &[("minecraft:worldgen/biome", &["minecraft:plains"])],
        )
        .unwrap();

        assert_eq!(
            files.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                CATALOG_MANIFEST,
                CATALOG_LIB,
                "src/biome_keys.rs",
                "src/creative_mode_tab.rs",
                "src/lib.rs",
                "src/registry.rs",
                "src/registry_keys.rs"
            ]
        );
        assert_eq!(
            files[CATALOG_LIB],
            "use mcrs_minecraft_resource::{ResourceLocation, rl};\n\
             \n\
             #[derive(Clone, Copy, Debug)]\n\
             pub enum Names {\n\
             \x20   Listed(&'static [ResourceLocation<'static>]),\n\
             \x20   Reported,\n\
             }\n\
             \n\
             pub const STATIC_REGISTRIES: &[(ResourceLocation<'static>, Names)] = &[\n\
             \x20   (mcrs_minecraft_keys::BLOCK, Names::Listed(BLOCK_ENTRIES)),\n\
             \x20   (\n\
             \x20       mcrs_minecraft_keys::CREATIVE_MODE_TAB,\n\
             \x20       Names::Listed(mcrs_minecraft_keys::creative_mode_tab::ENTRIES),\n\
             \x20   ),\n\
             ];\n\
             \n\
             const BLOCK_ENTRIES: &[ResourceLocation<'static>] = &[rl!(\"minecraft:air\"), rl!(\"minecraft:stone\")];\n"
        );
        assert_eq!(
            files["src/lib.rs"],
            "#[rustfmt::skip]\n\
             pub mod creative_mode_tab;\n\
             #[rustfmt::skip]\n\
             pub mod registry;\n\
             \n\
             pub use registry::*;\n"
        );
        assert_eq!(
            files["src/registry.rs"],
            "use mcrs_minecraft_resource::{ResourceLocation, rl};\n\
             \n\
             pub const BLOCK: ResourceLocation<'static> = rl!(\"minecraft:block\");\n\
             pub const CREATIVE_MODE_TAB: ResourceLocation<'static> = rl!(\"minecraft:creative_mode_tab\");\n"
        );
        assert!(
            files["src/registry_keys.rs"]
                .contains("pub const BIOME: RegistryKey<crate::registry_keys::Thing>"),
            "{}",
            files["src/registry_keys.rs"]
        );
        assert_eq!(
            files["src/creative_mode_tab.rs"],
            "use mcrs_minecraft_resource::{ResourceLocation, rl};\n\
             \n\
             pub const BUILDING_BLOCKS: ResourceLocation<'static> = rl!(\"minecraft:building_blocks\");\n\
             pub const COLORED_BLOCKS: ResourceLocation<'static> = rl!(\"minecraft:colored_blocks\");\n\
             \n\
             pub const ENTRIES: &[ResourceLocation<'static>] = &[BUILDING_BLOCKS, COLORED_BLOCKS];\n"
        );
        assert_eq!(
            files["src/biome_keys.rs"],
            "use mcrs_minecraft_resource::{ResourceKey, rl};\n\
             \n\
             pub const PLAINS: ResourceKey<'static, crate::registry_keys::Thing> =\n\
             \x20   ResourceKey::new(rl!(\"minecraft:plains\"));\n"
        );
    }

    #[test]
    fn generation_repeats_exactly() {
        let statics: Statics = &[("minecraft:block", BLOCK)];
        let data: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];

        let first = generated(statics, data).unwrap();
        assert_eq!(first, generated(statics, data).unwrap());
        assert!(!first.is_empty());
    }

    #[test]
    fn reports_that_disagree_stop_generation() {
        let statics: Statics = &[("minecraft:block", BLOCK)];
        let data: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];

        let (registries, mut datapack, names) = reports(statics, data);
        datapack.registries.remove("minecraft:block");
        assert_refused(
            generate(
                &registries,
                &datapack,
                &names,
                &[],
                &Crates::default(),
                &dirs(),
            ),
            &["minecraft:block"],
        );

        let (registries, mut datapack, names) = reports(statics, data);
        datapack.registries.remove("minecraft:worldgen/biome");
        assert_refused(
            generate(
                &registries,
                &datapack,
                &names,
                &[],
                &Crates::default(),
                &dirs(),
            ),
            &["minecraft:worldgen/biome"],
        );

        let (registries, datapack, mut names) = reports(statics, data);
        names.entries.remove("minecraft:worldgen/biome");
        assert_refused(
            generate(
                &registries,
                &datapack,
                &names,
                &[],
                &Crates::default(),
                &dirs(),
            ),
            &["minecraft:worldgen/biome"],
        );

        let (registries, datapack, mut names) = reports(statics, data);
        names
            .entries
            .insert("minecraft:block".to_owned(), BTreeSet::new());
        assert_refused(
            generate(
                &registries,
                &datapack,
                &names,
                &[],
                &Crates::default(),
                &dirs(),
            ),
            &["minecraft:block"],
        );

        assert_refused(
            generated(
                &[(
                    "minecraft:block",
                    &[("minecraft:air", 0), ("minecraft:stone", 2)],
                )],
                &[],
            ),
            &["minecraft:block", "minecraft:stone"],
        );
    }

    #[test]
    fn an_owned_registry_is_keyed_in_its_owner() {
        let files = owned(
            &[("minecraft:block", BLOCK)],
            &[("minecraft:worldgen/biome", &["minecraft:plains"])],
            &[Owner {
                registry: "minecraft:worldgen/biome",
                krate: "mcrs_minecraft_biome",
                value: ValueType::Marker("Biome"),
                constants: Constants::Both,
            }],
        )
        .unwrap();

        assert!(!files["src/registry.rs"].contains("Biome"));
        assert!(!files.contains_key("src/biome.rs"));
        assert_eq!(
            files["crates/data/worldgen/mcrs_minecraft_biome/src/registry_keys.rs"],
            "use mcrs_minecraft_resource::{Registered, RegistryKey, rl};\n\
             \n\
             pub enum Biome {}\n\
             \n\
             pub const BIOME: RegistryKey<crate::registry_keys::Biome> =\n\
             \x20   <crate::registry_keys::Biome as Registered>::REGISTRY;\n\
             impl Registered for crate::registry_keys::Biome {\n\
             \x20   const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!(\"minecraft:worldgen/biome\"));\n\
             }\n"
        );
        assert!(
            files["crates/data/worldgen/mcrs_minecraft_biome/src/biome_keys.rs"].contains(
                "pub const PLAINS: ResourceKey<'static, crate::registry_keys::Biome> =\n    ResourceKey::new(rl!(\"minecraft:plains\"));"
            )
        );
        assert!(!files[CATALOG_MANIFEST].contains("mcrs_minecraft_biome"));
    }

    #[test]
    fn a_marker_registry_is_an_empty_enum_in_its_owner() {
        let files = owned(
            &[("minecraft:block", BLOCK)],
            &[("minecraft:worldgen/biome", &["minecraft:plains"])],
            &[Owner {
                registry: "minecraft:worldgen/biome",
                krate: "mcrs_minecraft_biome",
                value: ValueType::Marker("Biome"),
                constants: Constants::Both,
            }],
        )
        .unwrap();

        assert_eq!(
            files["crates/data/worldgen/mcrs_minecraft_biome/src/registry_keys.rs"],
            "use mcrs_minecraft_resource::{Registered, RegistryKey, rl};\n\
             \n\
             pub enum Biome {}\n\
             \n\
             pub const BIOME: RegistryKey<crate::registry_keys::Biome> =\n\
             \x20   <crate::registry_keys::Biome as Registered>::REGISTRY;\n\
             impl Registered for crate::registry_keys::Biome {\n\
             \x20   const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!(\"minecraft:worldgen/biome\"));\n\
             }\n"
        );
        assert!(
            files["crates/data/worldgen/mcrs_minecraft_biome/src/biome_keys.rs"]
                .contains("ResourceKey<'static, crate::registry_keys::Biome>")
        );
    }

    #[test]
    fn an_owned_static_registry_is_an_enum_of_its_entries() {
        let files = owned(
            &[(
                "minecraft:fruit",
                &[
                    ("minecraft:zebra", 0),
                    ("minecraft:apple", 1),
                    ("minecraft:music_disc_5", 2),
                ],
            )],
            &[],
            &[Owner {
                registry: "minecraft:fruit",
                krate: "mcrs_minecraft_food",
                value: ValueType::Enum("Fruit"),
                constants: Constants::Both,
            }],
        )
        .unwrap();

        assert_eq!(
            files["crates/mcrs_minecraft_food/src/fruit_keys.rs"],
            "mcrs_minecraft_registries::static_registry! {\n\
             \x20   pub enum Fruit;\n\
             \x20   Zebra = \"minecraft:zebra\",\n\
             \x20   Apple = \"minecraft:apple\",\n\
             \x20   MusicDisc5 = \"minecraft:music_disc_5\",\n\
             }\n"
        );
        let module = &files["crates/mcrs_minecraft_food/src/registry_keys.rs"];
        assert!(!module.contains("pub mod "), "{module}");
        assert!(!module.contains("pub use "), "{module}");
        assert!(module.contains("impl Registered for crate::fruit_keys::Fruit {"));
        assert!(files[CATALOG_LIB].contains(
            "&[(\n    mcrs_minecraft_food::registry_keys::FRUIT.location(),\n    Names::Listed(mcrs_minecraft_food::fruit_keys::Fruit::ENTRIES),\n)];\n"
        ));
        assert!(files[CATALOG_MANIFEST].contains("\nmcrs_minecraft_food.workspace = true\n"));
    }

    #[test]
    fn a_registry_is_an_enum_exactly_when_it_is_static_with_entries() {
        let owner = |registry, value| Owner {
            registry,
            krate: "mcrs_minecraft_food",
            value,
            constants: Constants::Both,
        };
        let statics: Statics = &[("minecraft:none", &[]), ("minecraft:block", BLOCK)];
        let data: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];
        for (registry, value) in [
            ("minecraft:none", ValueType::Enum("Fruit")),
            ("minecraft:worldgen/biome", ValueType::Enum("Fruit")),
            ("minecraft:block", ValueType::Marker("Block")),
            ("minecraft:none", ValueType::Reported("Fruit")),
            ("minecraft:worldgen/biome", ValueType::Reported("Fruit")),
        ] {
            assert_refused(owned(statics, data, &[owner(registry, value)]), &[registry]);
        }
    }

    #[test]
    fn a_reported_registry_is_an_empty_enum_with_the_read_keys_and_no_listed_names() {
        let files = owned(
            &[(
                "minecraft:sound_event",
                &[
                    ("minecraft:music.game", 1),
                    ("minecraft:block.stone.break", 0),
                ],
            )],
            &[],
            &[Owner {
                registry: "minecraft:sound_event",
                krate: "mcrs_minecraft_food",
                value: ValueType::Reported("SoundEvent"),
                constants: Constants::Keys,
            }],
        )
        .unwrap();

        let module = &files["crates/mcrs_minecraft_food/src/registry_keys.rs"];
        assert!(module.contains("pub enum SoundEvent {}\n"), "{module}");
        assert_eq!(
            files["crates/mcrs_minecraft_food/src/sound_event_keys.rs"],
            "use mcrs_minecraft_resource::{ResourceKey, rl};\n\
             \n\
             pub const MUSIC_GAME: ResourceKey<'static, crate::registry_keys::SoundEvent> =\n\
             \x20   ResourceKey::new(rl!(\"minecraft:music.game\"));\n"
        );
        assert!(
            files[CATALOG_LIB].contains(
                "mcrs_minecraft_food::registry_keys::SOUND_EVENT.location(),\n    Names::Reported,\n"
            ),
            "{}",
            files[CATALOG_LIB]
        );
    }

    #[test]
    fn two_entries_of_one_variant_name_stop_generation() {
        let result = owned(
            &[(
                "minecraft:fruit",
                &[("minecraft:foo_1_2", 0), ("minecraft:foo_12", 1)],
            )],
            &[],
            &[Owner {
                registry: "minecraft:fruit",
                krate: "mcrs_minecraft_food",
                value: ValueType::Enum("Fruit"),
                constants: Constants::Both,
            }],
        );
        assert_refused(result, &["minecraft:foo_1_2", "minecraft:foo_12", "Foo12"]);
    }

    fn food_key_crate() -> Files {
        let (registries, datapack, names) =
            reports(&[("minecraft:fruit", &[("minecraft:apple", 0)])], &[]);
        let owner = Owner {
            registry: "minecraft:fruit",
            krate: "mcrs_minecraft_food",
            value: ValueType::Enum("Fruit"),
            constants: Constants::Both,
        };
        let crates = Crates {
            key_crates: BTreeSet::from(["mcrs_minecraft_food".to_owned()]),
            ..Crates::default()
        };
        generate(&registries, &datapack, &names, &[owner], &crates, &dirs()).unwrap()
    }

    #[test]
    fn a_key_crate_gets_its_lib_and_the_static_registry_macro_of_its_own_crate() {
        let files = food_key_crate();

        assert_eq!(
            files["crates/mcrs_minecraft_food/src/lib.rs"],
            "#[rustfmt::skip]\n\
             pub mod fruit_keys;\n\
             #[rustfmt::skip]\n\
             pub mod registry_keys;\n"
        );
        assert!(
            files["crates/mcrs_minecraft_food/src/fruit_keys.rs"]
                .starts_with("mcrs_minecraft_static_registry::static_registry! {\n"),
        );
    }

    #[test]
    fn a_source_of_a_key_crate_that_the_generator_no_longer_writes_is_deleted() {
        let root = scratch("keys-key-crate");
        let src = root.join("crates/mcrs_minecraft_food/src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("old.rs"), "").unwrap();

        key_writer::write(&root, &food_key_crate(), &dirs()).unwrap();

        assert!(!src.join("old.rs").exists());
        assert!(src.join("lib.rs").is_file());
    }

    #[test]
    fn an_owner_gets_only_the_constant_files_its_row_asks_for() {
        let data: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];
        let rows = [
            (Constants::None, false, false),
            (Constants::Keys, true, false),
            (Constants::Tags, false, true),
            (Constants::Both, true, true),
        ];
        for (constants, keys, tags) in rows {
            let (registries, datapack, mut names) = reports(&[], data);
            names.tags = BTreeMap::from([(
                "minecraft:worldgen/biome".to_owned(),
                BTreeSet::from(["minecraft:is_ocean".to_owned()]),
            )]);

            let files = generate(
                &registries,
                &datapack,
                &names,
                &food_owns(data, constants),
                &Crates::default(),
                &dirs(),
            )
            .unwrap();

            let held = |module: &str| {
                files.contains_key(&format!("crates/mcrs_minecraft_food/src/{module}.rs"))
            };
            assert_eq!(held("biome_keys"), keys);
            assert_eq!(held("biome_tag_keys"), tags);
            assert!(held("registry_keys"));
        }
    }

    #[test]
    fn a_data_registry_that_no_crate_owns_gets_no_name_and_no_constant_files() {
        let (registries, datapack, mut names) =
            reports(&[], &[("minecraft:worldgen/biome", &["minecraft:plains"])]);
        names.tags = BTreeMap::from([(
            "minecraft:worldgen/biome".to_owned(),
            BTreeSet::from(["minecraft:is_ocean".to_owned()]),
        )]);

        let files = generate(
            &registries,
            &datapack,
            &names,
            &[],
            &Crates::default(),
            &dirs(),
        )
        .map(in_keys_crate)
        .unwrap();

        assert!(!files["src/registry.rs"].contains("BIOME"));
        assert!(!files.contains_key("src/biome.rs"));
        assert!(!files.contains_key("src/biome_tags.rs"));
    }

    #[test]
    fn an_enum_row_without_the_keys_stops_generation() {
        let result = owned(
            &[("minecraft:fruit", &[("minecraft:apple", 0)])],
            &[],
            &[Owner {
                registry: "minecraft:fruit",
                krate: "mcrs_minecraft_food",
                value: ValueType::Enum("Fruit"),
                constants: Constants::Tags,
            }],
        );

        assert_refused(result, &["minecraft:fruit"]);
    }

    #[test]
    fn an_owner_of_an_unknown_registry_stops_generation() {
        let owner = |registry| Owner {
            registry,
            krate: "mcrs_minecraft_biome",
            value: ValueType::Marker("Biome"),
            constants: Constants::Both,
        };
        let data: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];
        assert_refused(
            owned(&[], data, &[owner("minecraft:nothing")]),
            &["minecraft:nothing"],
        );
        assert_refused(
            owned(
                &[],
                data,
                &[
                    owner("minecraft:worldgen/biome"),
                    owner("minecraft:worldgen/biome"),
                ],
            ),
            &["minecraft:worldgen/biome"],
        );
    }

    #[test]
    fn the_catalog_lists_static_registries_in_the_order_of_the_registry_table() {
        let statics: Statics = &[("minecraft:sound_event", BLOCK), ("minecraft:block", BLOCK)];

        let files = generated(statics, &[]).unwrap();
        let catalog = &files[CATALOG_LIB];
        let sound_event = catalog.find("mcrs_minecraft_keys::SOUND_EVENT").unwrap();
        let block = catalog.find("mcrs_minecraft_keys::BLOCK").unwrap();
        assert!(sound_event < block, "{catalog}");
    }

    #[test]
    fn a_static_registry_without_entries_is_listed_and_has_no_module() {
        let files = generated(&[("minecraft:none", &[]), ("minecraft:block", BLOCK)], &[]).unwrap();

        assert!(
            files[CATALOG_LIB].contains("    (mcrs_minecraft_keys::NONE, Names::Listed(&[])),\n")
        );
        assert!(
            files[CATALOG_LIB]
                .contains("    (mcrs_minecraft_keys::BLOCK, Names::Listed(BLOCK_ENTRIES)),\n")
        );
        assert!(!files.contains_key("src/none.rs"));
        assert!(!files.contains_key("src/block.rs"));
    }

    #[test]
    fn an_owner_that_depends_on_the_catalog_is_left_out_of_it() {
        let (registries, datapack, names) = reports(
            &[("minecraft:block", BLOCK)],
            &[("minecraft:chat_type", &["minecraft:chat"])],
        );
        let owner = |registry, value| Owner {
            registry,
            krate: "mcrs_minecraft_game_registries",
            value,
            constants: Constants::Both,
        };
        let crates = Crates {
            above_catalog: BTreeSet::from(["mcrs_minecraft_game_registries".to_owned()]),
            ..Crates::default()
        };

        let files = generate(
            &registries,
            &datapack,
            &names,
            &[owner("minecraft:chat_type", ValueType::Marker("ChatType"))],
            &crates,
            &dirs(),
        )
        .unwrap();
        assert!(files.contains_key(
            "crates/data/registry/mcrs_minecraft_game_registries/src/registry_keys.rs"
        ));
        assert!(!files[CATALOG_LIB].contains("mcrs_minecraft_game_registries"));
        assert!(!files[CATALOG_MANIFEST].contains("mcrs_minecraft_game_registries"));

        assert_refused(
            generate(
                &registries,
                &datapack,
                &names,
                &[owner("minecraft:block", ValueType::Enum("Block"))],
                &crates,
                &dirs(),
            ),
            &["minecraft:block", "mcrs_minecraft_game_registries"],
        );
    }

    #[test]
    fn an_owner_that_lists_its_own_static_registries_is_left_out_of_the_catalog() {
        let (registries, datapack, names) = reports(&[("minecraft:block", BLOCK)], &[]);
        let owner = Owner {
            registry: "minecraft:block",
            krate: "mcrs_minecraft_worldgen_block",
            value: ValueType::Enum("Block"),
            constants: Constants::Both,
        };
        let crates = Crates {
            own_lists: BTreeSet::from(["mcrs_minecraft_worldgen_block".to_owned()]),
            ..Crates::default()
        };

        let mut files =
            generate(&registries, &datapack, &names, &[owner], &crates, &dirs()).unwrap();
        key_writer::format(&mut files).unwrap();
        assert!(!files[CATALOG_LIB].contains("mcrs_minecraft_worldgen_block"));
        assert!(!files[CATALOG_MANIFEST].contains("mcrs_minecraft_worldgen_block"));
        let module = &files["crates/mcrs_minecraft_worldgen_block/src/registry_keys.rs"];
        assert!(
            module.contains("&[(BLOCK.location(), crate::block_keys::Block::ENTRIES)]"),
            "{module}"
        );
    }
}
