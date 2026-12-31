use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use bevy::asset::AssetServer;
use bevy::asset::io::memory::{Dir, MemoryAssetReader};
use bevy::asset::io::{AssetSourceId, ErasedAssetReader};
use bevy::tasks::futures_lite::StreamExt;

use crate::block_entity_error::BlockEntityError;
use crate::block_entity_model::{BlockEntityModels, DATA_DIRECTORY, GEOMETRY_DIRECTORY};
use crate::vanilla_source::fill;
use mcrs_minecraft_block::definition::CORPUS_DIRECTORY;
use mcrs_minecraft_client_jar::is_resource;
use mcrs_minecraft_datapack::PackDiagnostic;
use mcrs_minecraft_resource_pack::{PackContents, PackError, PackFiles, StackedFiles};

const PACK_METADATA: &str = "pack.mcmeta";
const OWN_TEXTURES: &str = "mcrs/textures";
const BLOCK_ENTITY_DIRECTORIES: [&str; 3] = [DATA_DIRECTORY, GEOMETRY_DIRECTORY, CORPUS_DIRECTORY];

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PackLoadError {
    NoSource { source: String, reason: String },
    Read { path: String, reason: String },
    Pack(PackError),
    Corpus(Vec<PackError>),
}

impl fmt::Display for PackLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackLoadError::NoSource { source, reason } => {
                write!(f, "no {source} asset source: {reason}")
            }
            PackLoadError::Read { path, reason } => write!(f, "cannot read {path}: {reason}"),
            PackLoadError::Pack(error) => error.fmt(f),
            PackLoadError::Corpus(failures) => {
                write!(f, "{} corpus files do not load:", failures.len())?;
                failures.iter().try_for_each(|error| write!(f, " {error};"))
            }
        }
    }
}

impl Error for PackLoadError {}

impl From<PackError> for PackLoadError {
    fn from(error: PackError) -> Self {
        PackLoadError::Pack(error)
    }
}

#[derive(Clone, Debug)]
pub struct ResourcePack {
    pub id: String,
    pub root: Dir,
}

#[derive(Default, Debug)]
pub struct ResourceSet {
    files: PackFiles,
    block_entity_models: BlockEntityModels,
}

#[derive(Debug)]
pub(crate) struct LoadedResourceSet {
    pub set: ResourceSet,
    pub block_entity_errors: Vec<BlockEntityError>,
    pub diagnostics: Vec<PackDiagnostic>,
    pub empty_packs: Vec<String>,
}

impl From<PackFiles> for ResourceSet {
    fn from(files: PackFiles) -> Self {
        Self {
            files,
            block_entity_models: BlockEntityModels::default(),
        }
    }
}

impl ResourceSet {
    pub(crate) async fn load(
        assets: &AssetServer,
        base: Dir,
        packs: Vec<ResourcePack>,
    ) -> Result<LoadedResourceSet, PackLoadError> {
        let own =
            assets
                .get_source(AssetSourceId::Default)
                .map_err(|error| PackLoadError::NoSource {
                    source: "default".to_owned(),
                    reason: error.to_string(),
                })?;
        fill(
            &base,
            read_tree(own.reader(), OWN_TEXTURES, |_| true).await?,
        );
        let StackedPacks {
            stacked,
            empty_packs,
        } = stack_packs(base, packs).await?;
        let mut layer = HashMap::new();
        for directory in BLOCK_ENTITY_DIRECTORIES {
            layer.extend(read_tree(own.reader(), directory, |_| true).await?);
        }
        let loaded = BlockEntityModels::from_files(&layer);
        Ok(LoadedResourceSet {
            set: Self {
                block_entity_models: loaded.models,
                ..stacked.files.into()
            },
            block_entity_errors: loaded.errors,
            diagnostics: stacked.diagnostics,
            empty_packs,
        })
    }

    #[must_use]
    pub fn block_entity_models(&self) -> &BlockEntityModels {
        &self.block_entity_models
    }

    #[must_use]
    pub fn files(&self) -> &PackFiles {
        &self.files
    }

    pub fn from_files(
        files: impl IntoIterator<Item = (String, Vec<u8>)>,
    ) -> Result<Self, PackError> {
        let mut set = Self::default();
        for (path, bytes) in files {
            if is_resource(&path) {
                set.add_file(&path, bytes)?;
            }
        }
        Ok(set)
    }

