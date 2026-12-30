use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use mcrs_minecraft_client_jar::{
    Artifact, AssetObject, FontHint, Release, data_digest, directory_digest, sha1_hex, verify,
};
use mcrs_minecraft_core::Version;
use serde::{Deserialize, Serialize};

use crate::error::UpdateError;

const OBJECT_FOLDERS: [&str; 2] = [
    "minecraft/font/",
    "minecraft/textures/gui/title/background/",
];
pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Deserialize)]
struct Manifest {
    versions: Vec<Listing>,
}

#[derive(Debug, Deserialize)]
pub struct Listing {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub sha1: String,
}

#[derive(Deserialize)]
struct Package {
    downloads: Downloads,
}

#[derive(Deserialize)]
struct ServerPackage {
    downloads: ServerDownloads,
}

#[derive(Deserialize)]
struct ServerDownloads {
    server: Download,
}

#[derive(Deserialize)]
struct IndexRef {
    #[serde(rename = "assetIndex")]
    asset_index: Download,
}

#[derive(Deserialize)]
struct Downloads {
    client: Download,
}

#[derive(Debug, Deserialize)]
pub struct Download {
    pub url: String,
    pub sha1: String,
    pub size: u64,
}

pub fn releases(manifest: &[u8]) -> Result<Vec<Listing>, UpdateError> {
    let manifest: Manifest =
        serde_json::from_slice(manifest).map_err(|source| UpdateError::NotAManifest { source })?;
    Ok(manifest
        .versions
        .into_iter()
        .filter(|listing| listing.kind == "release")
        .collect())
}

pub fn resolve(manifest: &[u8], id: &str) -> Result<Listing, UpdateError> {
    let manifest: Manifest =
        serde_json::from_slice(manifest).map_err(|source| UpdateError::NotAManifest { source })?;
    manifest
        .versions
        .into_iter()
        .find(|listing| listing.id == id)
        .ok_or_else(|| UpdateError::NotListed { id: id.to_owned() })
}

pub fn client(package: &[u8]) -> Result<Download, UpdateError> {
    let package: Package = serde_json::from_slice(package).map_err(UpdateError::NoClientJar)?;
    Ok(package.downloads.client)
}

pub fn server(package: &[u8]) -> Result<Download, UpdateError> {
    let package: ServerPackage =
        serde_json::from_slice(package).map_err(UpdateError::NoServerJar)?;
    Ok(package.downloads.server)
}

pub fn asset_index(package: &[u8]) -> Result<Download, UpdateError> {
    let package: IndexRef = serde_json::from_slice(package).map_err(UpdateError::NoAssetIndex)?;
    Ok(package.asset_index)
}

#[derive(Deserialize)]
struct Index {
    objects: BTreeMap<String, IndexObject>,
}

#[derive(Deserialize)]
struct IndexObject {
    hash: String,
    size: u64,
}

pub fn index_objects(index: &[u8]) -> Result<String, UpdateError> {
    let index: Index = serde_json::from_slice(index).map_err(UpdateError::NotAnIndex)?;
    let below = |folder: &'static str| {
        index
            .objects
            .iter()
            .filter(move |(path, _)| path.starts_with(folder))
            .map(|(path, object)| AssetObject {
                path,
                sha1: &object.hash,
                size: object.size,
            })
    };
    if let Some(folder) = OBJECT_FOLDERS
        .iter()
        .find(|folder| below(folder).next().is_none())
    {
        return Err(UpdateError::NoObjectBelow { folder });
    }
    let objects: Vec<AssetObject> = OBJECT_FOLDERS
        .iter()
        .flat_map(|folder| below(folder))
        .collect();
    pretty(&objects)
}

pub fn check(url: &str, sha1: &str, size: Option<u64>, bytes: &[u8]) -> Result<(), UpdateError> {
    let matches = match size {
        Some(size) => verify(&Artifact { url, sha1, size }, bytes),
        None => sha1_hex(bytes) == sha1,
    };
    if matches {
        Ok(())
    } else {
        Err(UpdateError::DigestMismatch {
            url: url.to_owned(),
        })
    }
}

pub fn jar(
    dir: &Path,
    id: &str,
    download: &Download,
    fetch: impl FnOnce(&str) -> Result<Vec<u8>, UpdateError>,
) -> Result<Vec<u8>, UpdateError> {
    cached(
        &dir.join("versions").join(id).join(format!("{id}.jar")),
        download,
        fetch,
    )
}

pub fn cached(
    path: &Path,
    download: &Download,
    fetch: impl FnOnce(&str) -> Result<Vec<u8>, UpdateError>,
) -> Result<Vec<u8>, UpdateError> {
    let verified = |bytes: &[u8]| check(&download.url, &download.sha1, Some(download.size), bytes);
    if let Some(held) = fs::read(path).ok().filter(|held| verified(held).is_ok()) {
        return Ok(held);
    }
    let bytes = fetch(&download.url)?;
    verified(&bytes)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| UpdateError::io(parent, error))?;
    }
    let mut part = path.to_path_buf().into_os_string();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    fs::write(&part, &bytes)
        .and_then(|()| fs::rename(&part, path))
        .map_err(|error| UpdateError::io(path, error))?;
    Ok(bytes)
}

pub fn check_version(version: &[u8], id: &str) -> Result<(), UpdateError> {
    let version: Version<String> =
        serde_json::from_slice(version).map_err(UpdateError::NotAVersion)?;
    if version.id == id {
        Ok(())
    } else {
        Err(UpdateError::VersionMismatch {
            found: version.id,
            requested: id.to_owned(),
        })
    }
}

pub fn pretty(value: &impl Serialize) -> Result<String, UpdateError> {
    let mut text = serde_json::to_string_pretty(value)
        .map_err(|error| UpdateError::json("a generated document", error))?;
    text.push('\n');
    Ok(text)
}

pub fn descriptor(
    download: &Download,
    jar: &[u8],
    listing: &Listing,
    package: &[u8],
) -> Result<String, UpdateError> {
    let (directory_sha1, directory_size) = directory_digest(jar)?;
    let (data_sha1, data_size) = data_digest(jar)?;
    pretty(&Release {
        id: &listing.id,
        jar: Artifact {
            url: &download.url,
            sha1: &download.sha1,
            size: download.size,
        },
        directory: Artifact {
            url: &download.url,
            sha1: &directory_sha1,
            size: directory_size,
        },
        data: Artifact {
            url: &download.url,
            sha1: &data_sha1,
            size: data_size,
        },
        json: Artifact {
            url: &listing.url,
            sha1: &listing.sha1,
            size: package.len() as u64,
        },
        font_hint: "",
    })
}

pub fn font_hint(jar: &[u8]) -> Result<String, UpdateError> {
    let mut text = serde_json::to_string(&FontHint::of(jar, &sha1_hex(jar))?)
        .map_err(|error| UpdateError::json("a generated document", error))?;
    text.push('\n');
    Ok(text)
}

pub fn refuse_dirty(status: &str, allow_dirty: bool) -> Result<(), UpdateError> {
    if allow_dirty || status.trim().is_empty() {
        return Ok(());
    }
    Err(UpdateError::DirtyTree {
        status: status.to_owned(),
    })
}
