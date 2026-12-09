use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::corpus;
use crate::crate_dirs::CrateDirs;
use crate::owner::Owner;

pub const CATALOG_CRATE: &str = "mcrs_minecraft_registry_catalog";

pub fn above_catalog(
    root: &Path,
    owners: &[Owner],
    dirs: &CrateDirs,
) -> Result<BTreeSet<String>, String> {
    let mut above = BTreeSet::new();
    for owner in owners {
        let manifest = root.join(dirs.file(owner.krate, "Cargo.toml")?);
        let text = fs::read_to_string(&manifest).map_err(|error| corpus::io(&manifest, error))?;
        if text
            .lines()
            .any(|line| line.trim_start().starts_with(CATALOG_CRATE))
        {
            above.insert(owner.krate.to_owned());
        }
    }
    Ok(above)
}

pub fn names(reported: bool, entries: &str) -> String {
    if reported {
        "Names::Reported".to_owned()
    } else {
        format!("Names::Listed({entries})")
    }
}

pub fn catalog_file(statics: &[String], lists: &[String]) -> String {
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

pub fn catalog_manifest(static_owners: &BTreeSet<String>) -> String {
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
    use crate::key_fixture::{
        BLOCK, CATALOG_LIB, CATALOG_MANIFEST, Statics, assert_refused, dirs, generated, reports,
    };
    use crate::keys::generate;
    use crate::owner::{Constants, Crates, Owner, ValueType};
    use std::collections::BTreeSet;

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

        let files = generate(&registries, &datapack, &names, &[owner], &crates, &dirs()).unwrap();
        assert!(!files[CATALOG_LIB].contains("mcrs_minecraft_worldgen_block"));
        assert!(!files[CATALOG_MANIFEST].contains("mcrs_minecraft_worldgen_block"));
        let module = &files["crates/mcrs_minecraft_worldgen_block/src/registry_keys.rs"];
        assert!(
            module.contains("&[(BLOCK.location(), crate::block_keys::Block::ENTRIES)]"),
            "{module}"
        );
    }
}
