use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::corpus::{self, Report};
use crate::error::UpdateError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: &'static str,
    pub file: String,
    pub path: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Diff {
    pub rows: Vec<Row>,
    pub text_only: usize,
}

impl fmt::Display for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = if self.path.is_empty() {
            "-"
        } else {
            &self.path
        };
        write!(
            f,
            "{}\t{}\t{}\t{}\t{}",
            self.kind,
            self.file,
            path,
            self.old.as_deref().unwrap_or("-"),
            self.new.as_deref().unwrap_or("-"),
        )
    }
}

impl Diff {
    pub fn summary(&self, name: &str) -> String {
        if self.rows.is_empty() && self.text_only == 0 {
            return format!("{name}: nothing changed\n");
        }
        let mut text = format!(
            "{name}: {} rows, {} files changed only in text\n",
            self.rows.len(),
            self.text_only
        );
        for row in &self.rows {
            text.push_str(&format!("{row}\n"));
        }
        text
    }
}

fn listing(dir: &Path) -> Result<BTreeSet<String>, UpdateError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(error) => return Err(UpdateError::io(dir, error)),
    };
    let mut names = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(|error| UpdateError::io(dir, error))?;
        let path = entry.path();
        if entry
            .file_type()
            .map_err(|error| UpdateError::io(&path, error))?
            .is_dir()
        {
            return Err(UpdateError::DirectoryInDefinitions(path));
        }
        names.insert(entry.file_name().to_string_lossy().into_owned());
    }
    Ok(names)
}

fn dumped_listing(dumped: &Path) -> Result<BTreeSet<String>, UpdateError> {
    let names = listing(dumped)?;
    if names.is_empty() {
        return Err(UpdateError::EmptyDump(dumped.to_path_buf()));
    }
    Ok(names)
}

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn row(
    kind: &'static str,
    file: &str,
    path: &str,
    old: Option<&Value>,
    new: Option<&Value>,
) -> Row {
    Row {
        kind,
        file: file.to_owned(),
        path: path.to_owned(),
        old: old.map(ToString::to_string),
        new: new.map(ToString::to_string),
    }
}

fn walk(file: &str, path: &str, old: Option<&Value>, new: Option<&Value>, rows: &mut Vec<Row>) {
    match (old, new) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => {
            let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
            for key in keys {
                let path = format!("{path}/{}", escape(key));
                walk(file, &path, a.get(key), b.get(key), rows);
            }
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) => {
            for index in 0..a.len().max(b.len()) {
                let path = format!("{path}/{index}");
                walk(file, &path, a.get(index), b.get(index), rows);
            }
        }
        (Some(a), Some(b)) if a != b => rows.push(row("changed", file, path, old, new)),
        (Some(_), None) => rows.push(row("removed", file, path, old, None)),
        (None, Some(_)) => rows.push(row("added", file, path, None, new)),
        _ => {}
    }
}

pub(crate) fn read(dir: &Path, name: &str) -> Result<Vec<u8>, UpdateError> {
    let path = dir.join(name);
    fs::read(&path).map_err(|error| UpdateError::io(&path, error))
}

fn parse(dir: &Path, name: &str, bytes: &[u8]) -> Result<Value, UpdateError> {
    serde_json::from_slice(bytes)
        .map_err(|error| UpdateError::json(dir.join(name).display().to_string(), error))
}

pub fn diff(checked_in: &Path, dumped: &Path) -> Result<Diff, UpdateError> {
    let old_names = listing(checked_in)?;
    let new_names = dumped_listing(dumped)?;
    let mut diff = Diff::default();
    for name in old_names.union(&new_names) {
        let (old, new) = (old_names.contains(name), new_names.contains(name));
        if !new {
            diff.rows.push(row("file_removed", name, "", None, None));
            continue;
        }
        if !old {
            diff.rows.push(row("file_added", name, "", None, None));
            continue;
        }
        let (old_bytes, new_bytes) = (read(checked_in, name)?, read(dumped, name)?);
        if old_bytes == new_bytes {
            continue;
        }
        if !name.ends_with(".json") {
            diff.rows.push(row("text", name, "", None, None));
            continue;
        }
        let before = diff.rows.len();
        walk(
            name,
            "",
            Some(&parse(checked_in, name, &old_bytes)?),
            Some(&parse(dumped, name, &new_bytes)?),
            &mut diff.rows,
        );
        if diff.rows.len() == before {
            diff.text_only += 1;
        }
    }
    diff.rows
        .sort_by(|a, b| (&a.file, &a.path).cmp(&(&b.file, &b.path)));
    Ok(diff)
}

pub fn replace(checked_in: &Path, dumped: &Path) -> Result<Report, UpdateError> {
    let wanted = dumped_listing(dumped)?;
    let mut report = Report::default();
    for name in &wanted {
        if corpus::write_if_changed(checked_in, name, &read(dumped, name)?)? {
            report.written.push(name.clone());
        }
    }
    for name in listing(checked_in)?.difference(&wanted) {
        let path = checked_in.join(name);
        fs::remove_file(&path).map_err(|error| UpdateError::io(&path, error))?;
        report.deleted.push(name.clone());
    }
    Ok(report)
}