    pub fn add_file(&mut self, path: &str, bytes: Vec<u8>) -> Result<(), PackError> {
        self.files.add_file(path, bytes)
    }

    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.files.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    #[must_use]
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path)
    }

    pub fn read(&self, path: &str) -> Result<&[u8], PackError> {
        self.files.read(path)
    }

    pub fn entries<'a>(
        &'a self,
        folder: &'a str,
        extension: &'a str,
    ) -> impl Iterator<Item = (String, &'a [u8])> + 'a {
        self.files.entries(folder, extension)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn corpus() -> Result<&'static Self, &'static PackLoadError> {
        static SET: std::sync::LazyLock<Result<ResourceSet, PackLoadError>> =
            std::sync::LazyLock::new(ResourceSet::read_corpus);
        SET.as_ref()
    }

    #[cfg(any(test, feature = "test-support"))]
    fn read_corpus() -> Result<Self, PackLoadError> {
        let mut set = Self::default();
        let mut failures = Vec::new();
        for (path, bytes) in crate::vanilla_source::resource_files() {
            if is_resource(path)
                && let Err(error) = set.add_file(path, bytes.clone())
            {
                failures.push(error);
            }
        }
        if !failures.is_empty() {
            return Err(PackLoadError::Corpus(failures));
        }
        let Some(workspace) = mcrs_minecraft_fixtures::workspace_root() else {
            return Err(PackLoadError::NoSource {
                source: "workspace".to_owned(),
                reason: "no ancestor of the working directory holds assets/minecraft/version.json"
                    .to_owned(),
            });
        };
        let root = workspace.join("assets");
        let mut layer = HashMap::new();
        for directory in BLOCK_ENTITY_DIRECTORIES {
            let mut pending = vec![root.join(directory)];
            while let Some(at) = pending.pop() {
                let Ok(entries) = std::fs::read_dir(&at) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        pending.push(path);
                    } else if let (Ok(key), Ok(bytes)) =
                        (path.strip_prefix(&root), std::fs::read(&path))
                    {
                        layer.insert(key.to_string_lossy().replace('\\', "/"), bytes);
                    }
                }
            }
        }
        set.block_entity_models = BlockEntityModels::from_files(&layer).models;
        Ok(set)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn shared_corpus() -> Result<std::sync::Arc<Self>, PackLoadError> {
        static SET: std::sync::LazyLock<Result<std::sync::Arc<ResourceSet>, PackLoadError>> =
            std::sync::LazyLock::new(|| ResourceSet::read_corpus().map(std::sync::Arc::new));
        SET.clone()
    }
}

struct StackedPacks {
    stacked: StackedFiles,
    empty_packs: Vec<String>,
}

async fn stack_packs(base: Dir, packs: Vec<ResourcePack>) -> Result<StackedPacks, PackLoadError> {
    let base = read_pack(base).await?;
    let mut above = Vec::with_capacity(packs.len());
    let mut empty_packs = Vec::new();
    for ResourcePack { id, root } in packs {
        let files = read_pack(root).await?;
        if !supplies_resources(&files) {
            empty_packs.push(id.clone());
        }
        above.push(PackContents { id, files });
    }
    Ok(StackedPacks {
        stacked: PackFiles::from_packs(base, above),
        empty_packs,
    })
}

async fn read_pack(root: Dir) -> Result<Vec<(String, Vec<u8>)>, PackLoadError> {
    read_tree(&MemoryAssetReader { root }, "", |path| {
        path == PACK_METADATA || is_pack_resource(path) || is_overlay_resource(path)
    })
    .await
}

fn is_pack_resource(path: &str) -> bool {
    path.strip_prefix("assets/").is_some_and(is_resource)
}

fn is_overlay_resource(path: &str) -> bool {
    path.split_once('/')
        .is_some_and(|(_, path)| is_pack_resource(path))
}

fn supplies_resources(files: &[(String, Vec<u8>)]) -> bool {
    files
        .iter()
        .any(|(path, _)| path == PACK_METADATA || is_pack_resource(path))
}

