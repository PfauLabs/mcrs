use std::fs;

use mcrs_minecraft_captures::{Capture, CaptureError, CaptureFile, Files, capture};
use mcrs_minecraft_core::VERSION;

use crate::error::FixtureError;

const MAGIC_LEN: usize = 8;
const FORMAT_LEN: usize = 4;
const HEADER_LEN: usize = 16;
const DUMP_FORMAT: u32 = 1;

pub fn fixture(name: &str) -> Fixture {
    Fixture(capture(name).unwrap_or_else(|e| panic!("{e}")))
}

#[derive(Debug, Clone)]
pub struct Fixture(Capture);

impl Fixture {
    pub fn name(&self) -> &str {
        &self.0.entry.name
    }

    fn try_file(&self, file_name: &str) -> Result<FixtureFile, FixtureError> {
        let entry = &self.0.entry;
        entry
            .outputs
            .iter()
            .find(|output| output.files.matches(file_name))
            .map(|output| FixtureFile(self.0.file_in(&output.to, file_name)))
            .ok_or_else(|| FixtureError::NoSuchFile {
                name: entry.name.clone(),
                file: file_name.to_owned(),
                outputs: entry.output_names(),
            })
    }

    fn try_files(&self) -> Result<Vec<FixtureFile>, FixtureError> {
        let mut files = Vec::new();
        let mut patterned = false;
        for output in &self.0.entry.outputs {
            if !matches!(output.files, Files::Matching(_)) {
                continue;
            }
            patterned = true;
            let read_error = |source| CaptureError::Read {
                path: output.to.clone(),
                source,
            };
            for listed in fs::read_dir(self.0.root.join(&output.to)).map_err(read_error)? {
                let listed = listed.map_err(read_error)?;
                let name = listed.file_name().to_string_lossy().into_owned();
                if listed.path().is_file() && output.files.matches(&name) {
                    files.push(FixtureFile(self.0.file_in(&output.to, &name)));
                }
            }
        }
        if !patterned {
            return Err(FixtureError::NoPattern {
                name: self.0.entry.name.clone(),
            });
        }
        files.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        Ok(files)
    }

    fn single(&self) -> FixtureFile {
        FixtureFile(self.0.single_file().unwrap_or_else(|e| panic!("{e}")))
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.single().bytes()
    }

    pub fn text(&self) -> String {
        self.single().text()
    }

    pub fn dump(&self, magic: &[u8; 8]) -> Vec<u8> {
        self.single().dump(magic)
    }

    pub fn file(&self, file_name: &str) -> FixtureFile {
        self.try_file(file_name).unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn files(&self) -> Vec<FixtureFile> {
        self.try_files().unwrap_or_else(|e| panic!("{e}"))
    }
}

#[derive(Debug, Clone)]
pub struct FixtureFile(CaptureFile);

impl FixtureFile {
    pub fn name(&self) -> &str {
        &self.0.name
    }

