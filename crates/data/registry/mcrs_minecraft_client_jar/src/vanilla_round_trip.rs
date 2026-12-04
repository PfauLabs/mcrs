#![expect(
    clippy::disallowed_types,
    reason = "the written form is compared with the file as JSON"
)]

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{TestDataError, vanilla_dir};

pub fn assert_vanilla_round_trip<T: Serialize + DeserializeOwned>(
    registry: &str,
) -> Result<(), TestDataError> {
    let registry_error = |error: std::io::Error| TestDataError::Registry {
        registry: registry.to_owned(),
        message: error.to_string(),
    };
    let files = fs::read_dir(vanilla_dir()?.join(registry))
        .map_err(registry_error)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<PathBuf>, _>>()
        .map_err(registry_error)?;
    if files.is_empty() {
        return Err(TestDataError::Empty(registry.to_owned()));
    }
    for path in files {
        round_trip::<T>(&path)?;
    }
    Ok(())
}

fn round_trip<T: Serialize + DeserializeOwned>(path: &Path) -> Result<(), TestDataError> {
    let file_error = |message: String| TestDataError::File {
        path: path.to_owned(),
        message,
    };
    let bytes = fs::read(path).map_err(|error| file_error(error.to_string()))?;
    let value: T = serde_json::from_slice(&bytes).map_err(|error| file_error(error.to_string()))?;
    let file: Value =
        serde_json::from_slice(&bytes).map_err(|error| file_error(error.to_string()))?;
    let written = serde_json::to_value(&value).map_err(|error| file_error(error.to_string()))?;
    if written != file {
        return Err(file_error(format!(
            "the written form {written} differs from the file {file}"
        )));
    }
    Ok(())
}
