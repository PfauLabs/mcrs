use std::collections::{BTreeMap, BTreeSet};

use crate::constant_name;
use crate::registries;

const UNNAMED_ENTRIES: [(&str, &str); 2] = [
    ("minecraft:loot_table", "minecraft:blocks/"),
    ("minecraft:loot_table", "minecraft:entities/"),
];

const NAMED_ENTRIES: [(&str, &str); 2] = [
    ("minecraft:sound_event", "minecraft:ambient."),
    ("minecraft:sound_event", "minecraft:music."),
];

const TYPED_READERS: [&str; 2] = [
    "minecraft:command_argument_type",
    "minecraft:creative_mode_tab",
];

pub fn has_typed_reader(registry: &str) -> bool {
    TYPED_READERS.contains(&registry)
}

pub fn definition_text(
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

pub fn static_names_module(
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

pub fn name_list(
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

pub fn enum_module(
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

pub fn reported_keys(
    registry: &str,
    value: Option<&str>,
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

pub fn nameable(registry: &str, entries: &BTreeSet<String>) -> BTreeSet<String> {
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

pub fn named_constants(
    registry: &str,
    value: Option<&str>,
    key: &str,
    names: &BTreeSet<String>,
) -> Result<String, String> {
    let ty = value.map_or_else(
        || "ResourceLocation<'static>".to_owned(),
        |value| format!("{key}<'static, {value}>"),
    );
    let import = if value.is_some() {
        key
    } else {
        "ResourceLocation"
    };
    let mut out = format!("use mcrs_minecraft_resource::{{{import}, rl}};\n\n");
    for (constant, name) in
        constant_name::constants(registry, names.iter().map(String::as_str), &[])?
    {
        let init = match value {
            Some(_) => format!("{key}::new(rl!(\"{name}\"))"),
            None => format!("rl!(\"{name}\")"),
        };
        out.push_str(&format!("pub const {constant}: {ty} = {init};\n"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::key_fixture::{
        BLOCK, CATALOG_LIB, CATALOG_MANIFEST, Data, Statics, assert_refused, constants, dirs,
        food_owns, generated, in_food_crate, in_keys_crate, reports,
    };
    use crate::keys::{Files, generate};
    use crate::owner::{Constants, Crates};

    #[test]
    fn static_constants_follow_protocol_ids() {
        let entries: &[(&str, u16)] = &[
            ("minecraft:zebra", 0),
            ("minecraft:apple", 1),
            ("minecraft:mango", 2),
        ];
        let files = generated(
            &[
                ("minecraft:creative_mode_tab", entries),
                ("minecraft:fruit", entries),
            ],
            &[],
        )
        .unwrap();

        assert_eq!(
            constants(&files, "src/creative_mode_tab.rs"),
            ["ZEBRA", "APPLE", "MANGO"]
        );
        assert!(files[CATALOG_LIB].contains(
            "const FRUIT_ENTRIES: &[ResourceLocation<'static>] = &[\n\
             \x20   rl!(\"minecraft:zebra\"),\n\
             \x20   rl!(\"minecraft:apple\"),\n\
             \x20   rl!(\"minecraft:mango\"),\n\
             ];\n"
        ));
    }

    #[test]
    fn loot_tables_of_blocks_and_entities_get_no_constants() {
        let files = generated(
            &[],
            &[(
                "minecraft:loot_table",
                &[
                    "minecraft:blocks/stone",
                    "minecraft:chests/simple_dungeon",
                    "minecraft:entities/zombie",
                    "minecraft:gameplay/fishing",
                ],
            )],
        )
        .unwrap();

        assert_eq!(
            constants(&files, "src/loot_table_keys.rs"),
            ["CHESTS_SIMPLE_DUNGEON", "GAMEPLAY_FISHING"]
        );
    }

    #[test]
    fn loot_tables_of_only_blocks_get_no_module() {
        let files = generated(
            &[],
            &[("minecraft:loot_table", &["minecraft:blocks/stone"])],
        )
        .unwrap();

        assert!(!files.contains_key("src/loot_table_keys.rs"));
        assert!(files["src/registry_keys.rs"].contains("pub const LOOT_TABLE: RegistryKey<"));
    }

    #[test]
    fn a_registry_without_entries_gets_its_name_and_no_constants() {
        let files = generated(
            &[],
            &[
                ("minecraft:item_modifier", &[]),
                ("minecraft:worldgen/biome", &["minecraft:plains"]),
            ],
        )
        .unwrap();

        assert!(files["src/registry_keys.rs"].contains("pub const ITEM_MODIFIER: RegistryKey<"));
        assert!(!files.contains_key("src/item_modifier_keys.rs"));
        assert!(files.contains_key("src/biome_keys.rs"));
    }

    #[test]
    fn recipe_and_advancement_get_no_constants() {
        let files = generated(
            &[],
            &[
                ("minecraft:advancement", &["minecraft:story/root"]),
                ("minecraft:recipe", &["minecraft:stick"]),
                ("minecraft:worldgen/biome", &["minecraft:plains"]),
            ],
        )
        .unwrap();

        assert!(files["src/registry_keys.rs"].contains("pub const ADVANCEMENT: RegistryKey<"));
        assert!(files["src/registry_keys.rs"].contains("pub const RECIPE: RegistryKey<"));
        assert!(!files.contains_key("src/advancement_keys.rs"));
        assert!(!files.contains_key("src/recipe_keys.rs"));
        assert!(files.contains_key("src/biome_keys.rs"));
    }

    fn generated_with_tags(
        statics: Statics,
        data: Data,
        tags: &[(&str, &[&str])],
    ) -> Result<Files, String> {
        let (registries, datapack, mut names) = reports(statics, data);
        names.tags = tags
            .iter()
            .map(|(registry, tags)| {
                (
                    (*registry).to_owned(),
                    tags.iter().map(|tag| (*tag).to_owned()).collect(),
                )
            })
            .collect();
        generate(
            &registries,
            &datapack,
            &names,
            &food_owns(data, Constants::Both),
            &Crates::default(),
            &dirs(),
        )
        .map(in_keys_crate)
        .map(in_food_crate)
    }

    #[test]
    fn a_registry_without_tags_gets_no_tag_module() {
        let files = generated_with_tags(
            &[("minecraft:block", BLOCK)],
            &[("minecraft:worldgen/biome", &["minecraft:plains"])],
            &[
                ("minecraft:block", &["minecraft:logs"]),
                ("minecraft:worldgen/biome", &[]),
            ],
        )
        .unwrap();

        assert_eq!(
            files.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                CATALOG_MANIFEST,
                CATALOG_LIB,
                "src/biome_keys.rs",
                "src/lib.rs",
                "src/registry.rs",
                "src/registry_keys.rs"
            ]
        );
        assert!(!files["src/lib.rs"].contains("block_tags"));
    }

    #[test]
    fn tag_constants_sort_by_name() {
        let files = generated_with_tags(
            &[],
            &[("minecraft:worldgen/biome", &["minecraft:plains"])],
            &[(
                "minecraft:worldgen/biome",
                &[
                    "minecraft:is_ocean",
                    "minecraft:has_structure/village",
                    "minecraft:allows_surface_slime_spawns",
                ],
            )],
        )
        .unwrap();

        assert_eq!(
            constants(&files, "src/biome_tag_keys.rs"),
            [
                "ALLOWS_SURFACE_SLIME_SPAWNS",
                "HAS_STRUCTURE_VILLAGE",
                "IS_OCEAN"
            ]
        );
        assert!(
            files["src/biome_tag_keys.rs"]
                .contains("TagKey::new(rl!(\"minecraft:has_structure/village\"))"),
            "{}",
            files["src/biome_tag_keys.rs"]
        );
    }

    #[test]
    fn tags_that_cannot_be_named_stop_generation() {
        let biome: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];
        assert_refused(
            generated_with_tags(&[], biome, &[("minecraft:item", &["minecraft:logs"])]),
            &["minecraft:item"],
        );
        assert_refused(
            generated_with_tags(
                &[],
                biome,
                &[(
                    "minecraft:worldgen/biome",
                    &["minecraft:a/b", "minecraft:a_b"],
                )],
            ),
            &["minecraft:a/b", "minecraft:a_b"],
        );
        assert_refused(
            generated_with_tags(
                &[],
                &[
                    ("minecraft:biome", &["minecraft:x"]),
                    ("minecraft:biome_tags", &["minecraft:x"]),
                ],
                &[("minecraft:biome", &["minecraft:logs"])],
            ),
            &["minecraft:biome", "minecraft:biome_tags", "biome_tags"],
        );
    }

    fn tag_file<R>(
        registry: mcrs_minecraft_resource::RegistryKey<R>,
        tag: mcrs_minecraft_resource::TagKey<'static, R>,
    ) -> String {
        let location = tag.location();
        format!(
            "{}/tags/{}/{}.json",
            location.namespace(),
            registry.path(),
            location.path()
        )
    }

    #[test]
    fn generated_tags_name_their_shipped_files() {
        use mcrs_minecraft_block_key::{block_tag_keys, registry_keys::BLOCK};
        use mcrs_minecraft_item_key::{item_tag_keys, registry_keys::ITEM};
        use mcrs_minecraft_worldgen_key::{biome_tag_keys, registry_keys::BIOME};

        let vanilla =
            mcrs_minecraft_client_jar::vanilla_dir().expect("the vanilla data pack is installed");
        let rows = [
            (
                tag_file(BLOCK, block_tag_keys::MINEABLE_PICKAXE),
                "minecraft/tags/block/mineable/pickaxe.json",
            ),
            (
                tag_file(BLOCK, block_tag_keys::LOGS),
                "minecraft/tags/block/logs.json",
            ),
            (
                tag_file(ITEM, item_tag_keys::LOGS),
                "minecraft/tags/item/logs.json",
            ),
            (
                tag_file(BIOME, biome_tag_keys::IS_OCEAN),
                "minecraft/tags/worldgen/biome/is_ocean.json",
            ),
        ];
        for (asset_path, expected) in rows {
            assert_eq!(asset_path, expected);
            let file = vanilla.join(
                asset_path
                    .strip_prefix("minecraft/")
                    .expect("a tag of the minecraft namespace"),
            );
            assert!(file.is_file(), "{} is not shipped", file.display());
        }
    }
}