    fn try_dump(&self, magic: &[u8; 8]) -> Result<Vec<u8>, FixtureError> {
        let bytes = self.0.bytes()?;
        let short_header = || FixtureError::ShortHeader {
            path: self.0.path(),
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
                path: self.0.path(),
                expected: String::from_utf8_lossy(magic).into_owned(),
                found: String::from_utf8_lossy(found_magic).into_owned(),
            });
        }
        let format = u32::from_le_bytes(*format);
        if format != DUMP_FORMAT {
            return Err(FixtureError::WrongFormat {
                path: self.0.path(),
                expected: DUMP_FORMAT,
                found: format,
            });
        }
        let world = i32::from_le_bytes(*world);
        if world != VERSION.world_version {
            return Err(FixtureError::WrongWorldVersion {
                path: self.0.path(),
                expected: VERSION.world_version,
                found: world,
            });
        }
        Ok(payload.to_vec())
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.0.bytes().unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn text(&self) -> String {
        self.0.text().unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn dump(&self, magic: &[u8; 8]) -> Vec<u8> {
        self.try_dump(magic).unwrap_or_else(|e| panic!("{e}"))
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use mcrs_minecraft_captures::{Entry, Output};

    use super::*;

    const MAGIC: &[u8; 8] = b"MCTESTS0";

    fn header(magic: &[u8; 8], format: u32, world: i32) -> Vec<u8> {
        let mut bytes = magic.to_vec();
        bytes.extend(format.to_le_bytes());
        bytes.extend(world.to_le_bytes());
        bytes
    }

    fn of(root: &Path, name: &str, outputs: Vec<Output>) -> Fixture {
        Fixture(Capture {
            root: root.to_path_buf(),
            entry: Entry {
                name: name.to_owned(),
                task: "dumpX".to_owned(),
                outputs,
            },
        })
    }

    fn named(file: &str) -> Output {
        Output {
            files: Files::Named(file.to_owned()),
            to: "dumps".to_owned(),
        }
    }

    fn dump(root: &Path, name: &str) -> Fixture {
        of(root, name, vec![named(&format!("{name}.bin"))])
    }

    fn two(root: &Path) -> Fixture {
        of(root, "two", vec![named("a.txt"), named("b.txt")])
    }

    fn pattern(root: &Path) -> Fixture {
        let files = Files::Matching("p*.bin".to_owned());
        let to = "pats".to_owned();
        of(root, "pattern", vec![Output { files, to }])
    }

    fn scratch() -> PathBuf {
        let root = std::env::temp_dir().join(format!("mcrs_fixtures-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("dumps")).unwrap();
        let world = VERSION.world_version;
        for (name, bytes) in [
            ("badmagic", header(b"MCOTHER0", 1, world)),
            ("format2", header(MAGIC, 2, world)),
            ("otherworld", header(MAGIC, 1, world + 1)),
            ("short", header(MAGIC, 1, world)[..15].to_vec()),
        ] {
            fs::write(root.join(format!("dumps/{name}.bin")), bytes).unwrap();
        }
        root
    }

    struct Refusal {
        label: &'static str,
        run: fn(&Path) -> Result<(), FixtureError>,
        kind: fn(&FixtureError) -> bool,
        mentions: &'static [&'static str],
    }

    fn refusals() -> Vec<Refusal> {
        vec![
            Refusal {
                label: "a dump with the wrong magic",
                run: |root| dump(root, "badmagic").single().try_dump(MAGIC).map(drop),
                kind: |e| matches!(e, FixtureError::WrongMagic { .. }),
                mentions: &["dumps/badmagic.bin", "MCTESTS0", "MCOTHER0"],
            },
            Refusal {
                label: "a dump with format version 2",
                run: |root| dump(root, "format2").single().try_dump(MAGIC).map(drop),
                kind: |e| matches!(e, FixtureError::WrongFormat { .. }),
                mentions: &["dumps/format2.bin", "2", "1"],
            },
            Refusal {
                label: "a dump at another world version",
                run: |root| dump(root, "otherworld").single().try_dump(MAGIC).map(drop),
                kind: |e| matches!(e, FixtureError::WrongWorldVersion { .. }),
                mentions: &["dumps/otherworld.bin", "{world}", "{other}"],
            },
            Refusal {
                label: "a file shorter than the header",
                run: |root| dump(root, "short").single().try_dump(MAGIC).map(drop),
                kind: |e| matches!(e, FixtureError::ShortHeader { .. }),
                mentions: &["dumps/short.bin", "15", "16"],
            },
            Refusal {
                label: "a file name the fixture lacks",
                run: |root| two(root).try_file("c.txt").map(drop),
                kind: |e| matches!(e, FixtureError::NoSuchFile { .. }),
                mentions: &["two", "c.txt", "a.txt", "b.txt"],
            },
            Refusal {
                label: "a file outside the pattern",
                run: |root| pattern(root).try_file("notes.txt").map(drop),
                kind: |e| matches!(e, FixtureError::NoSuchFile { .. }),
                mentions: &["pattern", "notes.txt", "p*.bin"],
            },
            Refusal {
                label: "files of a fixture with no pattern output",
                run: |root| two(root).try_files().map(drop),
                kind: |e| matches!(e, FixtureError::NoPattern { .. }),
                mentions: &["two"],
            },
        ]
    }

    #[test]
    fn refused_headers_and_file_names_fail_with_their_cause() {
        let root = scratch();
        let mut failures = Vec::new();
        for refusal in refusals() {
            match (refusal.run)(&root) {
                Ok(()) => failures.push(format!("{}: accepted", refusal.label)),
                Err(error) => {
                    if !(refusal.kind)(&error) {
                        failures.push(format!("{}: wrong error {error:?}", refusal.label));
                    }
                    let text = error.to_string();
                    for mention in refusal.mentions {
                        let needle = mention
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
