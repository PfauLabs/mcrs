use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_dev_machine::workspace_root;

use crate::{Capture, CaptureError, Entry};

pub const MANIFEST: &str = "tools/captures.json";
const TABLE_FILE: &str = "tools/fixtures.json";

type Manifest = BTreeMap<String, String>;

fn parse_table(text: &str) -> Result<Vec<Entry>, CaptureError> {
    serde_json::from_str(text).map_err(|error| CaptureError::Malformed {
        path: TABLE_FILE.to_owned(),
        message: error.to_string(),
    })
}

pub fn table() -> Result<Vec<Entry>, CaptureError> {
    parse_table(include_str!("../../fixtures.json"))
}

pub fn entry(name: &str) -> Result<Entry, CaptureError> {
    Repository::workspace()?.entry(name).cloned()
}

pub fn capture(name: &str) -> Result<Capture, CaptureError> {
    Repository::workspace()?.capture(name)
}

struct Repository {
    root: PathBuf,
    table: Vec<Entry>,
}

impl Repository {
    fn workspace() -> Result<Self, CaptureError> {
        let root = workspace_root().ok_or(CaptureError::NoWorkspace)?;
        Ok(Self {
            root,
            table: table()?,
        })
    }

    fn manifest(&self) -> Result<Manifest, CaptureError> {
        match fs::read(self.root.join(MANIFEST)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| CaptureError::Malformed {
                path: MANIFEST.to_owned(),
                message: error.to_string(),
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Manifest::new()),
            Err(source) => Err(CaptureError::Read {
                path: MANIFEST.to_owned(),
                source,
            }),
        }
    }

    fn entry(&self, name: &str) -> Result<&Entry, CaptureError> {
        self.table
            .iter()
            .find(|entry| entry.name == name)
            .ok_or_else(|| CaptureError::Unknown {
                name: name.to_owned(),
                known: self.table.iter().map(|entry| entry.name.clone()).collect(),
            })
    }

