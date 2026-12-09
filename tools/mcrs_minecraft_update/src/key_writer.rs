use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::corpus;
use crate::crate_dirs::CrateDirs;
use crate::keys::Files;
use crate::target::{CATALOG_CRATE, KEYS_CRATE};

pub fn format(files: &mut Files) -> Result<(), String> {
    for (path, text) in files {
        if path.ends_with(".rs") {
            *text = rustfmt(path, text)?;
        }
    }
    Ok(())
}

pub fn write(root: &Path, files: &Files, dirs: &CrateDirs) -> Result<(), String> {
    let mut written = 0;
    for (path, text) in files {
        if !holds(root, path, text) {
            written += usize::from(corpus::write_if_changed(root, path, text.as_bytes())?);
        }
    }

    let stale = stale(root, files, dirs)?;
    for path in &stale {
        let full = root.join(path);
        fs::remove_file(&full).map_err(|error| corpus::io(&full, error))?;
        println!("deleted {path}");
    }
    println!("keys: {written} written, {} deleted", stale.len());
    let undeclared = undeclared(root, files, dirs)?;
    if undeclared.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "an owning crate does not declare a key module it holds:\n{}",
            undeclared.join("\n")
        ))
    }
}

fn undeclared(root: &Path, files: &Files, dirs: &CrateDirs) -> Result<Vec<String>, String> {
    let mut missing = Vec::new();
    let mut libs: BTreeMap<String, String> = BTreeMap::new();
    for path in files.keys() {
        let Some((krate, module)) = owned_module(path, dirs) else {
            continue;
        };
        let lib = dirs.source(krate, "lib")?;
        let text = if let Some(text) = libs.get(&lib) {
            text
        } else {
            let full = root.join(&lib);
            let text = fs::read_to_string(&full).map_err(|error| corpus::io(&full, error))?;
            libs.entry(lib.clone()).or_insert(text)
        };
        let declaration = format!("pub mod {module};");
        if !text.lines().any(|line| line.trim() == declaration) {
            missing.push(format!("{lib}: add `{declaration}`"));
        }
    }
    Ok(missing)
}

fn owned_module<'a>(path: &'a str, dirs: &'a CrateDirs) -> Option<(&'a str, &'a str)> {
    let (krate, file) = dirs.owner_of(path)?;
    let module = file.strip_suffix(".rs")?;
    let owned = krate != KEYS_CRATE && krate != CATALOG_CRATE;
    (owned && !module.contains('/') && module.ends_with("_keys")).then_some((krate, module))
}

fn holds(root: &Path, path: &str, text: &str) -> bool {
    let Ok(held) = fs::read_to_string(root.join(path)) else {
        return false;
    };
    if held == text {
        return true;
    }
    if !path.ends_with(".rs") {
        return false;
    }
    rustfmt(path, &unskipped(&held)).is_ok_and(|formatted| formatted == unskipped(text))
}

fn unskipped(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| line.trim_end() != "#[rustfmt::skip]")
        .collect()
}

fn stale(root: &Path, files: &Files, dirs: &CrateDirs) -> Result<Vec<String>, String> {
    let mut on_disk = Vec::new();
    for lib in files.keys().filter(|path| path.ends_with("/src/lib.rs")) {
        let dir = root.join(lib.trim_end_matches("/lib.rs"));
        if dir.is_dir() {
            corpus::files_below(root, &dir, &mut on_disk)?;
        }
    }
    for sources in dirs.sources() {
        let src = root.join(sources);
        let Ok(sources) = fs::read_dir(&src) else {
            continue;
        };
        for source in sources {
            let path = source.map_err(|error| corpus::io(&src, error))?.path();
            let generated = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with("_keys.rs"));
            if let (true, Ok(relative)) = (generated, path.strip_prefix(root)) {
                on_disk.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    on_disk.retain(|path| path.ends_with(".rs") && !files.contains_key(path));
    on_disk.sort();
    on_disk.dedup();
    Ok(on_disk)
}

fn rustfmt(path: &str, text: &str) -> Result<String, String> {
    use std::io::Write;

    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{path}: rustfmt: {error}"))?;
    let written = child
        .stdin
        .take()
        .ok_or_else(|| format!("{path}: rustfmt has no stdin"))
        .and_then(|mut stdin| {
            stdin
                .write_all(text.as_bytes())
                .map_err(|error| format!("{path}: rustfmt: {error}"))
        });
    let output = child
        .wait_with_output()
        .map_err(|error| format!("{path}: rustfmt: {error}"))?;
    written?;
    if !output.status.success() {
        return Err(format!(
            "{path}: rustfmt failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| format!("{path}: rustfmt: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_fixture::{BLOCK, dirs, reports};
    use crate::keys::{Files, generate};
    use crate::owner::Crates;
    use crate::testing::scratch;
    use std::fs;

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

        let error = write(&root, &files, &dirs()).unwrap_err();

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
        format(&mut files).unwrap();
        let tabs = "crates/data/registry/mcrs_minecraft_keys/src/creative_mode_tab.rs";
        let unformatted = files[tabs].replace("&[AIR, STONE]", "&[\n    AIR,\n    STONE,\n]");
        let unformatted = format!("#[rustfmt::skip]\n{unformatted}");
        fs::write(root.join(tabs), &unformatted).unwrap();

        write(&root, &files, &dirs()).unwrap();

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
}
