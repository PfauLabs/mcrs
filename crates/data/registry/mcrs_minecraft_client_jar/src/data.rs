use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use mcrs_minecraft_datapack::{PackStorage, ZipPack};
use mcrs_minecraft_lang::{DEPRECATED_LANGUAGE, DeprecatedKeys, EN_US, Language};
use mcrs_zip::{Directory, ZipError, ZipTree};

use crate::assets::{VERSION, data_spans};
use crate::native::{Download, FIRST_BACKOFF, candidates, download_dir};
use crate::schedule::WORKERS;
use crate::{Artifact, Progress, RELEASE, Release, VanillaDataError, lock, verify};

const DATA: &str = "data/minecraft/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientJar {
    At(PathBuf),
    Installed,
    InstalledOrDownloaded,
}

pub fn vanilla_pack(jar: &ClientJar, progress: &Progress) -> Result<PackStorage, VanillaDataError> {
    find(jar, progress, OpenJar::vanilla).map(PackStorage::Zip)
}

pub fn english(jar: &ClientJar, progress: &Progress) -> Result<Language, VanillaDataError> {
    find(jar, progress, OpenJar::english)
}

fn find<T>(
    jar: &ClientJar,
    progress: &Progress,
    read: impl Fn(OpenJar) -> Result<T, VanillaDataError>,
) -> Result<T, VanillaDataError> {
    let installed = || first(&candidates(), &RELEASE, &read);
    match jar {
        ClientJar::At(path) => OpenJar::open(path, &RELEASE).and_then(read),
        ClientJar::Installed => {
            installed().ok_or(VanillaDataError::NotInstalled { id: RELEASE.id })
        }
        ClientJar::InstalledOrDownloaded => match installed() {
            Some(found) => Ok(found),
            None => OpenJar::download(progress).and_then(read),
        },
    }
}

fn first<T>(
    paths: &[PathBuf],
    release: &Release<'static>,
    read: impl Fn(OpenJar) -> Result<T, VanillaDataError>,
) -> Option<T> {
    paths
        .iter()
        .find_map(|path| match OpenJar::open(path, release).and_then(&read) {
            Ok(found) => Some(found),
            Err(VanillaDataError::Io { source, .. }) if source.kind() == ErrorKind::NotFound => {
                None
            }
            Err(error) => {
                tracing::warn!("skipping a client jar: {error}");
                None
            }
        })
}

fn malformed(error: ZipError) -> VanillaDataError {
    VanillaDataError::MalformedJar(error.into())
}

#[derive(Debug)]
struct OpenJar {
    path: PathBuf,
    file: File,
    directory: Directory,
    data: Artifact<'static>,
}

impl OpenJar {
    fn download(progress: &Progress) -> Result<Self, VanillaDataError> {
        let dir = download_dir()?;
        let mut download =
            Download::into_dir(&RELEASE, dir.clone(), WORKERS, FIRST_BACKOFF, |_| false);
        while !download.is_finished() {
            let stepped = download.step()?;
            progress.done.store(stepped.done, Ordering::Relaxed);
            progress.total.store(stepped.total, Ordering::Relaxed);
            *lock(&progress.status) = stepped.status;
        }
        Self::open(&dir.join(format!("{}.jar", RELEASE.id)), &RELEASE)
    }

    fn open(path: &Path, release: &Release<'static>) -> Result<Self, VanillaDataError> {
        let io = |source| VanillaDataError::Io {
            path: path.to_owned(),
            source,
        };
        let not_the_release = || VanillaDataError::NotTheRelease {
            path: path.to_owned(),
            id: release.id,
        };
        let mut file = File::open(path).map_err(io)?;
        if file.metadata().map_err(io)?.len() != release.jar.size {
            return Err(not_the_release());
        }
        let start = release.jar.size.saturating_sub(release.directory.size);
        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(start)).map_err(io)?;
        file.read_to_end(&mut bytes).map_err(io)?;
        if !verify(&release.directory, &bytes) {
            return Err(not_the_release());
        }
        Ok(Self {
            path: path.to_owned(),
            file,
            directory: Directory::parse(&bytes, start).map_err(malformed)?,
            data: release.data,
        })
    }

    fn english(self) -> Result<Language, VanillaDataError> {
        let path = self.path.clone();
        let [english, deprecated] =
            [EN_US, DEPRECATED_LANGUAGE].map(|asset| format!("assets/{asset}"));
        let pack = self.pack(|entry| (entry == english || entry == deprecated).then_some(entry))?;
        let mut language = json_entry(&pack, &path, &english, Language::from_json)?;
        language.retire(&json_entry(
            &pack,
            &path,
            &deprecated,
            DeprecatedKeys::from_json,
        )?);
        Ok(language)
    }

    fn vanilla(self) -> Result<ZipPack, VanillaDataError> {
        if self.directory.entry(VERSION).is_none() {
            return Err(VanillaDataError::NoVersionFile);
        }
        if !verify(&self.data, &self.data_bytes()?) {
            return Err(VanillaDataError::Damaged { path: self.path });
        }
        self.pack(|name| match name {
            VERSION => Some(name),
            _ => name.strip_prefix(DATA),
        })
    }

    fn data_bytes(&self) -> Result<Vec<u8>, VanillaDataError> {
        let mut bytes = Vec::new();
        let mut file = &self.file;
        for span in data_spans(&self.directory) {
            file.seek(SeekFrom::Start(span.start))
                .and_then(|_| {
                    file.take(span.end.saturating_sub(span.start))
                        .read_to_end(&mut bytes)
                })
                .map_err(|source| VanillaDataError::Io {
                    path: self.path.clone(),
                    source,
                })?;
        }
        Ok(bytes)
    }

    fn pack(self, place: impl Fn(&str) -> Option<&str>) -> Result<ZipPack, VanillaDataError> {
        let files = ZipTree::new(&self.directory, place).map_err(malformed)?;
        Ok(ZipPack::new(self.file, files))
    }
}

