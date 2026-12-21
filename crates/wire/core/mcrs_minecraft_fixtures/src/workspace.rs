use std::path::PathBuf;

const MARKER: &str = "assets/minecraft/version.json";

pub fn workspace_root() -> Option<PathBuf> {
    let start = std::env::current_dir().ok()?.canonicalize().ok()?;
    start
        .ancestors()
        .find(|directory| directory.join(MARKER).is_file())
        .map(PathBuf::from)
}