async fn read_tree(
    reader: &dyn ErasedAssetReader,
    directory: &str,
    wanted: impl Fn(&str) -> bool,
) -> Result<Vec<(String, Vec<u8>)>, PackLoadError> {
    let mut files = Vec::new();
    let mut pending = vec![PathBuf::from(directory)];
    while let Some(directory) = pending.pop() {
        let Ok(mut listing) = reader.read_directory(&directory).await else {
            continue;
        };
        while let Some(entry) = listing.next().await {
            let Some(name) = entry.file_name() else {
                continue;
            };
            let path = directory.join(name);
            let is_directory =
                reader
                    .is_directory(&path)
                    .await
                    .map_err(|error| PackLoadError::Read {
                        path: path.display().to_string(),
                        reason: error.to_string(),
                    })?;
            if is_directory {
                pending.push(path);
                continue;
            }
            let name = path.to_string_lossy().replace('\\', "/");
            if wanted(&name) {
                files.push((name, read_whole(reader, &path).await?));
            }
        }
    }
    Ok(files)
}

async fn read_whole(reader: &dyn ErasedAssetReader, path: &Path) -> Result<Vec<u8>, PackLoadError> {
    use bevy::asset::io::Reader;
    let mut bytes = Vec::new();
    let mut file = reader
        .read(path)
        .await
        .map_err(|error| PackLoadError::Read {
            path: path.display().to_string(),
            reason: error.to_string(),
        })?;
    file.read_to_end(&mut bytes)
        .await
        .map_err(|error| PackLoadError::Read {
            path: path.display().to_string(),
            reason: error.to_string(),
        })?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use bevy::tasks::block_on;

    use super::*;

    #[test]
    fn packs_in_nested_directories_stack_by_resource_path() {
        const STONE: &str = "minecraft/models/block/stone.json";
        let base = Dir::default();
        base.insert_asset_text(&Path::new("assets").join(STONE), "base");
        let pack = |id: &str, assets: &str| {
            let host = Dir::default();
            host.insert_asset_text(&Path::new("packs/a").join(assets).join(STONE), id);
            ResourcePack {
                id: id.to_owned(),
                root: host.get_dir(Path::new("packs/a")).unwrap(),
            }
        };

        let major = mcrs_minecraft_core::VERSION.pack_version.resource_major;
        let filter = Dir::default();
        filter.insert_asset_text(
            Path::new(PACK_METADATA),
            &format!(
                r#"{{"pack":{{"description":"x","min_format":{major},"max_format":{major}}},"filter":{{"block":[{{"path":"no"}}]}}}}"#
            ),
        );

        let StackedPacks {
            stacked,
            empty_packs,
        } = block_on(stack_packs(
            base,
            vec![
                pack("above", "assets"),
                pack("no root", ""),
                pack("too deep", "b/assets"),
                ResourcePack {
                    id: "filter".to_owned(),
                    root: filter,
                },
            ],
        ))
        .unwrap();

        assert_eq!(stacked.diagnostics, []);
        let files = &stacked.files;
        let stack: Vec<(&str, &[u8])> = files
            .stack(STONE)
            .iter()
            .map(|file| (files.pack_id(file), file.bytes.as_slice()))
            .collect();
        assert_eq!(
            stack,
            [("vanilla", b"base".as_slice()), ("above", b"above")]
        );
        assert_eq!(files.len(), 1);
        assert_eq!(empty_packs, ["no root", "too deep"]);
    }

    #[test]
    fn adding_a_path_twice_is_rejected() {
        let mut set = ResourceSet::from_files([(
            "minecraft/models/block/stone.json".to_owned(),
            b"{}".to_vec(),
        )])
        .unwrap();
        assert!(set.get("minecraft/models/block/stone.json").is_some());
        assert!(
            set.add_file("minecraft/models/block/stone.json", Vec::new())
                .is_err()
        );
        assert!(
            set.add_file("mcrs/models/block/extra.json", Vec::new())
                .is_ok()
        );
    }

    #[test]
    fn entries_name_each_file_of_a_folder_by_its_identifier() {
        let set = ResourceSet::from_files(
            [
                ("minecraft/items/stick.json", "a"),
                ("minecraft/items/sub/apple.json", "b"),
                ("minecraft/itemsx/no.json", "c"),
                ("minecraft/data/items/no.json", "d"),
            ]
            .into_iter()
            .map(|(path, text)| (path.to_owned(), text.as_bytes().to_vec())),
        )
        .unwrap();
        let ids: Vec<String> = set.entries("items", "json").map(|(id, _)| id).collect();
        assert_eq!(ids, ["minecraft:stick", "minecraft:sub/apple"]);
    }
}
