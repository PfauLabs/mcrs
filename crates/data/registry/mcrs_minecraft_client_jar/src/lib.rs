#![cfg_attr(
    test,
    expect(
        clippy::disallowed_methods,
        reason = "a test takes its worker count from the environment"
    )
)]

use std::fmt::Write;
use std::io::Read;
use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
#[cfg(not(target_family = "wasm"))]
use std::sync::{MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

mod asset_index;
mod asset_object;
#[cfg(not(target_family = "wasm"))]
mod data;
mod fonts;
mod index_layer;
mod jar_error;
#[cfg(not(target_family = "wasm"))]
mod native;
mod resource;
mod schedule;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
mod test_data_error;
#[cfg(not(target_family = "wasm"))]
mod vanilla_data_error;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
mod vanilla_dir;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
mod vanilla_round_trip;
#[cfg(target_family = "wasm")]
mod web;

pub use asset_index::LocalAssetIndex;
pub use asset_object::{AssetObject, INDEX_OBJECTS, OBJECTS};
#[cfg(not(target_family = "wasm"))]
pub use data::{ClientJar, vanilla_data};
pub use fonts::{FontHint, font_files};
pub use index_layer::{IndexLayer, ObjectFailure};
pub use jar_error::JarError;
#[cfg(not(target_family = "wasm"))]
pub use native::*;
pub use resource::{is_resource, is_web_resource};
pub use schedule::Stepped;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub use test_data_error::TestDataError;
#[cfg(not(target_family = "wasm"))]
pub use vanilla_data_error::VanillaDataError;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub use vanilla_dir::vanilla_dir;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub use vanilla_round_trip::assert_vanilla_round_trip;
#[cfg(target_family = "wasm")]
pub use web::{Download, font_objects_size, index_assets};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Artifact<'a> {
    pub url: &'a str,
    pub sha1: &'a str,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release<'a> {
    pub id: &'a str,
    #[serde(borrow)]
    pub jar: Artifact<'a>,
    #[serde(borrow)]
    pub directory: Artifact<'a>,
    #[serde(borrow)]
    pub json: Artifact<'a>,
    #[serde(skip)]
    pub font_hint: &'a str,
}

pub const RELEASE: Release<'static> = Release {
    font_hint: include_str!("font_hint.json"),
    ..include!(concat!(env!("OUT_DIR"), "/release.rs"))
};

#[derive(Default, Debug)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub status: Mutex<String>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn verify(artifact: &Artifact, bytes: &[u8]) -> bool {
    bytes.len() as u64 == artifact.size && sha1_hex(bytes) == artifact.sha1
}

pub fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::digest(bytes)
        .iter()
        .fold(String::with_capacity(40), |mut hex, byte| {
            _ = write!(hex, "{byte:02x}");
            hex
        })
}

pub type Files = Vec<(String, Vec<u8>)>;

pub fn directory_digest(jar: &[u8]) -> Result<(String, u64), JarError> {
    let start = Directory::of(jar)?.start() as usize;
    let directory = jar.get(start..).ok_or(JarError::DirectoryPastEnd)?;
    Ok((sha1_hex(directory), directory.len() as u64))
}

const CENTRAL_HEADER: u32 = 0x0201_4b50;
const LOCAL_HEADER: u32 = 0x0403_4b50;
const MAX_PREALLOCATED: usize = 64 << 20;
const END_OF_DIRECTORY: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..)?
        .first_chunk()
        .copied()
        .map(u16::from_le_bytes)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..)?
        .first_chunk()
        .copied()
        .map(u32::from_le_bytes)
}

fn record(bytes: &[u8]) -> Option<(Entry, usize)> {
    let name_len = u16_at(bytes, 28)? as usize;
    let end = 46 + name_len + u16_at(bytes, 30)? as usize + u16_at(bytes, 32)? as usize;
    let name = std::str::from_utf8(bytes.get(46..46 + name_len)?).ok()?;
    let entry = Entry {
        name: name.to_owned(),
        offset: u64::from(u32_at(bytes, 42)?),
        method: u16_at(bytes, 10)?,
        crc32: u32_at(bytes, 16)?,
        compressed: u64::from(u32_at(bytes, 20)?),
        size: u64::from(u32_at(bytes, 24)?),
    };
    Some((entry, end))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) offset: u64,
    pub(crate) method: u16,
    pub(crate) crc32: u32,
    pub(crate) compressed: u64,
    pub(crate) size: u64,
}

