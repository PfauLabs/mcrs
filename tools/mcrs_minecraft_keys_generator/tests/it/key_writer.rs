use std::fs;

use mcrs_minecraft_keys_generator::key_writer;
use mcrs_minecraft_keys_generator::keys::Crates;
use mcrs_minecraft_keys_generator::keys::{Files, generate};

use crate::fixture::{BLOCK, dirs, reports, scratch};

#[test]
fn an_owner_whose_lib_misses_a_key_module_is_named() {
    let root = scratch("keys-undeclared");
    let src = root.join("crates/data/worldgen/mcrs_minecraft_biome/src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("lib.rs"), "pub mod registry_keys;\n").unwrap();
    let files = Files::from([
        (
            "crates/data/worldgen/mcrs_minecraft_biome/src/registry_keys.rs".to_owned(),
            String::new(),
        ),
        (
            "crates/data/worldgen/mcrs_minecraft_biome/src/biome_keys.rs".to_owned(),
            String::new(),
        ),
    ]);

    let error = key_writer::write(&root, &files, &dirs())
        .unwrap_err()
        .to_string();

    assert!(
        error.contains(
            "crates/data/worldgen/mcrs_minecraft_biome/src/lib.rs: add `pub mod biome_keys;`"
        ),
        "{error}"
    );
    assert!(!error.contains("registry_keys"), "{error}");
}

#[test]
fn writing_replaces_changed_files_and_deletes_stale_sources() {
    let root = scratch("keys-write");
    let keys = root.join("crates/data/registry/mcrs_minecraft_keys");
    let owner = root.join("crates/mcrs_minecraft_gone/src");
    fs::create_dir_all(keys.join("src")).unwrap();
    fs::create_dir_all(&owner).unwrap();
    fs::write(keys.join("Cargo.toml"), "[package]\n").unwrap();
    fs::write(keys.join("src/stale.rs"), "old").unwrap();
    fs::write(keys.join("src/notes.txt"), "kept").unwrap();
    fs::write(keys.join("src/lib.rs"), "old").unwrap();
    fs::write(owner.join("registry_keys.rs"), "").unwrap();
    fs::write(owner.join("gone_keys.rs"), "").unwrap();
    let (registries, datapack, names) = reports(&[("minecraft:creative_mode_tab", BLOCK)], &[]);
    let mut files = generate(
        &registries,
        &datapack,
        &names,
        &[],
        &Crates::default(),
        &dirs(),
    )
    .unwrap();
    key_writer::format(&mut files).unwrap();
    let tabs = "crates/data/registry/mcrs_minecraft_keys/src/creative_mode_tab.rs";
    let unformatted = files[tabs].replace("&[AIR, STONE]", "&[\n    AIR,\n    STONE,\n]");
    let unformatted = unformatted.replacen(
        key_writer::GENERATED_HEADER,
        &format!("{}#[rustfmt::skip]\n", key_writer::GENERATED_HEADER),
        1,
    );
    fs::write(root.join(tabs), &unformatted).unwrap();

    key_writer::write(&root, &files, &dirs()).unwrap();

    for (path, text) in files.iter().filter(|(path, _)| *path != tabs) {
        assert_eq!(
            &fs::read_to_string(root.join(path)).unwrap(),
            text,
            "{path}"
        );
    }
    assert_eq!(fs::read_to_string(root.join(tabs)).unwrap(), unformatted);
    assert!(!keys.join("src/stale.rs").exists());
    assert!(!owner.join("registry_keys.rs").exists());
    assert!(!owner.join("gone_keys.rs").exists());
    assert_eq!(
        fs::read_to_string(keys.join("src/notes.txt")).unwrap(),
        "kept"
    );
    assert_eq!(
        fs::read_to_string(keys.join("Cargo.toml")).unwrap(),
        "[package]\n"
    );
}
