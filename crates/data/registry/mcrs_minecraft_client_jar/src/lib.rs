use std::fmt::Write;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
#[cfg(not(target_family = "wasm"))]
use std::sync::{MutexGuard, PoisonError};

use mcrs_zip::{Directory, ZipError};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::assets::data_spans;

mod asset_object;
mod assets;
#[cfg(not(target_family = "wasm"))]
mod data;
mod fonts;
mod jar_error;
#[cfg(not(target_family = "wasm"))]
mod native;
mod pinned_layer;
mod resource;
mod schedule;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
mod test_data_error;
#[cfg(not(target_family = "wasm"))]
mod vanilla_data_error;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
mod vanilla_files;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
mod vanilla_round_trip;
#[cfg(target_family = "wasm")]
mod web;

pub use asset_object::{AssetObject, INDEX_OBJECTS, OBJECTS};
#[cfg(not(target_family = "wasm"))]
pub use data::{ClientJar, english, vanilla_pack};
pub use fonts::{FontHint, font_files};
pub use jar_error::JarError;
#[cfg(not(target_family = "wasm"))]
pub use native::*;
pub use pinned_layer::{ObjectFailure, PinnedGroup, PinnedLayer};
pub use resource::{is_resource, is_web_resource};
pub use schedule::Stepped;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub use test_data_error::TestDataError;
#[cfg(not(target_family = "wasm"))]
pub use vanilla_data_error::VanillaDataError;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub use vanilla_files::{installed_vanilla, vanilla_file, vanilla_files};
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub use vanilla_round_trip::assert_vanilla_round_trip;
#[cfg(target_family = "wasm")]
pub use web::{Download, pinned_assets, web_objects_size};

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
    pub data: Artifact<'a>,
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
pub(crate) fn lock(mutex: &Mutex<String>) -> MutexGuard<'_, String> {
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

pub fn directory_digest(jar: &[u8]) -> Result<(String, u64), JarError> {
    let start = Directory::of(jar)?.start() as usize;
    let directory = jar.get(start..).ok_or(ZipError::DirectoryPastEnd)?;
    Ok((sha1_hex(directory), directory.len() as u64))
}

pub fn data_digest(jar: &[u8]) -> Result<(String, u64), JarError> {
    let mut data = Vec::new();
    for span in data_spans(&Directory::of(jar)?) {
        let held = jar
            .get(span.start as usize..span.end as usize)
            .ok_or(ZipError::DirectoryPastEnd)?;
        data.extend_from_slice(held);
    }
    Ok((sha1_hex(&data), data.len() as u64))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{Cursor, Write};

    use zip::CompressionMethod;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::assets::DirectoryExt;
    use mcrs_zip::Files;

    pub fn entries(jar: &[u8], pick: impl FnMut(&str) -> bool) -> Files {
        let directory = Directory::of(jar).unwrap();
        directory.unpack(&[(0, jar)], pick).unwrap()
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
        let data = local + 30 + lang.name.len();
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
