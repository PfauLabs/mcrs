use std::fs;

use mcrs_minecraft_dev_machine::workspace_root;

use crate::error::TranslationError;

mod default_wire;
mod error;
mod hidden_default;
mod kept_tags;
mod remap;
mod rust_tables;

fn main() {
    if let Err(error) = write_tables() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn write_tables() -> Result<(), TranslationError> {
    let root = workspace_root().ok_or_else(|| {
        TranslationError::Invalid("the working directory lies outside the workspace".to_owned())
    })?;
    for output in rust_tables::generate(&root)? {
        let path = root.join(&output.path);
        fs::write(&path, &output.bytes).map_err(|error| TranslationError::io(&path, error))?;
        println!("wrote {} ({} bytes)", output.path, output.bytes.len());
    }
    Ok(())
}