#[derive(Clone, Debug)]
pub struct Directory {
    entries: Vec<Entry>,
    offsets: Vec<u64>,
    start: u64,
}

impl Directory {
    pub(crate) fn new(entries: Vec<Entry>, start: u64) -> Self {
        let mut offsets: Vec<u64> = entries.iter().map(|entry| entry.offset).collect();
        offsets.sort_unstable();
        Self {
            entries,
            offsets,
            start,
        }
    }

    pub(crate) fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    pub(crate) fn assets(
        &self,
        mut pick: impl FnMut(&str) -> bool,
    ) -> impl Iterator<Item = (&str, &Entry)> {
        self.entries.iter().filter_map(move |entry| {
            asset_name(&entry.name)
                .filter(|name| pick(name))
                .map(|name| (name, entry))
        })
    }

    pub(crate) fn extent(&self, entry: &Entry) -> Range<u64> {
        let next = self
            .offsets
            .partition_point(|&offset| offset <= entry.offset);
        entry.offset..self.offsets.get(next).copied().unwrap_or(self.start)
    }

    pub fn parse(bytes: &[u8], start: u64) -> Result<Self, JarError> {
        let mut entries = Vec::new();
        let mut rest = bytes;
        while rest.len() >= 46 && u32_at(rest, 0) == Some(CENTRAL_HEADER) {
            let (entry, end) = record(rest).ok_or(JarError::UnreadableRecord)?;
            entries.push(entry);
            rest = rest.get(end..).ok_or(JarError::DirectoryTruncated)?;
        }
        if entries.is_empty() {
            return Err(JarError::EmptyDirectory);
        }
        Ok(Self::new(entries, start))
    }

    pub fn of(zip: &[u8]) -> Result<Self, JarError> {
        let end = zip
            .windows(4)
            .rposition(|word| word == END_OF_DIRECTORY)
            .filter(|&end| zip.len() >= end + 22)
            .ok_or(JarError::NoEndRecord)?;
        let start = u64::from(u32_at(zip, end + 16).ok_or(JarError::NoEndRecord)?);
        let bytes = zip
            .get(start as usize..)
            .ok_or(JarError::DirectoryPastEnd)?;
        Self::parse(bytes, start)
    }

    pub fn spans(&self, mut pick: impl FnMut(&str) -> bool) -> Vec<Range<u64>> {
        let mut picked = Vec::new();
        let mut folders = Vec::new();
        for entry in &self.entries {
            match asset_name(&entry.name) {
                Some(name) if pick(name) => picked.push(self.extent(entry)),
                None if entry.name.starts_with("assets/") => folders.push(self.extent(entry)),
                _ => {}
            }
        }
        let mut extents: Vec<Range<u64>> = picked.iter().cloned().chain(folders).collect();
        extents.sort_unstable_by_key(|extent| extent.start);
        let mut spans = merge(extents);
        spans.retain(|span| picked.iter().any(|extent| span.contains(&extent.start)));
        spans
    }

    pub fn start(&self) -> u64 {
        self.start
    }

    pub fn read(&self, zip: &[u8], pick: impl FnMut(&str) -> bool) -> Result<Files, JarError> {
        self.inflated(zip, pick)
            .map(|file| file.map(|(name, bytes)| (name.to_owned(), bytes)))
            .collect()
    }

