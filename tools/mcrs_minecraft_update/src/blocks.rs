use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use mcrs_minecraft_block::block_schema::{BlockDefinitionFile, Description};
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::error::UpdateError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportBlock {
    #[expect(
        dead_code,
        reason = "the report is read with deny_unknown_fields, so the field is declared and never read"
    )]
    properties: Option<IgnoredAny>,
    states: Vec<ReportState>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportState {
    id: u32,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    properties: BTreeMap<String, String>,
}

type Report = BTreeMap<String, ReportBlock>;

fn parse<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, UpdateError> {
    let bytes = fs::read(path).map_err(|error| UpdateError::io(path, error))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| UpdateError::json(path.display().to_string(), error))
}

fn descriptions(directory: &Path) -> Result<Vec<Description>, UpdateError> {
    let mut paths: Vec<PathBuf> = fs::read_dir(directory)
        .map_err(|error| UpdateError::io(directory, error))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()
        .map_err(|error| UpdateError::io(directory, error))?;
    paths.retain(|path| path.extension().is_some_and(|e| e == "json"));
    paths.sort();
    paths
        .iter()
        .map(|path| parse::<BlockDefinitionFile>(path).map(|file| file.block.description))
        .collect()
}

fn state_index(description: &Description, state: &ReportState) -> Result<u32, UpdateError> {
    let properties = &description.properties.0;
    if state.properties.len() != properties.len() {
        return Err(UpdateError::StatePropertyCount {
            id: state.id,
            reported: state.properties.len(),
            declared: properties.len(),
        });
    }
    let mut index = 0u32;
    for property in properties {
        let text =
            state
                .properties
                .get(&*property.name)
                .ok_or_else(|| UpdateError::StateNoValue {
                    id: state.id,
                    property: property.name.to_string(),
                })?;
        let position = property
            .values
            .iter()
            .position(|value| value.renders_to(text))
            .ok_or_else(|| UpdateError::StateUnknownValue {
                id: state.id,
                property: property.name.to_string(),
                value: text.clone(),
            })?;
        index = index * property.values.len() as u32 + position as u32;
    }
    Ok(index)
}

fn mismatches(report: &Report, descriptions: &[Description]) -> Vec<String> {
    let mut mismatches = Vec::new();

    let mut claimed: BTreeMap<u32, &str> = BTreeMap::new();
    for (name, block) in report {
        for state in &block.states {
            if let Some(other) = claimed.insert(state.id, name) {
                mismatches.push(format!(
                    "state {} is claimed by {other} and {name}",
                    state.id
                ));
            }
        }
    }
    if claimed.is_empty() {
        mismatches.push("the report lists no state".to_owned());
    }
    for expected in 0..claimed.len() as u32 {
        if !claimed.contains_key(&expected) {
            mismatches.push(format!("state {expected} is claimed by no block"));
        }
    }

    let mut defined: BTreeSet<&str> = BTreeSet::new();
    for description in descriptions {
        let name = description.identifier.as_str();
        if !defined.insert(name) {
            mismatches.push(format!("{name}: defined twice"));
        }
    }
    let reported: BTreeSet<&str> = report.keys().map(String::as_str).collect();
    mismatches.extend(
        defined
            .difference(&reported)
            .map(|name| format!("{name}: defined, not in the report")),
    );
    mismatches.extend(
        reported
            .difference(&defined)
            .map(|name| format!("{name}: in the report, not defined")),
    );

    for description in descriptions {
        let name = &description.identifier;
        let Some(block) = report.get(name.as_str()) else {
            continue;
        };
        let expected = description.properties.state_count();
        if block.states.len() != expected {
            mismatches.push(format!(
                "{name}: {} reported states, definition {expected}",
                block.states.len()
            ));
        }
        for state in &block.states {
            match state_index(description, state) {
                Ok(index) => {
                    let expected = u32::from(description.base_state_id) + index;
                    if state.id != expected {
                        mismatches.push(format!("{name}: state {} should be {expected}", state.id));
                    }
                }
                Err(error) => mismatches.push(format!("{name}: {error}")),
            }
        }
        let defaults: Vec<u32> = block
            .states
            .iter()
            .filter(|state| state.default)
            .map(|state| state.id)
            .collect();
        if defaults != [u32::from(description.default_state_id)] {
            mismatches.push(format!(
                "{name}: reported defaults {defaults:?}, definition {}",
                description.default_state_id
            ));
        }
    }
    mismatches
}

pub fn check(report: &Path, definitions: &Path) -> Result<(), UpdateError> {
    let mismatches = mismatches(&parse(report)?, &descriptions(definitions)?);
    if mismatches.is_empty() {
        return Ok(());
    }
    Err(UpdateError::BlocksDisagree {
        definitions: definitions.to_path_buf(),
        report: report.to_path_buf(),
        mismatches,
    })
}
