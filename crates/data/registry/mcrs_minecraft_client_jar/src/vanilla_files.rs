use std::sync::LazyLock;

use mcrs_minecraft_datapack::PackStorage;

use crate::{ClientJar, Progress, TestDataError, vanilla_pack};

pub fn installed_vanilla() -> Result<&'static PackStorage, TestDataError> {
    static PACK: LazyLock<Result<PackStorage, String>> = LazyLock::new(|| {
        vanilla_pack(&ClientJar::Installed, &Progress::default()).map_err(|error| error.to_string())
    });
    PACK.as_ref()
        .map_err(|message| TestDataError::Unavailable(message.clone()))
}

pub fn vanilla_file(path: &str) -> Result<Vec<u8>, TestDataError> {
    installed_vanilla()?
        .read(path)
        .map_err(|error| TestDataError::File {
            path: path.to_owned(),
            message: error.to_string(),
        })
}

pub fn vanilla_files(directory: &str, extension: &str) -> Result<Vec<String>, TestDataError> {
    let mut found = Vec::new();
    let mut directories = vec![directory.to_owned()];
    while let Some(directory) = directories.pop() {
        let listed =
            installed_vanilla()?
                .list(&directory)
                .map_err(|error| TestDataError::Registry {
                    registry: directory.clone(),
                    message: error.to_string(),
                })?;
        for entry in listed {
            let path = format!("{directory}/{}", entry.name);
            if entry.directory {
                directories.push(path);
            } else if path.ends_with(extension) {
                found.push(path);
            }
        }
    }
    found.sort_unstable();
    Ok(found)
}
