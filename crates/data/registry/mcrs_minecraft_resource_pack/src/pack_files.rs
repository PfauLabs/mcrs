use std::collections::BTreeMap;

use mcrs_minecraft_datapack::{
    AvailablePack, Features, PackContent, PackDiagnostic, PackIndex, PackSelection, PackType,
    StackMode, VANILLA_PACK, pack_stack,
};
use mcrs_minecraft_lang::{DEPRECATED_LANGUAGE, EN_US};

use crate::pack_error::PackError;
use crate::png_error::PngError;
use crate::rgba_image::RgbaImage;

const PACK_METADATA: &str = "pack.mcmeta";
const TEXTURE_METADATA: &str = ".mcmeta";
const UNFILTERED: [&str; 2] = [EN_US, DEPRECATED_LANGUAGE];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackFile {
    pub pack: PackIndex,
    pub bytes: Vec<u8>,
}

impl StackFile {
    #[must_use]
    pub fn is_base(&self) -> bool {
        self.pack == PackIndex::LOWEST
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackContents {
    pub id: String,
    pub files: Vec<(String, Vec<u8>)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackedFiles {
    pub files: PackFiles,
    pub diagnostics: Vec<PackDiagnostic>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataPack<'a> {
    pub index: PackIndex,
    pub id: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackFiles {
    files: BTreeMap<String, Vec<StackFile>>,
    hidden: BTreeMap<String, PackIndex>,
    packs: Vec<String>,
    unfiltered: BTreeMap<&'static str, Vec<u8>>,
}

impl PackFiles {
    #[must_use]
    pub fn from_packs(base: Vec<(String, Vec<u8>)>, above: Vec<PackContents>) -> StackedFiles {
        let mut contents = mcrs_minecraft_datapack::PackFiles::default();
        let mut diagnostics = Vec::new();
        let mut available = vec![AvailablePack::vanilla()];
        let mut enabled = vec![VANILLA_PACK.to_owned()];
        let mut unfiltered = BTreeMap::new();
        for (path, bytes) in base {
            let name = path.strip_prefix("assets/");
            if let Some(kept) = UNFILTERED.into_iter().find(|kept| name == Some(kept)) {
                unfiltered.insert(kept, bytes.clone());
            }
            contents.insert(VANILLA_PACK, path, bytes);
        }
        for PackContents { id, files } in above {
            if enabled.contains(&id) {
                diagnostics.push(PackDiagnostic::UnavailablePack {
                    pack: id,
                    reason: "another pack has this id".to_owned(),
                });
                continue;
            }
            let mut metadata = None;
            for (path, bytes) in files {
                if path == PACK_METADATA {
                    metadata = Some(bytes);
                } else {
                    contents.insert(&id, path, bytes);
                }
            }
            available.push(AvailablePack::embedded(id.clone(), metadata));
            enabled.push(id);
        }
        let selected = pack_stack(
            PackType::Resource,
            &PackSelection {
                enabled,
                disabled: Vec::new(),
            },
            &available,
            &Features::vanilla(),
            StackMode::Normal,
        );
        diagnostics.extend(selected.diagnostics);
        let listing = selected.stack.files(&mut contents);
        diagnostics.extend(listing.diagnostics);
        let mut files: BTreeMap<String, Vec<StackFile>> = BTreeMap::new();
        for file in listing.visible {
            if let PackContent::Bytes(bytes) = file.content {
                files
                    .entry(format!("{}/{}", file.namespace, file.relative))
                    .or_default()
                    .push(StackFile {
                        pack: file.pack,
                        bytes: bytes.into_owned(),
                    });
            }
        }
        let mut hidden: BTreeMap<String, PackIndex> = BTreeMap::new();
        for file in listing.hidden {
            let path = format!("{}/{}", file.namespace, file.relative);
            if !files.contains_key(&path) {
                let by = hidden.entry(path).or_insert(file.by);
                *by = file.by.max(*by);
            }
        }
        let packs = selected.stack.packs().iter();
        StackedFiles {
            files: Self {
                files,
                hidden,
                packs: packs.map(|pack| pack.id().to_owned()).collect(),
                unfiltered,
            },
            diagnostics,
        }
    }

    pub fn add_file(&mut self, path: &str, bytes: Vec<u8>) -> Result<(), PackError> {
        let stack = self.files.entry(path.to_owned()).or_default();
        if !stack.is_empty() {
            return Err(PackError::Duplicate {
                path: path.to_owned(),
            });
        }
        if let Some(kept) = UNFILTERED.into_iter().find(|kept| path == *kept) {
            self.unfiltered.insert(kept, bytes.clone());
        }
        stack.push(StackFile {
            pack: PackIndex::LOWEST,
            bytes,
        });
        Ok(())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    #[must_use]
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.stack(path).last().map(|file| file.bytes.as_slice())
    }

    pub fn read(&self, path: &str) -> Result<&[u8], PackError> {
        self.winning(path).map(|file| file.bytes.as_slice())
    }

    #[must_use]
    pub fn stack(&self, path: &str) -> &[StackFile] {
        self.files.get(path).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn pack_id(&self, file: &StackFile) -> &str {
        self.id(file.pack)
    }

    fn id(&self, pack: PackIndex) -> &str {
        self.packs
            .get(pack.index())
            .map_or(VANILLA_PACK, String::as_str)
    }

    #[must_use]
    pub fn data_pack(&self, path: &str) -> Option<DataPack<'_>> {
        let winning = self.stack(path).last().map(|file| file.pack);
        let index = winning.or_else(|| self.hidden.get(path).copied())?;
        Some(DataPack {
            index,
            id: self.id(index),
        })
    }

    pub fn image(&self, path: &str) -> Result<RgbaImage, PackError> {
        self.decoded(path, RgbaImage::decode_png)
    }

    pub fn image_within(&self, path: &str, limit: u32) -> Result<RgbaImage, PackError> {
        self.decoded(path, |bytes| RgbaImage::decode_png_within(bytes, limit))
    }

    fn decoded(
        &self,
        path: &str,
        decode: impl Fn(&[u8]) -> Result<RgbaImage, PngError>,
    ) -> Result<RgbaImage, PackError> {
        let file = self.winning(path)?;
        decode(&file.bytes).map_err(|error| PackError::Image {
            path: path.to_owned(),
            pack: self.pack_id(file).to_owned(),
            error,
        })
    }

    fn winning(&self, path: &str) -> Result<&StackFile, PackError> {
        self.stack(path).last().ok_or_else(|| PackError::Missing {
            path: path.to_owned(),
        })
    }

    #[must_use]
    pub fn unfiltered(&self, path: &str) -> Option<&[u8]> {
        self.unfiltered.get(path).map(Vec::as_slice)
    }

    pub fn stacks<'a>(
        &'a self,
        folder: &'a str,
        extension: &'a str,
    ) -> impl Iterator<Item = (String, &'a [StackFile])> + 'a {
        self.files.iter().filter_map(move |(path, stack)| {
            let (namespace, rest) = path.split_once('/')?;
            let rest = rest.strip_prefix(folder)?.strip_prefix('/')?;
            let id = rest.strip_suffix(extension)?.strip_suffix('.')?;
            Some((format!("{namespace}:{id}"), stack.as_slice()))
        })
    }

    pub fn entries<'a>(
        &'a self,
        folder: &'a str,
        extension: &'a str,
    ) -> impl Iterator<Item = (String, &'a [u8])> + 'a {
        self.stacks(folder, extension)
            .filter_map(|(id, stack)| Some((id, stack.last()?.bytes.as_slice())))
    }

    #[must_use]
    pub fn metadata(&self, texture: &str) -> Option<&StackFile> {
        let texture_pack = self.stack(texture).last()?.pack;
        let metadata = self.stack(&format!("{texture}{TEXTURE_METADATA}")).last()?;
        (metadata.pack >= texture_pack).then_some(metadata)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTURE: &str = "minecraft/textures/block/a.png";
    const METADATA: &str = "minecraft/textures/block/a.png.mcmeta";

    fn stacked(packs: [&[&str]; 2], metadata: Option<&str>) -> StackedFiles {
        let [base, mut above] = packs.map(|paths| {
            paths
                .iter()
                .map(|path| (format!("assets/{path}"), path.as_bytes().to_vec()))
                .collect::<Vec<_>>()
        });
        for (path, bytes) in &mut above {
            *bytes = format!("above {path}").into_bytes();
        }
        above.extend(metadata.map(|text| (PACK_METADATA.to_owned(), text.as_bytes().to_vec())));
        PackFiles::from_packs(
            base,
            vec![PackContents {
                id: "above".to_owned(),
                files: above,
            }],
        )
    }

    fn origins<'a>(files: &'a PackFiles, path: &str) -> Vec<(&'a str, bool)> {
        files
            .stack(path)
            .iter()
            .map(|file| (files.pack_id(file), file.is_base()))
            .collect()
    }

    #[test]
    fn the_highest_pack_wins_and_the_stack_keeps_every_file() {
        let StackedFiles { files, diagnostics } = stacked([&[TEXTURE, METADATA], &[TEXTURE]], None);
        assert_eq!(diagnostics, []);
        assert_eq!(
            files.get(TEXTURE),
            Some(format!("above assets/{TEXTURE}").as_bytes())
        );
        assert_eq!(
            origins(&files, TEXTURE),
            [("vanilla", true), ("above", false)]
        );
        assert_eq!(files.stack("minecraft/textures/block/b.png"), []);
    }

    #[test]
    fn metadata_comes_from_the_pack_of_the_texture_or_above() {
        let above = format!("above assets/{METADATA}");
        let cases: [([&[&str]; 2], Option<&str>); 5] = [
            ([&[METADATA], &[TEXTURE]], None),
            ([&[TEXTURE], &[METADATA]], Some(&above)),
            ([&[TEXTURE, METADATA], &[]], Some(METADATA)),
            ([&[TEXTURE, METADATA], &[METADATA]], Some(&above)),
            ([&[TEXTURE, METADATA], &[TEXTURE]], None),
        ];
        for (packs, expected) in cases {
            assert_eq!(
                stacked(packs, None)
                    .files
                    .metadata(TEXTURE)
                    .map(|file| file.bytes.as_slice()),
                expected.map(str::as_bytes),
                "{packs:?}"
            );
        }
    }

    #[test]
    fn a_filter_hides_the_base_language_and_keeps_its_file_and_its_deprecated_keys() {
        let packs: [&[&str]; 2] = [&UNFILTERED, &UNFILTERED];
        let major = mcrs_minecraft_core::VERSION.pack_version.resource_major;
        let filter = format!(
            r#"{{"pack":{{"description":"x","min_format":{major},"max_format":{major}}},"filter":{{"block":[{{"path":"^lang/"}}]}}}}"#
        );
        let StackedFiles { files, diagnostics } = stacked(packs, Some(&filter));
        assert_eq!(diagnostics, []);
        assert_eq!(origins(&files, EN_US), [("above", false)]);
        for path in UNFILTERED {
            assert_eq!(files.unfiltered(path), Some(path.as_bytes()));
        }
    }

    #[test]
    fn a_pack_with_the_id_of_another_pack_is_skipped() {
        let pack = |id: &str| PackContents {
            id: id.to_owned(),
            files: vec![(format!("assets/{TEXTURE}"), Vec::new())],
        };
        let StackedFiles { files, diagnostics } =
            PackFiles::from_packs(Vec::new(), vec![pack("a"), pack("a"), pack(VANILLA_PACK)]);
        assert_eq!(origins(&files, TEXTURE), [("a", false)]);
        assert_eq!(
            diagnostics,
            ["a", VANILLA_PACK].map(|id| PackDiagnostic::UnavailablePack {
                pack: id.to_owned(),
                reason: "another pack has this id".to_owned(),
            })
        );
    }
}
