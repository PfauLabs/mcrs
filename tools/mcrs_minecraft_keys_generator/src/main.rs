use mcrs_minecraft_dev_machine::workspace_root;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use mcrs_minecraft_keys_generator::keys::{Crates, Owner};
use mcrs_minecraft_keys_generator::{
    CATALOG_CRATE, CrateDirs, KeysError, SHAPES, environment_attributes, game_rules, key_writer,
    keys, potions,
};
use mcrs_minecraft_reports::{Datapack, Names, registries};

mod owners;

const REPORTS: &str = "assets/mcrs/reports";
const NAMES_FILE: &str = "names.json";

fn main() {
    let Some(root) = workspace_root() else {
        eprintln!("error: the working directory lies outside the workspace");
        std::process::exit(1);
    };
    if let Err(error) = write_keys(&root) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn keys_files(root: &Path, dirs: &CrateDirs) -> Result<keys::Files, KeysError> {
    let stored = root.join(REPORTS);
    let names = Names::read(&stored.join(NAMES_FILE))?;
    let registries = registries::read(&stored.join("registries.json"))?;
    let crates = Crates {
        above_catalog: above_catalog(root, owners::OWNERS, dirs)?,
        own_lists: owners::OWN_LISTS
            .iter()
            .map(|krate| (*krate).to_owned())
            .collect(),
        key_crates: owners::KEY_CRATES
            .iter()
            .map(|krate| (*krate).to_owned())
            .collect(),
    };
    let mut files = keys::generate(
        &registries,
        &Datapack::read(&stored)?,
        &names,
        owners::OWNERS,
        &crates,
        dirs,
    )?;
    let native = read_text(root)?;
    mcrs_minecraft_keys_generator::add_key_files(
        &mut files,
        &mcrs_minecraft_keys_generator::native_shapes(root, &native, &registries)?,
        &registries,
        &names,
        dirs,
    )?;
    let protocols = mcrs_minecraft_keys_generator::historical_protocols(root, dirs)?;
    mcrs_minecraft_keys_generator::add_historical_file(
        &mut files,
        root,
        &registries,
        &native,
        &protocols,
        dirs,
    )?;
    mcrs_minecraft_keys_generator::add_history(
        &mut files,
        owners::OWNERS,
        &registries,
        &mcrs_minecraft_keys_generator::protocol_registries(root)?,
        dirs,
    )?;
    let appended = [
        AppendedImpl {
            registry: potions::POTION,
            definitions: potions::POTION_DEFINITIONS,
            enum_file: potions::POTION_ENUM_FILE,
            implementation: potions::potion_effects_impl,
        },
        AppendedImpl {
            registry: potions::MOB_EFFECT,
            definitions: potions::EFFECT_DEFINITIONS,
            enum_file: potions::EFFECT_ENUM_FILE,
            implementation: potions::effect_colors_impl,
        },
    ];
    for appended in appended {
        let json = definitions_json(root, &registries, appended.registry, appended.definitions)?;
        let source = files
            .get_mut(appended.enum_file)
            .ok_or_else(|| KeysError::NotGenerated {
                file: appended.enum_file.to_owned(),
            })?;
        source.push_str(&(appended.implementation)(&json)?);
    }
    let json = definitions_json(
        root,
        &registries,
        game_rules::REGISTRY,
        game_rules::DEFINITIONS,
    )?;
    files.insert(
        game_rules::DEFINITION_FILE.to_owned(),
        game_rules::definition_impl(&json)?,
    );
    let path = root.join(environment_attributes::DEFINITIONS);
    let json = fs::read_to_string(&path).map_err(|source| KeysError::Io { path, source })?;
    files.insert(
        environment_attributes::TABLE_FILE.to_owned(),
        environment_attributes::table_impl(&registries, &json)?,
    );
    Ok(files)
}

fn above_catalog(
    root: &Path,
    owners: &[Owner],
    dirs: &CrateDirs,
) -> Result<BTreeSet<String>, KeysError> {
    let mut above = BTreeSet::new();
    for owner in owners {
        let manifest = root.join(dirs.file(owner.krate, "Cargo.toml")?);
        let text = fs::read_to_string(&manifest).map_err(|source| KeysError::Io {
            path: manifest.clone(),
            source,
        })?;
        if text
            .lines()
            .any(|line| line.trim_start().starts_with(CATALOG_CRATE))
        {
            above.insert(owner.krate.to_owned());
        }
    }
    Ok(above)
}

fn read_text(root: &Path) -> Result<String, KeysError> {
    let path = root.join(SHAPES);
    fs::read_to_string(&path).map_err(|source| KeysError::Io { path, source })
}

fn definitions_json(
    root: &Path,
    registries: &registries::Report,
    registry: &str,
    definitions: &str,
) -> Result<String, KeysError> {
    let path = root.join(definitions);
    let json = fs::read_to_string(&path).map_err(|source| KeysError::Io { path, source })?;
    registries::check_definition_keys(registries, registry, definitions, &json)?;
    Ok(json)
}

struct AppendedImpl {
    registry: &'static str,
    definitions: &'static str,
    enum_file: &'static str,
    implementation: fn(&str) -> Result<String, KeysError>,
}

fn write_keys(root: &Path) -> Result<(), KeysError> {
    let dirs = CrateDirs::read(root)?;
    let mut files = keys_files(root, &dirs)?;
    key_writer::format(&mut files)?;
    key_writer::write(root, &files, &dirs)
}
