use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::crate_dirs::CrateDirs;
use crate::error::KeysError;
use crate::keys::Files;
use crate::target::{CATALOG_CRATE, KEYS_CRATE};

pub fn format(files: &mut Files) -> Result<(), KeysError> {
    for (path, text) in files {
        if path.ends_with(".rs") {
            *text = format!("{GENERATED_HEADER}{}", rustfmt(path, text)?);
        }
    }
    Ok(())
}

pub fn write(root: &Path, files: &Files, dirs: &CrateDirs) -> Result<(), KeysError> {
    let changed: Vec<(&String, &String)> = files
        .iter()
        .filter(|(path, text)| !holds(root, path, text))
        .collect();
    for (path, text) in &changed {
        let full = root.join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(|source| KeysError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        fs::write(&full, text).map_err(|source| KeysError::Io {
            path: full.clone(),
            source,
        })?;
    }

    let stale = stale(root, files, dirs)?;
    for path in &stale {
        let full = root.join(path);
        fs::remove_file(&full).map_err(|source| KeysError::Io {
            path: full.clone(),
            source,
        })?;
        println!("deleted {path}");
    }
    println!("keys: {} written, {} deleted", changed.len(), stale.len());
    let undeclared = undeclared(root, files, dirs)?;
    if undeclared.is_empty() {
        Ok(())
    } else {
        Err(KeysError::Undeclared(undeclared))
    }
}

fn undeclared(root: &Path, files: &Files, dirs: &CrateDirs) -> Result<Vec<String>, KeysError> {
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
            let text = fs::read_to_string(&full).map_err(|source| KeysError::Io {
                path: full.clone(),
                source,
            })?;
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
    let Some(body) = held.strip_prefix(GENERATED_HEADER) else {
        return false;
    };
    let wanted = text.strip_prefix(GENERATED_HEADER).unwrap_or(text);
    rustfmt(path, &unskipped(body)).is_ok_and(|formatted| formatted == unskipped(wanted))
}

fn unskipped(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| line.trim_end() != "#[rustfmt::skip]")
        .collect()
}

fn stale(root: &Path, files: &Files, dirs: &CrateDirs) -> Result<Vec<String>, KeysError> {
    let mut on_disk = Vec::new();
    for lib in files.keys().filter(|path| path.ends_with("/src/lib.rs")) {
        let dir = root.join(lib.trim_end_matches("/lib.rs"));
        if dir.is_dir() {
            files_below(root, &dir, &mut on_disk)?;
        }
    }
    for sources in dirs.sources() {
        let src = root.join(sources);
        let Ok(sources) = fs::read_dir(&src) else {
            continue;
        };
        for source in sources {
            let path = source
                .map_err(|source| KeysError::Io {
                    path: src.clone(),
                    source,
                })?
                .path();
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

fn files_below(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), KeysError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(source) => {
            return Err(KeysError::Io {
                path: dir.to_path_buf(),
                source,
            });
        }
    };
    for entry in entries {
        let entry = entry.map_err(|source| KeysError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if entry
            .file_type()
            .map_err(|source| KeysError::Io {
                path: path.clone(),
                source,
            })?
            .is_dir()
        {
            files_below(root, &path, out)?;
        } else {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            out.push(
                relative
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/"),
            );
        }
    }
    Ok(())
}

pub const GENERATED_HEADER: &str = "// @generated by mcrs_minecraft_keys_generator; do not edit.\n";

fn rustfmt(path: &str, text: &str) -> Result<String, KeysError> {
    use std::io::Write;

    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| rustfmt_io(path, source))?;
    let written = child
        .stdin
        .take()
        .ok_or_else(|| KeysError::RustfmtNoStdin {
            path: path.to_owned(),
        })
        .and_then(|mut stdin| {
            stdin
                .write_all(text.as_bytes())
                .map_err(|source| rustfmt_io(path, source))
        });
    let output = child
        .wait_with_output()
        .map_err(|source| rustfmt_io(path, source))?;
    written?;
    if !output.status.success() {
        return Err(KeysError::RustfmtFailed {
            path: path.to_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    String::from_utf8(output.stdout).map_err(|source| KeysError::RustfmtOutput {
        path: path.to_owned(),
        source,
    })
}

fn rustfmt_io(path: &str, source: std::io::Error) -> KeysError {
    KeysError::Rustfmt {
        path: path.to_owned(),
        source,
    }
}
