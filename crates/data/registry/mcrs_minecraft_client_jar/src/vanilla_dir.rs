use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::{ClientJar, Progress, TestDataError, vanilla_data};

pub fn vanilla_dir() -> Result<&'static Path, TestDataError> {
    static DIR: LazyLock<Result<PathBuf, String>> = LazyLock::new(|| {
        vanilla_data(&ClientJar::Installed, None, &Progress::default())
            .map_err(|error| error.to_string())
    });
    match &*DIR {
        Ok(dir) => Ok(dir),
        Err(message) => Err(TestDataError::Unavailable(message.clone())),
    }
}
