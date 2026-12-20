#![expect(
    clippy::disallowed_types,
    reason = "the generator compares the default components of two releases as the stored JSON gives them"
)]
use std::fs;
use std::path::PathBuf;

use crate::error::TranslationError;

mod error;
mod remap;
mod rust_tables;

fn main() {
    if let Err(error) = write_tables() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("MCRS_WORKSPACE_ROOT"))
}

fn write_tables() -> Result<(), TranslationError> {
    let root = workspace_root();
    for output in rust_tables::generate(&root)? {
        let path = root.join(&output.path);
        fs::write(&path, &output.bytes).map_err(|error| TranslationError::io(&path, error))?;
        println!("wrote {} ({} bytes)", output.path, output.bytes.len());
    }
    Ok(())
}