    pub fn inflated<'a>(
        &'a self,
        zip: &'a [u8],
        mut pick: impl FnMut(&str) -> bool + 'a,
    ) -> impl Iterator<Item = Result<(&'a str, Vec<u8>), JarError>> + 'a {
        self.entries
            .iter()
            .filter(move |entry| !entry.name.ends_with('/') && pick(&entry.name))
            .map(move |entry| {
                let local = usize::try_from(entry.offset)
                    .ok()
                    .and_then(|offset| zip.get(offset..))
                    .ok_or_else(|| JarError::EntryPastEnd {
                        name: entry.name.clone(),
                    })?;
                Ok((entry.name.as_str(), inflate(entry, local)?))
            })
    }

    pub fn unpack(
        &self,
        chunks: &[(u64, &[u8])],
        mut pick: impl FnMut(&str) -> bool,
    ) -> Result<Files, JarError> {
        let mut files = Vec::new();
        for entry in &self.entries {
            let Some(name) = asset_name(&entry.name) else {
                continue;
            };
            if !pick(name) {
                continue;
            }
            let (start, chunk) = chunks
                .iter()
                .find(|(start, chunk)| {
                    (*start..*start + chunk.len() as u64).contains(&entry.offset)
                })
                .ok_or_else(|| JarError::EntryNotHeld {
                    name: entry.name.clone(),
                })?;
            let local = chunk
                .get((entry.offset - start) as usize..)
                .ok_or_else(|| JarError::EntryNotHeld {
                    name: entry.name.clone(),
                })?;
            files.push((name.to_owned(), inflate(entry, local)?));
        }
        Ok(files)
    }
}

