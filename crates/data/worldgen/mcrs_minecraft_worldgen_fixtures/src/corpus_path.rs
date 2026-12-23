use mcrs_minecraft_fixtures::workspace_root;
use std::path::{Path, PathBuf};

pub fn vanilla_dir() -> &'static Path {
    mcrs_minecraft_client_jar::vanilla_dir().unwrap_or_else(|error| panic!("{error}"))
}

pub fn assets_dir() -> PathBuf {
    workspace_root()
        .unwrap_or_else(|| panic!("the working directory lies inside the workspace"))
        .join("assets")
}

pub(crate) fn corpus_path(relative: &str) -> PathBuf {
    match Path::new(relative).strip_prefix("minecraft").ok() {
        Some(below) => vanilla_dir().join(below),
        None => assets_dir().join(relative),
    }
}

pub fn worldgen_dir() -> PathBuf {
    vanilla_dir().join("worldgen")
}

pub fn packs() -> Vec<PathBuf> {
    let Ok(listing) = std::fs::read_dir(assets_dir().join("mcrs/datapacks")) else {
        return Vec::new();
    };
    let mut packs: Vec<PathBuf> = listing
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    packs.sort();
    packs
}
