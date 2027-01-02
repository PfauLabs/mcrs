use serde::Deserialize;

use crate::CaptureError;

const GOLDEN_TASK: &str = "dumpGolden";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Files {
    Named(String),
    Matching(String),
}

impl Files {
    pub fn matches(&self, file_name: &str) -> bool {
        match self {
            Files::Named(name) => name == file_name,
            Files::Matching(pattern) => matches_pattern(pattern, file_name),
        }
    }

    fn describe(&self) -> &str {
        match self {
            Files::Named(text) | Files::Matching(text) => text,
        }
    }
}

fn matches_pattern(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub files: Files,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawEntry")]
pub struct Entry {
    pub name: String,
    pub task: String,
    pub outputs: Vec<Output>,
}

impl Entry {
    pub fn is_golden(&self) -> bool {
        self.task == GOLDEN_TASK
    }

    pub fn output_names(&self) -> Vec<String> {
        self.outputs
            .iter()
            .map(|output| output.files.describe().to_owned())
            .collect()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    name: String,
    task: String,
    outputs: Vec<RawOutput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOutput {
    file: Option<String>,
    pattern: Option<String>,
    to: String,
}

impl TryFrom<RawEntry> for Entry {
    type Error = CaptureError;

    fn try_from(raw: RawEntry) -> Result<Self, CaptureError> {
        let mut outputs = Vec::with_capacity(raw.outputs.len());
        for output in raw.outputs {
            let files = match (output.file, output.pattern) {
                (Some(file), None) => Files::Named(file),
                (None, Some(pattern)) => Files::Matching(pattern),
                _ => {
                    return Err(CaptureError::OutputFiles { name: raw.name });
                }
            };
            outputs.push(Output {
                files,
                to: output.to,
            });
        }
        Ok(Entry {
            name: raw.name,
            task: raw.task,
            outputs,
        })
    }
}