    fn capture(&self, name: &str) -> Result<Capture, CaptureError> {
        let entry = self.entry(name)?;
        match self.manifest()?.get(name) {
            None => Err(CaptureError::NotCaptured {
                name: name.to_owned(),
            }),
            Some(recorded) if *recorded != VERSION.id => Err(CaptureError::OtherVersion {
                name: name.to_owned(),
                recorded: recorded.clone(),
                corpus: VERSION.id.to_owned(),
            }),
            Some(_) => Ok(Capture {
                root: self.root.clone(),
                entry: entry.clone(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mcrs_captures-{}-{}-{name}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn id() -> &'static str {
        VERSION.id
    }

    const SCRATCH_TABLE: &str = r#"[
      {"name": "plain", "task": "dumpGolden", "outputs": [{"file": "plain.txt", "to": "data"}]},
      {"name": "uncaptured", "task": "dumpX", "outputs": [{"file": "plain.txt", "to": "data"}]},
      {"name": "stale", "task": "dumpX", "outputs": [{"file": "plain.txt", "to": "data"}]},
      {"name": "binary", "task": "dumpX", "outputs": [{"file": "binary.dat", "to": "data"}]},
      {"name": "missing", "task": "dumpX", "outputs": [{"file": "missing.bin", "to": "dumps"}]},
      {"name": "two", "task": "dumpX", "outputs": [
        {"file": "a.txt", "to": "data"},
        {"file": "b.txt", "to": "data"}
      ]},
      {"name": "pattern", "task": "dumpX", "outputs": [{"pattern": "p*.bin", "to": "pats"}]}
    ]"#;

    fn write(root: &Path, relative: &str, bytes: &[u8]) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn repository() -> Repository {
        let root = scratch("world");
        let table = parse_table(SCRATCH_TABLE).unwrap();
        let mut manifest = Manifest::new();
        for entry in &table {
            manifest.insert(entry.name.clone(), id().to_owned());
        }
        manifest.remove("uncaptured");
        manifest.insert("stale".to_owned(), "old-id".to_owned());
        write(
            &root,
            MANIFEST,
            serde_json::to_string(&manifest).unwrap().as_bytes(),
        );

        write(&root, "data/plain.txt", b"plain text");
        write(&root, "data/binary.dat", &[0xff, 0xfe, 0x00]);
        Repository { root, table }
    }

    struct Refusal {
        label: &'static str,
        run: fn(&Repository) -> Result<(), CaptureError>,
        kind: fn(&CaptureError) -> bool,
        mentions: &'static [&'static str],
    }

    fn refusals() -> Vec<Refusal> {
        vec![
            Refusal {
                label: "an unknown name",
                run: |r| r.entry("no_such").map(drop),
                kind: |e| matches!(e, CaptureError::Unknown { .. }),
                mentions: &["no_such", "plain", "uncaptured", "pattern"],
            },
            Refusal {
                label: "an unknown name through the version check",
                run: |r| r.capture("no_such").map(drop),
                kind: |e| matches!(e, CaptureError::Unknown { .. }),
                mentions: &["no_such", "plain"],
            },
            Refusal {
                label: "a table name absent from the manifest",
                run: |r| r.capture("uncaptured").map(drop),
                kind: |e| matches!(e, CaptureError::NotCaptured { .. }),
                mentions: &[
                    "uncaptured",
                    "tools/captures.json",
                    "cargo run -p mcrs_minecraft_update -- recapture uncaptured",
                ],
            },
            Refusal {
                label: "a root with no manifest",
                run: |r| {
                    let root = scratch("bare");
                    let table = r.table.clone();
                    Repository { root, table }.capture("plain").map(drop)
                },
                kind: |e| matches!(e, CaptureError::NotCaptured { .. }),
                mentions: &["plain"],
            },
            Refusal {
                label: "another id",
                run: |r| r.capture("stale").map(drop),
                kind: |e| matches!(e, CaptureError::OtherVersion { .. }),
                mentions: &[
                    "stale",
                    "old-id",
                    "{id}",
                    "cargo run -p mcrs_minecraft_update -- recapture stale",
                ],
            },
            Refusal {
                label: "a missing file",
                run: |r| r.capture("missing")?.text().map(drop),
                kind: |e| matches!(e, CaptureError::Read { .. }),
                mentions: &["dumps/missing.bin"],
            },
            Refusal {
                label: "text of a fixture with two outputs",
                run: |r| r.capture("two")?.text().map(drop),
                kind: |e| matches!(e, CaptureError::NotOneFile { .. }),
                mentions: &["two", "a.txt", "b.txt"],
            },
            Refusal {
                label: "text of a pattern output",
                run: |r| r.capture("pattern")?.text().map(drop),
                kind: |e| matches!(e, CaptureError::NotOneFile { .. }),
                mentions: &["pattern", "p*.bin"],
            },
            Refusal {
                label: "text that is not UTF-8",
                run: |r| r.capture("binary")?.text().map(drop),
                kind: |e| matches!(e, CaptureError::NotText { .. }),
                mentions: &["data/binary.dat"],
            },
        ]
    }

    #[test]
    fn refused_names_versions_and_texts_fail_with_their_cause() {
        let repository = repository();
        let mut failures = Vec::new();
        for refusal in refusals() {
            match (refusal.run)(&repository) {
                Ok(()) => failures.push(format!("{}: accepted", refusal.label)),
                Err(error) => {
                    if !(refusal.kind)(&error) {
                        failures.push(format!("{}: wrong error {error:?}", refusal.label));
                    }
                    let text = error.to_string();
                    for mention in refusal.mentions {
                        let needle = mention.replace("{id}", id());
                        if !text.contains(&needle) {
                            failures.push(format!(
                                "{}: `{text}` does not mention `{needle}`",
                                refusal.label
                            ));
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }
}
