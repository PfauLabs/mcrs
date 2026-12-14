use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::ReportError;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    #[serde(default)]
    pub default: Option<String>,
    pub protocol_id: u16,
    pub entries: BTreeMap<String, Entry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub protocol_id: u16,
}

pub type Report = BTreeMap<String, Registry>;

pub fn ordered<'r>(registries: &'r Report, registry: &str) -> Result<Vec<&'r str>, ReportError> {
    let report = registries
        .get(registry)
        .ok_or_else(|| ReportError::NoRegistry {
            registry: registry.to_owned(),
        })?;
    let mut names: Vec<(u16, &str)> = report
        .entries
        .iter()
        .map(|(name, entry)| (entry.protocol_id, name.as_str()))
        .collect();
    names.sort_unstable();
    Ok(names.into_iter().map(|(_, name)| name).collect())
}

pub fn read(path: &Path) -> Result<Report, ReportError> {
    let text = fs::read_to_string(path).map_err(|source| ReportError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&text).map_err(|source| ReportError::Parse {
        path: path.to_path_buf(),
        source,
    })
}

pub fn check_definition_keys(
    report: &Report,
    registry: &str,
    definitions: &str,
    json: &str,
) -> Result<(), ReportError> {
    let table: BTreeMap<String, IgnoredAny> =
        serde_json::from_str(json).map_err(|source| ReportError::Definitions {
            definitions: definitions.to_owned(),
            source,
        })?;
    check_keys(report, registry, definitions, table.keys())
}

pub fn check_keys<'k>(
    report: &Report,
    registry: &str,
    definitions: &str,
    keys: impl IntoIterator<Item = &'k String>,
) -> Result<(), ReportError> {
    let table: BTreeSet<&String> = keys.into_iter().collect();
    let entries = &report
        .get(registry)
        .ok_or_else(|| ReportError::NoRegistry {
            registry: registry.to_owned(),
        })?
        .entries;
    let missing: Vec<&String> = entries.keys().filter(|key| !table.contains(key)).collect();
    let extra: Vec<&&String> = table
        .iter()
        .filter(|key| !entries.contains_key(**key))
        .collect();
    if missing.is_empty() && extra.is_empty() {
        return Ok(());
    }
    Err(ReportError::KeysDiffer {
        definitions: definitions.to_owned(),
        registry: registry.to_owned(),
        missing: missing.into_iter().cloned().collect(),
        extra: extra.into_iter().map(|key| (**key).clone()).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Report, serde_json::Error> {
        serde_json::from_str(text)
    }

    #[test]
    fn a_missing_previous_report_is_an_error_naming_the_path() {
        let path = std::env::temp_dir().join("mcrs-update-no-such-report.json");
        let error = read(&path).unwrap_err();
        assert!(
            error.to_string().contains(&path.display().to_string()),
            "{error}"
        );
    }

    #[test]
    fn an_unknown_member_fails_to_parse() {
        assert!(parse(r#"{"a:r":{"protocol_id":3,"entries":{},"extra":1}}"#).is_err());
        assert!(
            parse(r#"{"a:r":{"protocol_id":3,"entries":{"a:x":{"protocol_id":0,"extra":1}}}}"#)
                .is_err()
        );
    }
}
