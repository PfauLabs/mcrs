use std::path::PathBuf;

#[expect(
    clippy::disallowed_methods,
    reason = "cargo sets these variables for every test and tool process, and a compile-time read would tie the crate to one checkout"
)]
fn cargo_path(name: &str) -> PathBuf {
    std::env::var_os(name).map_or_else(
        || panic!("{name} is not set; run through cargo"),
        PathBuf::from,
    )
}

pub fn workspace_root() -> PathBuf {
    cargo_path("MCRS_WORKSPACE_ROOT")
}

pub fn manifest_dir() -> PathBuf {
    cargo_path("CARGO_MANIFEST_DIR")
}
