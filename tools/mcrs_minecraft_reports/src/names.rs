use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ReportError;

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Names {
    pub entries: BTreeMap<String, BTreeSet<String>>,
    pub tags: BTreeMap<String, BTreeSet<String>>,
}

impl Names {
    pub fn read(path: &Path) -> Result<Self, ReportError> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(|source| ReportError::Parse {
                path: path.to_path_buf(),
                source,
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Names::default()),
            Err(source) => Err(ReportError::Read {
                path: path.to_path_buf(),
                source,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absent_stored_report_reads_as_empty() {
        let path = std::env::temp_dir()
            .join("mcrs-reports-no-such-directory")
            .join("names.json");

        assert_eq!(Names::read(&path).unwrap(), Names::default());
    }
}
