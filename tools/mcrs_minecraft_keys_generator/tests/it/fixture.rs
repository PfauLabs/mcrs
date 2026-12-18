use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use mcrs_minecraft_reports::{Datapack, Names, registries};

use mcrs_minecraft_keys_generator::key_writer;
use mcrs_minecraft_keys_generator::keys::{Constants, Crates, Owner, ValueType};
use mcrs_minecraft_keys_generator::keys::{Files, generate};
use mcrs_minecraft_keys_generator::{CrateDirs, KeysError};

pub type Statics<'a> = &'a [(&'a str, &'a [(&'a str, u16)])];

pub type Data<'a> = &'a [(&'a str, &'a [&'a str])];

pub type Reports = (registries::Report, Datapack, Names);

pub type Refusal<'a> = (Statics<'a>, Data<'a>, &'a [&'a str]);

pub const BLOCK: &[(&str, u16)] = &[("minecraft:air", 0), ("minecraft:stone", 1)];

pub fn reports(statics: Statics, data: Data) -> Reports {
    let mut flags = Vec::new();
    let mut report = Vec::new();
    for (index, (registry, entries)) in statics.iter().enumerate() {
        flags.push(format!(
            r#""{registry}": {{"elements": false, "stable": true, "tags": false}}"#
        ));
        let entries: Vec<String> = entries
            .iter()
            .map(|(name, id)| format!(r#""{name}": {{"protocol_id": {id}}}"#))
            .collect();
        report.push(format!(
            r#""{registry}": {{"protocol_id": {index}, "entries": {{{}}}}}"#,
            entries.join(", ")
        ));
    }
    for (registry, _) in data {
        flags.push(format!(
            r#""{registry}": {{"elements": true, "stable": true, "tags": false}}"#
        ));
    }
    let datapack = format!(
        r#"{{"others": {{}}, "registries": {{{}}}}}"#,
        flags.join(", ")
    );
    let names = Names {
        entries: data
            .iter()
            .map(|(registry, names)| {
                (
                    (*registry).to_owned(),
                    names.iter().map(|name| (*name).to_owned()).collect(),
                )
            })
            .collect(),
        tags: BTreeMap::new(),
    };
    (
        serde_json::from_str(&format!("{{{}}}", report.join(", "))).unwrap(),
        serde_json::from_str(&datapack).unwrap(),
        names,
    )
}

pub fn dirs() -> CrateDirs {
    [
        (
            "mcrs_minecraft_biome",
            "crates/data/worldgen/mcrs_minecraft_biome",
        ),
        ("mcrs_minecraft_food", "crates/mcrs_minecraft_food"),
        (
            "mcrs_minecraft_game_registries",
            "crates/data/registry/mcrs_minecraft_game_registries",
        ),
        ("mcrs_minecraft_gone", "crates/mcrs_minecraft_gone"),
        (
            "mcrs_minecraft_keys",
            "crates/data/registry/mcrs_minecraft_keys",
        ),
        (
            "mcrs_minecraft_registry_catalog",
            "crates/data/registry/mcrs_minecraft_registry_catalog",
        ),
        (
            "mcrs_minecraft_worldgen_block",
            "crates/mcrs_minecraft_worldgen_block",
        ),
    ]
    .into_iter()
    .map(|(krate, dir)| (krate.to_owned(), dir.to_owned()))
    .collect()
}

pub const CATALOG_LIB: &str = "crates/data/registry/mcrs_minecraft_registry_catalog/src/lib.rs";

pub const CATALOG_MANIFEST: &str =
    "crates/data/registry/mcrs_minecraft_registry_catalog/Cargo.toml";

pub fn in_keys_crate(files: Files) -> Files {
    files
        .into_iter()
        .map(
            |(path, text)| match path.strip_prefix("crates/data/registry/mcrs_minecraft_keys/") {
                Some(path) => (path.to_owned(), text),
                None => (path, text),
            },
        )
        .collect()
}

pub fn in_food_crate(files: Files) -> Files {
    files
        .into_iter()
        .map(
            |(path, text)| match path.strip_prefix("crates/mcrs_minecraft_food/") {
                Some(path) => (path.to_owned(), text),
                None => (path, text),
            },
        )
        .collect()
}

pub fn food_owns(data: Data, constants: Constants) -> Vec<Owner> {
    data.iter()
        .map(|(registry, _)| Owner {
            registry: Box::leak((*registry).to_owned().into_boxed_str()),
            krate: "mcrs_minecraft_food",
            value: ValueType::Marker("Thing"),
            constants,
        })
        .collect()
}

pub fn without_header(mut files: Files) -> Files {
    for text in files.values_mut() {
        if let Some(body) = text.strip_prefix(key_writer::GENERATED_HEADER) {
            *text = body.to_owned();
        }
    }
    files
}

pub fn owned(statics: Statics, data: Data, owners: &[Owner]) -> Result<Files, KeysError> {
    let (registries, datapack, names) = reports(statics, data);
    generate(
        &registries,
        &datapack,
        &names,
        owners,
        &Crates::default(),
        &dirs(),
    )
    .and_then(|mut files| key_writer::format(&mut files).map(|()| without_header(files)))
    .map(in_keys_crate)
}

pub fn generated(statics: Statics, data: Data) -> Result<Files, KeysError> {
    owned(statics, data, &food_owns(data, Constants::Both)).map(in_food_crate)
}

pub fn constants(files: &Files, path: &str) -> Vec<String> {
    files[path]
        .lines()
        .filter_map(|line| {
            line.strip_prefix("pub const ")
                .and_then(|line| line.split_once(':'))
                .or_else(|| line.strip_prefix("    ")?.split_once(" = \""))
        })
        .map(|(name, _)| name.to_owned())
        .filter(|name| name != "ENTRIES")
        .collect()
}

pub fn assert_refused(result: Result<Files, KeysError>, expected: &[&str]) {
    let error = result.unwrap_err().to_string();
    for name in expected {
        assert!(error.contains(name), "{error:?} should name {name}");
    }
}

pub fn scratch(name: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "mcrs_keys_generator-{}-{}-{name}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}
