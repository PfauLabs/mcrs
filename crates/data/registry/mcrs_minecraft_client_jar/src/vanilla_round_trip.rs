#![expect(
    clippy::disallowed_types,
    reason = "the written form is compared with the file as JSON"
)]

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{TestDataError, vanilla_file, vanilla_files};

pub fn assert_vanilla_round_trip<T: Serialize + DeserializeOwned>(
    registry: &str,
) -> Result<(), TestDataError> {
    let files = vanilla_files(registry, ".json")?;
    if files.is_empty() {
        return Err(TestDataError::Empty(registry.to_owned()));
    }
    files.iter().try_for_each(|path| round_trip::<T>(path))
}

fn round_trip<T: Serialize + DeserializeOwned>(path: &str) -> Result<(), TestDataError> {
    let file_error = |message: String| TestDataError::File {
        path: path.to_owned(),
        message,
    };
    let bytes = vanilla_file(path)?;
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
