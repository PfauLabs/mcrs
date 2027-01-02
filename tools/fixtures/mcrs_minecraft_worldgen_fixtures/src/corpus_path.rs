use mcrs_minecraft_client_jar as client_jar;
use mcrs_minecraft_dev_machine::workspace_root;
use std::path::PathBuf;

pub fn vanilla_file(path: &str) -> Vec<u8> {
    client_jar::vanilla_file(path).unwrap_or_else(|error| panic!("{error}"))
}

pub fn vanilla_files(directory: &str, extension: &str) -> Vec<String> {
    client_jar::vanilla_files(directory, extension).unwrap_or_else(|error| panic!("{error}"))
}

pub(crate) fn holds_vanilla(directory: &str) -> bool {
    let pack = client_jar::installed_vanilla().unwrap_or_else(|error| panic!("{error}"));
    pack.list(directory).is_ok()
}

pub(crate) fn assets_dir() -> PathBuf {
    workspace_root()
        .unwrap_or_else(|| panic!("the working directory lies inside the workspace"))
        .join("assets")
}

pub(crate) fn corpus_file(relative: &str) -> Option<Vec<u8>> {
    match relative.strip_prefix("minecraft/") {
        Some(below) => client_jar::vanilla_file(below).ok(),
        None => std::fs::read(assets_dir().join(relative)).ok(),
    }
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
