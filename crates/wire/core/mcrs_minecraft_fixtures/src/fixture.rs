use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;

use mcrs_minecraft_core::VERSION;
use serde::Deserialize;

use crate::FixtureError;

pub const MANIFEST: &str = "tools/captures.json";
const TABLE_FILE: &str = "tools/fixtures.json";
const GOLDEN_TASK: &str = "dumpGolden";
const MAGIC_LEN: usize = 8;
const FORMAT_LEN: usize = 4;
const HEADER_LEN: usize = 16;
const DUMP_FORMAT: u32 = 1;

type Manifest = BTreeMap<String, String>;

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

    fn output_names(&self) -> Vec<String> {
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
    type Error = FixtureError;

    fn try_from(raw: RawEntry) -> Result<Self, FixtureError> {
        let mut outputs = Vec::with_capacity(raw.outputs.len());
        for output in raw.outputs {
            let files = match (output.file, output.pattern) {
                (Some(file), None) => Files::Named(file),
                (None, Some(pattern)) => Files::Matching(pattern),
                _ => {
                    return Err(FixtureError::OutputFiles { name: raw.name });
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

static TABLE: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    parse_table(include_str!("../../../../../tools/fixtures.json"))
        .unwrap_or_else(|e| panic!("{e}"))
});

fn parse_table(text: &str) -> Result<Vec<Entry>, FixtureError> {
    serde_json::from_str(text).map_err(|error| FixtureError::Malformed {
        path: TABLE_FILE.to_owned(),
        message: error.to_string(),
    })
}

pub fn table() -> &'static [Entry] {
    &TABLE
}

pub fn entry(name: &str) -> Result<&'static Entry, FixtureError> {
    Repository::workspace()?.entry(name)
}

fn try_fixture(name: &str) -> Result<Fixture, FixtureError> {
    Repository::workspace()?.try_fixture(name)
}

pub fn fixture(name: &str) -> Fixture {
    try_fixture(name).unwrap_or_else(|e| panic!("{e}"))
}

pub(crate) struct Repository<'a> {
    root: PathBuf,
    table: &'a [Entry],
}

impl<'a> Repository<'a> {
    pub(crate) fn at(root: impl Into<PathBuf>, table: &'a [Entry]) -> Self {
        Repository {
            root: root.into(),
            table,
        }
    }