fn json_entry<T>(
    pack: &ZipPack,
    path: &Path,
    name: &str,
    parse: impl FnOnce(&[u8]) -> Result<T, serde_json::Error>,
) -> Result<T, VanillaDataError> {
    let json = pack.read(name).map_err(|source| match source.kind() {
        ErrorKind::NotFound => VanillaDataError::NoEntry {
            name: name.to_owned(),
        },
        _ => VanillaDataError::Io {
            path: path.to_owned(),
            source,
        },
    })?;
    parse(&json).map_err(|source| VanillaDataError::MalformedEntry {
        name: name.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::tests::sample_jar;
    use crate::{Artifact, data_digest, directory_digest, sha1_hex};

    #[test]
    fn the_first_genuine_jar_holds_the_data_pack_and_the_version() {
        let jar = sample_jar();
        let mut patched = jar.clone();
        *patched.last_mut().unwrap() ^= 0xff;
        let candidates = [None, Some(b"short".as_slice()), Some(&patched), Some(&jar)];

        let (at, pack) = selected("genuine", &jar, &candidates).unwrap();

        assert_eq!(at, 3);
        for (path, bytes) in [
            ("version.json", br#"{"id":"sample"}"#.as_slice()),
            ("textures/fake.png", b"data"),
            ("tags/block/fake.json", br#"{"values":[]}"#),
        ] {
            assert_eq!(pack.read(path).unwrap(), bytes, "{path}");
        }
    }

    #[test]
    fn a_jar_with_a_damaged_data_pack_entry_gives_way_to_the_next_one() {
        let jar = sample_jar();
        let body = br#"{"values":[]}"#;
        let at = jar.windows(body.len()).position(|held| held == body);
        let mut damaged = jar.clone();
        damaged[at.unwrap()] ^= 0xff;

        let found =
            |candidates: &[Option<&[u8]>]| selected("damaged", &jar, candidates).map(|(at, _)| at);

        assert_eq!(found(&[Some(&damaged), Some(&jar)]), Some(1));
        assert_eq!(found(&[Some(&damaged)]), None);
    }

    fn selected(
        name: &str,
        genuine: &[u8],
        candidates: &[Option<&[u8]>],
    ) -> Option<(usize, ZipPack)> {
        let (directory, directory_size) = directory_digest(genuine).unwrap();
        let (data, data_size) = data_digest(genuine).unwrap();
        let artifact = |sha1: String, size| Artifact {
            url: "",
            sha1: sha1.leak(),
            size,
        };
        let release = Release {
            id: "sample",
            jar: artifact(sha1_hex(genuine), genuine.len() as u64),
            directory: artifact(directory, directory_size),
            data: artifact(data, data_size),
            json: artifact(String::new(), 0),
            font_hint: "",
        };
        let dir =
            std::env::temp_dir().join(format!("mcrs_client_jar-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let paths: Vec<PathBuf> = (0..candidates.len())
            .map(|at| dir.join(at.to_string()))
            .collect();
        for (path, bytes) in paths.iter().zip(candidates) {
            if let Some(bytes) = bytes {
                fs::write(path, bytes).unwrap();
            }
        }
        let found = first(&paths, &release, |jar| {
            let at = paths.iter().position(|path| *path == jar.path).unwrap();
            Ok((at, jar.vanilla()?))
        });
        fs::remove_dir_all(&dir).unwrap();
        found
    }
}
