#![expect(
    clippy::unwrap_used,
    reason = "a build script has no caller to return an error to"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "a build script reads the variables cargo sets for it"
)]

use std::fmt::Write as _;
use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    match std::env::var_os("MCRS_WORKSPACE_ROOT") {
        Some(root) => PathBuf::from(root),
        None => PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default())
            .join("../../../.."),
    }
}

const FOLDERS: [&str; 4] = ["entity", "animations", "geometry", "render_controllers"];

fn main() {
    let root = workspace_root().join("assets/mcrs/entity");
    let mut files = Vec::new();
    for folder in FOLDERS {
        let directory = root.join(folder);
        println!("cargo::rerun-if-changed={}", directory.display());
        for entry in std::fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            if path
                .extension()
                .is_some_and(|extension| extension == "json")
            {
                let name = path.file_name().unwrap().to_str().unwrap().to_owned();
                files.push((format!("{folder}/{name}"), path));
            }
        }
    }
    files.sort();
    let mut source = format!(
        "pub const REPOSITORY_PACK: [(&str, &str); {}] = [\n",
        files.len()
    );
    for (name, path) in &files {
        writeln!(
            source,
            "    ({name:?}, include_str!({:?})),",
            path.display().to_string()
        )
        .unwrap();
    }
    source.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("repository_pack.rs");
    std::fs::write(out, source).unwrap();
}