    fn workspace() -> Result<Repository<'static>, FixtureError> {
        let root = crate::workspace_root().ok_or(FixtureError::NoWorkspace)?;
        Ok(Repository::at(root, table()))
    }

    pub(crate) fn manifest(&self) -> Result<Manifest, FixtureError> {
        match fs::read(self.root.join(MANIFEST)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| FixtureError::Malformed {
                path: MANIFEST.to_owned(),
                message: error.to_string(),
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Manifest::new()),
            Err(source) => Err(FixtureError::Read {
                path: MANIFEST.to_owned(),
                source,
            }),
        }
    }

    pub(crate) fn entry(&self, name: &str) -> Result<&'a Entry, FixtureError> {
        self.table
            .iter()
            .find(|entry| entry.name == name)
            .ok_or_else(|| FixtureError::Unknown {
                name: name.to_owned(),
                known: self.table.iter().map(|entry| entry.name.clone()).collect(),
            })
    }

    pub(crate) fn try_fixture(&self, name: &str) -> Result<Fixture, FixtureError> {
        let entry = self.entry(name)?;
        match self.manifest()?.get(name) {
            None => Err(FixtureError::NotCaptured {
                name: name.to_owned(),
            }),
            Some(recorded) if *recorded != VERSION.id => Err(FixtureError::OtherVersion {
                name: name.to_owned(),
                recorded: recorded.clone(),
                corpus: VERSION.id.to_owned(),
            }),
            Some(_) => Ok(Fixture {
                root: self.root.clone(),
                entry: entry.clone(),
            }),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Fixture {
    root: PathBuf,
    entry: Entry,
}

impl Fixture {
    pub fn name(&self) -> &str {
        &self.entry.name
    }

    fn file_in(&self, to: &str, name: &str) -> FixtureFile {
        FixtureFile {
            root: self.root.clone(),
            to: to.to_owned(),
            name: name.to_owned(),
        }
    }

    pub(crate) fn try_file(&self, file_name: &str) -> Result<FixtureFile, FixtureError> {
        self.entry
            .outputs
            .iter()
            .find(|output| output.files.matches(file_name))
            .map(|output| self.file_in(&output.to, file_name))
            .ok_or_else(|| FixtureError::NoSuchFile {
                name: self.entry.name.clone(),
                file: file_name.to_owned(),
                outputs: self.entry.output_names(),
            })
    }

    pub(crate) fn try_files(&self) -> Result<Vec<FixtureFile>, FixtureError> {
        let mut files = Vec::new();
        let mut patterned = false;
        for output in &self.entry.outputs {
            if !matches!(output.files, Files::Matching(_)) {
                continue;
            }
            patterned = true;
            let read_error = |source| FixtureError::Read {
                path: output.to.clone(),
                source,
            };
            for listed in fs::read_dir(self.root.join(&output.to)).map_err(read_error)? {
                let listed = listed.map_err(read_error)?;
                let name = listed.file_name().to_string_lossy().into_owned();
                if listed.path().is_file() && output.files.matches(&name) {
                    files.push(self.file_in(&output.to, &name));
                }
            }
        }
        if !patterned {
            return Err(FixtureError::NoPattern {
                name: self.entry.name.clone(),
            });
        }
        files.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(files)
    }

    fn try_single(&self) -> Result<FixtureFile, FixtureError> {
        match self.entry.outputs.as_slice() {
            [
                Output {
                    files: Files::Named(file),
                    to,
                },
            ] => Ok(self.file_in(to, file)),
            _ => Err(FixtureError::NotOneFile {
                name: self.entry.name.clone(),
                outputs: self.entry.output_names(),
            }),
        }
    }

    pub(crate) fn try_bytes(&self) -> Result<Vec<u8>, FixtureError> {
        self.try_single()?.try_bytes()
    }

    pub(crate) fn try_text(&self) -> Result<String, FixtureError> {
        self.try_single()?.try_text()
    }

    pub(crate) fn try_dump(&self, magic: &[u8; 8]) -> Result<Vec<u8>, FixtureError> {
        self.try_single()?.try_dump(magic)
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.try_bytes().unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn text(&self) -> String {
        self.try_text().unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn dump(&self, magic: &[u8; 8]) -> Vec<u8> {
        self.try_dump(magic).unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn file(&self, file_name: &str) -> FixtureFile {
        self.try_file(file_name).unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn files(&self) -> Vec<FixtureFile> {
        self.try_files().unwrap_or_else(|e| panic!("{e}"))
    }
}

#[derive(Debug, Clone)]
pub struct FixtureFile {
    root: PathBuf,
    to: String,
    name: String,
}

impl FixtureFile {
    pub fn name(&self) -> &str {
        &self.name
    }

    fn relative(&self) -> String {
        format!("{}/{}", self.to, self.name)
    }

    pub(crate) fn try_bytes(&self) -> Result<Vec<u8>, FixtureError> {
        fs::read(self.root.join(&self.to).join(&self.name)).map_err(|source| FixtureError::Read {
            path: self.relative(),
            source,
        })
    }

    pub(crate) fn try_text(&self) -> Result<String, FixtureError> {
        String::from_utf8(self.try_bytes()?).map_err(|_| FixtureError::NotText {
            path: self.relative(),
        })
    }

    pub(crate) fn try_dump(&self, magic: &[u8; 8]) -> Result<Vec<u8>, FixtureError> {
        let bytes = self.try_bytes()?;
        let short_header = || FixtureError::ShortHeader {
            path: self.relative(),
            len: bytes.len(),
            header: HEADER_LEN,
        };
        let (found_magic, rest) = bytes
            .split_first_chunk::<MAGIC_LEN>()
            .ok_or_else(short_header)?;
        let (format, rest) = rest
            .split_first_chunk::<FORMAT_LEN>()
            .ok_or_else(short_header)?;
        let (world, payload) = rest
            .split_first_chunk::<{ HEADER_LEN - MAGIC_LEN - FORMAT_LEN }>()
            .ok_or_else(short_header)?;
        if found_magic != magic {
            return Err(FixtureError::WrongMagic {
                path: self.relative(),
                expected: String::from_utf8_lossy(magic).into_owned(),
                found: String::from_utf8_lossy(found_magic).into_owned(),
            });
        }
        let format = u32::from_le_bytes(*format);
        if format != DUMP_FORMAT {
            return Err(FixtureError::WrongFormat {
                path: self.relative(),
                expected: DUMP_FORMAT,
                found: format,
            });
        }
        let world = i32::from_le_bytes(*world);
        if world != VERSION.world_version {
            return Err(FixtureError::WrongWorldVersion {
                path: self.relative(),
                expected: VERSION.world_version,
                found: world,
            });
        }
        Ok(payload.to_vec())
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.try_bytes().unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn text(&self) -> String {
        self.try_text().unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn dump(&self, magic: &[u8; 8]) -> Vec<u8> {
        self.try_dump(magic).unwrap_or_else(|e| panic!("{e}"))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mcrs_minecraft_core::VERSION;

    use super::*;

    const MAGIC: &[u8; 8] = b"MCTESTS0";

    fn scratch(name: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mcrs_fixtures-{}-{}-{name}",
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

    fn header(magic: &[u8; 8], format: u32, world: i32) -> Vec<u8> {
        let mut bytes = magic.to_vec();
        bytes.extend(format.to_le_bytes());
        bytes.extend(world.to_le_bytes());
        bytes
    }

    fn dump(payload: &[u8]) -> Vec<u8> {
        let mut bytes = header(MAGIC, 1, VERSION.world_version);
        bytes.extend(payload);
        bytes
    }

    const SCRATCH_TABLE: &str = r#"[
      {"name": "plain", "task": "dumpGolden", "outputs": [{"file": "plain.txt", "to": "data"}]},
      {"name": "uncaptured", "task": "dumpX", "outputs": [{"file": "plain.txt", "to": "data"}]},
      {"name": "stale", "task": "dumpX", "outputs": [{"file": "plain.txt", "to": "data"}]},
      {"name": "binary", "task": "dumpX", "outputs": [{"file": "binary.dat", "to": "data"}]},
      {"name": "good", "task": "dumpX", "outputs": [{"file": "good.bin", "to": "dumps"}]},
      {"name": "bare", "task": "dumpX", "outputs": [{"file": "bare.bin", "to": "dumps"}]},
      {"name": "badmagic", "task": "dumpX", "outputs": [{"file": "badmagic.bin", "to": "dumps"}]},
      {"name": "format2", "task": "dumpX", "outputs": [{"file": "format2.bin", "to": "dumps"}]},
      {"name": "otherworld", "task": "dumpX", "outputs": [{"file": "otherworld.bin", "to": "dumps"}]},
      {"name": "short", "task": "dumpX", "outputs": [{"file": "short.bin", "to": "dumps"}]},
      {"name": "missing", "task": "dumpX", "outputs": [{"file": "missing.bin", "to": "dumps"}]},
      {"name": "two", "task": "dumpX", "outputs": [
        {"file": "a.txt", "to": "data"},
        {"file": "b.txt", "to": "data"}
      ]},
      {"name": "pattern", "task": "dumpX", "outputs": [{"pattern": "p*.bin", "to": "pats"}]}
    ]"#;

    struct World {
        root: PathBuf,
        table: Vec<Entry>,
    }

    impl World {
        fn repository(&self) -> Repository<'_> {
            Repository::at(&self.root, &self.table)
        }
    }

    fn write(root: &Path, relative: &str, bytes: &[u8]) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn world() -> World {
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
        write(&root, "data/a.txt", b"A");
        write(&root, "data/b.txt", b"B");
        write(&root, "dumps/good.bin", &dump(b"payload"));
        write(&root, "dumps/bare.bin", &dump(b""));
        write(
            &root,
            "dumps/badmagic.bin",
            &header(b"MCOTHER0", 1, VERSION.world_version),
        );
        write(
            &root,
            "dumps/format2.bin",
            &header(MAGIC, 2, VERSION.world_version),
        );
        write(
            &root,
            "dumps/otherworld.bin",
            &header(MAGIC, 1, VERSION.world_version + 1),
        );
        write(
            &root,
            "dumps/short.bin",
            &header(MAGIC, 1, VERSION.world_version)[..15],
        );
        write(&root, "pats/p2.bin", &dump(b"second"));
        write(&root, "pats/p1.bin", &dump(b"first"));
        write(&root, "pats/notes.txt", b"hand-written");
        write(&root, "pats/q.bin", b"outside the pattern");
        fs::create_dir_all(root.join("pats/pdir.bin")).unwrap();
        World { root, table }
    }

    struct Refusal {
        label: &'static str,
        run: fn(&Repository) -> Result<(), FixtureError>,
        kind: fn(&FixtureError) -> bool,
        mentions: &'static [&'static str],
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the table of refused fixture requests reads as one list of cases, so a new refusal is one more entry"
    )]
    fn refusals() -> Vec<Refusal> {
        vec![
            Refusal {
                label: "an unknown name",
                run: |r| r.entry("no_such").map(drop),
                kind: |e| matches!(e, FixtureError::Unknown { .. }),
                mentions: &["no_such", "plain", "uncaptured", "pattern"],
            },
            Refusal {
                label: "an unknown name through the version check",
                run: |r| r.try_fixture("no_such").map(drop),
                kind: |e| matches!(e, FixtureError::Unknown { .. }),
                mentions: &["no_such", "plain"],
            },
            Refusal {
                label: "a table name absent from the manifest",
                run: |r| r.try_fixture("uncaptured").map(drop),
                kind: |e| matches!(e, FixtureError::NotCaptured { .. }),
                mentions: &[
                    "uncaptured",
                    "tools/captures.json",
                    "cargo run -p mcrs_minecraft_update -- recapture uncaptured",
                ],
            },
            Refusal {
                label: "a root with no manifest",
                run: |r| {
                    Repository::at(scratch("bare"), r.table)
                        .try_fixture("plain")
                        .map(drop)
                },
                kind: |e| matches!(e, FixtureError::NotCaptured { .. }),
                mentions: &["plain"],
            },
            Refusal {
                label: "another id",
                run: |r| r.try_fixture("stale").map(drop),
                kind: |e| matches!(e, FixtureError::OtherVersion { .. }),
                mentions: &[
                    "stale",
                    "old-id",
                    "{id}",
                    "cargo run -p mcrs_minecraft_update -- recapture stale",
                ],
            },
            Refusal {
                label: "a dump with the wrong magic",
                run: |r| r.try_fixture("badmagic")?.try_dump(MAGIC).map(drop),
                kind: |e| matches!(e, FixtureError::WrongMagic { .. }),
                mentions: &["dumps/badmagic.bin", "MCTESTS0", "MCOTHER0"],
            },
            Refusal {
                label: "a dump with format version 2",
                run: |r| r.try_fixture("format2")?.try_dump(MAGIC).map(drop),
                kind: |e| matches!(e, FixtureError::WrongFormat { .. }),
                mentions: &["dumps/format2.bin", "2", "1"],
            },
            Refusal {
                label: "a dump at another world version",
                run: |r| r.try_fixture("otherworld")?.try_dump(MAGIC).map(drop),
                kind: |e| matches!(e, FixtureError::WrongWorldVersion { .. }),
                mentions: &["dumps/otherworld.bin", "{world}", "{other}"],
            },
            Refusal {
                label: "a file shorter than the header",
                run: |r| r.try_fixture("short")?.try_dump(MAGIC).map(drop),
                kind: |e| matches!(e, FixtureError::ShortHeader { .. }),
                mentions: &["dumps/short.bin", "15", "16"],
            },
            Refusal {
                label: "a missing file",
                run: |r| r.try_fixture("missing")?.try_bytes().map(drop),
                kind: |e| matches!(e, FixtureError::Read { .. }),
                mentions: &["dumps/missing.bin"],
            },
            Refusal {
                label: "bytes of a fixture with two outputs",
                run: |r| r.try_fixture("two")?.try_bytes().map(drop),
                kind: |e| matches!(e, FixtureError::NotOneFile { .. }),
                mentions: &["two", "a.txt", "b.txt"],
            },
            Refusal {
                label: "bytes of a pattern output",
                run: |r| r.try_fixture("pattern")?.try_bytes().map(drop),
                kind: |e| matches!(e, FixtureError::NotOneFile { .. }),
                mentions: &["pattern", "p*.bin"],
            },
            Refusal {
                label: "text that is not UTF-8",
                run: |r| r.try_fixture("binary")?.try_text().map(drop),
                kind: |e| matches!(e, FixtureError::NotText { .. }),
                mentions: &["data/binary.dat"],
            },
            Refusal {
                label: "a file name the fixture lacks",
                run: |r| r.try_fixture("two")?.try_file("c.txt").map(drop),
                kind: |e| matches!(e, FixtureError::NoSuchFile { .. }),
                mentions: &["two", "c.txt", "a.txt", "b.txt"],
            },
            Refusal {
                label: "a file outside the pattern",
                run: |r| r.try_fixture("pattern")?.try_file("notes.txt").map(drop),
                kind: |e| matches!(e, FixtureError::NoSuchFile { .. }),
                mentions: &["pattern", "notes.txt", "p*.bin"],
            },
            Refusal {
                label: "files of a fixture with no pattern output",
                run: |r| r.try_fixture("two")?.try_files().map(drop),
                kind: |e| matches!(e, FixtureError::NoPattern { .. }),
                mentions: &["two"],
            },
        ]
    }

    #[test]
    fn refused_names_versions_and_headers_fail_with_their_cause() {
        let world = world();
        let repository = world.repository();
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
                        let needle = mention
                            .replace("{id}", id())
                            .replace("{world}", &VERSION.world_version.to_string())
                            .replace("{other}", &(VERSION.world_version + 1).to_string());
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