pub(crate) fn merge(sorted: Vec<Range<u64>>) -> Vec<Range<u64>> {
    let mut merged: Vec<Range<u64>> = Vec::with_capacity(sorted.len());
    for range in sorted {
        match merged.last_mut() {
            Some(last) if last.end >= range.start => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

pub(crate) fn asset_name(name: &str) -> Option<&str> {
    name.strip_prefix("assets/")
        .filter(|name| !name.is_empty() && !name.ends_with('/'))
}

fn inflate(entry: &Entry, local: &[u8]) -> Result<Vec<u8>, JarError> {
    let (Some(LOCAL_HEADER), Some(name_len), Some(extra_len)) =
        (u32_at(local, 0), u16_at(local, 26), u16_at(local, 28))
    else {
        return Err(JarError::NoLocalHeader {
            name: entry.name.clone(),
        });
    };
    let data = 30 + name_len as usize + extra_len as usize;
    let truncated = || JarError::EntryTruncated {
        name: entry.name.clone(),
    };
    let data = usize::try_from(entry.compressed)
        .ok()
        .and_then(|compressed| local.get(data..data.checked_add(compressed)?))
        .ok_or_else(truncated)?;
    let size = usize::try_from(entry.size).map_err(|_| JarError::BadChecksum {
        name: entry.name.clone(),
    })?;
    let mut bytes = Vec::with_capacity(size.min(MAX_PREALLOCATED));
    match entry.method {
        0 => bytes.extend_from_slice(data),
        8 => {
            flate2::read::DeflateDecoder::new(data)
                .read_to_end(&mut bytes)
                .map_err(|source| JarError::Inflate {
                    name: entry.name.clone(),
                    source,
                })?;
        }
        method => {
            return Err(JarError::UnknownMethod {
                name: entry.name.clone(),
                method,
            });
        }
    }
    let mut crc = flate2::Crc::new();
    crc.update(&bytes);
    if crc.sum() != entry.crc32 || bytes.len() as u64 != entry.size {
        return Err(JarError::BadChecksum {
            name: entry.name.clone(),
        });
    }
    Ok(bytes)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{Cursor, Write};

    use zip::CompressionMethod;
    use zip::write::SimpleFileOptions;

    use super::*;

    pub fn entries(jar: &[u8], pick: impl FnMut(&str) -> bool) -> Files {
        Directory::of(jar)
            .and_then(|directory| directory.unpack(&[(0, jar)], pick))
            .unwrap()
    }

    pub fn sample_jar() -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let noise = |seed: u64, len: usize| -> Vec<u8> {
            let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            (0..len)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    (state >> 32) as u8
                })
                .collect()
        };
        let mut file = |name: &str, options, bytes: &[u8]| {
            zip.start_file(name, options).unwrap();
            zip.write_all(bytes).unwrap();
        };
        file("net/minecraft/Main.class", deflated, &noise(1, 200_000));
        file(
            "assets/minecraft/models/block/stone.json",
            deflated,
            &noise(2, 30_000),
        );
        file(
            "assets/minecraft/textures/block/stone.png",
            deflated,
            &noise(3, 40_000),
        );
        file(
            "assets/minecraft/font/default.json",
            stored,
            br#"{"providers":[{"type":"reference","id":"minecraft:include/default"}]}"#,
        );
        file(
            "assets/minecraft/font/include/default.json",
            stored,
            br#"{"providers":[{"type":"bitmap","file":"minecraft:font/ascii.png","ascent":7,"chars":["a"]},{"type":"space","advances":{" ":4}}]}"#,
        );
        file("data/minecraft/textures/fake.png", deflated, b"data");
        file(
            "data/minecraft/tags/block/fake.json",
            stored,
            br#"{"values":[]}"#,
        );
        file("version.json", stored, br#"{"id":"sample"}"#);
        file("net/minecraft/Other.class", deflated, &noise(4, 150_000));
        file(
            "assets/minecraft/textures/font/ascii.png",
            deflated,
            &noise(5, 5_000),
        );
        file(
            "assets/minecraft/textures/font/unused.png",
            deflated,
            &noise(6, 5_000),
        );
        file("assets/minecraft/lang/en_us.json", stored, br#"{"a":"b"}"#);
        drop(file);
        zip.add_directory("assets/minecraft/textures/", deflated)
            .unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn entries_keeps_only_picked_files_under_assets() {
        let kept = entries(&sample_jar(), |name| {
            name.starts_with("minecraft/textures/")
        });

        let names: Vec<&str> = kept.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "minecraft/textures/block/stone.png",
                "minecraft/textures/font/ascii.png",
                "minecraft/textures/font/unused.png"
            ]
        );
        assert_eq!(kept[0].1.len(), 40_000);
    }

    #[test]
    fn asset_spans_alone_are_enough_to_unpack_the_assets() {
        let jar = sample_jar();
        let directory = Directory::of(&jar).unwrap();
        let spans = directory.spans(|_| true);
        assert_eq!(spans.len(), 2);

        let chunks: Vec<(u64, &[u8])> = spans
            .iter()
            .map(|span| (span.start, &jar[span.start as usize..span.end as usize]))
            .collect();

        assert_eq!(
            directory.unpack(&chunks, |_| true).unwrap(),
            entries(&jar, |_| true)
        );
    }

    #[test]
    fn read_returns_the_files_under_a_prefix_by_full_name() {
        let jar = sample_jar();
        let directory = Directory::of(&jar).unwrap();

        let data = directory
            .read(&jar, |name| name.starts_with("data/minecraft/"))
            .unwrap();
        let names: Vec<&str> = data.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "data/minecraft/textures/fake.png",
                "data/minecraft/tags/block/fake.json"
            ]
        );
        assert_eq!(data[0].1, b"data");

        let textures = directory
            .read(&jar, |name| name.starts_with("assets/minecraft/textures/"))
            .unwrap();
        assert_eq!(textures.len(), 3);
        assert!(textures.iter().all(|(name, _)| !name.ends_with('/')));
    }

    #[test]
    fn read_names_the_entry_that_fails_its_crc() {
        let mut jar = sample_jar();
        let directory = Directory::of(&jar).unwrap();
        let lang = directory.entry("assets/minecraft/lang/en_us.json").unwrap();
        let local = lang.offset as usize;
        let data = local + 30 + lang.name.len() + u16_at(&jar, local + 28).unwrap() as usize;
        jar[data] ^= 0xff;

        let error = directory.read(&jar, |_| true).unwrap_err().to_string();

        assert!(
            error.contains("assets/minecraft/lang/en_us.json"),
            "{error}"
        );
        assert!(error.contains("CRC-32"), "{error}");
    }

    #[test]
    fn verify_checks_length_and_digest() {
        let bytes = b"client";
        let sha1 = sha1_hex(bytes);
        let artifact = Artifact {
            url: "",
            sha1: &sha1,
            size: 6,
        };
        assert!(verify(&artifact, bytes));
        assert!(!verify(&artifact, b"clienT"));
        assert!(!verify(
            &Artifact {
                size: 7,
                ..artifact
            },
            bytes
        ));
    }
}
