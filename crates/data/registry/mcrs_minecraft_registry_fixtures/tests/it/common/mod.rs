use std::collections::BTreeMap;

use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_client_jar::vanilla_dir;
use mcrs_minecraft_datapack::{DirectoryEntry, DirectoryPacks, PackSource, ReadError};
use mcrs_minecraft_item::Items;
use mcrs_minecraft_registries::Diagnostics;
use mcrs_minecraft_registries::{Registries, Resolve};
pub use mcrs_minecraft_registry_fixtures::{
    assets, datapack_report, loaded_names, read_named, tag_members,
};
use mcrs_minecraft_registry_fixtures::{load_registries, test_additions, test_corpus};
use mcrs_minecraft_registry_load::{Loaded, RegistryAdditions, RegistryLoadError, load_stacked};

pub fn write_named<T: Resolve>(set: &Registries, value: &T) -> T::Named {
    value.name(set).unwrap_or_else(|e| panic!("{e}"))
}

pub fn items() -> &'static Items {
    &test_corpus().1
}

pub fn corpus() -> &'static BlockDefinitions {
    &test_corpus().0
}

pub fn assert_no_mismatches(what: &str, mismatches: Vec<String>) {
    assert!(
        mismatches.is_empty(),
        "{} {what}:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

pub fn directory_packs() -> DirectoryPacks {
    DirectoryPacks::new(
        assets().unwrap(),
        vanilla_dir()
            .expect("the vanilla data pack is installed")
            .to_owned(),
    )
}

pub const TEST_PACK: &str = "mcrs/datapacks/zz_test";

pub struct WithFiles {
    base: DirectoryPacks,
    files: BTreeMap<String, Option<Vec<u8>>>,
    hidden: Vec<String>,
    packs: Vec<String>,
}

impl WithFiles {
    pub fn over_assets() -> Self {
        Self {
            base: directory_packs(),
            files: BTreeMap::new(),
            hidden: Vec::new(),
            packs: Vec::new(),
        }
    }

    pub fn with<P, B>(mut self, path: P, bytes: B) -> Self
    where
        P: Into<String>,
        B: Into<Vec<u8>>,
    {
        self.files.insert(path.into(), Some(bytes.into()));
        self
    }

    pub fn unreadable(mut self, path: &str) -> Self {
        self.files.insert(path.to_owned(), None);
        self
    }

    pub fn pack(mut self, root: &str) -> Self {
        let metadata =
            std::fs::read(assets().unwrap().join("mcrs/datapacks/beta/pack.mcmeta")).unwrap();
        if let Some(name) = root.strip_prefix("mcrs/datapacks/") {
            self.packs.push(name.to_owned());
        }
        self.with(format!("{root}/pack.mcmeta"), metadata)
    }

    pub fn additions(&self) -> RegistryAdditions {
        let mut additions = test_additions();
        additions.local_packs.extend(self.packs.iter().cloned());
        additions
    }

    pub fn test_pack<P: AsRef<str>, T: AsRef<str>>(files: &[(P, T)]) -> Self {
        files.iter().fold(
            Self::over_assets().pack(TEST_PACK),
            |source, (path, text)| {
                source.with(
                    format!("{TEST_PACK}/{}", path.as_ref()),
                    text.as_ref().as_bytes(),
                )
            },
        )
    }

    pub fn hiding(mut self, directory: &str) -> Self {
        self.hidden.push(directory.to_owned());
        self
    }

    fn is_hidden(&self, path: &str) -> bool {
        self.hidden.iter().any(|hidden| {
            path == hidden
                || path
                    .strip_prefix(hidden.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    }

    pub fn load(&self) -> Result<(Registries, Diagnostics), RegistryLoadError> {
        load_registries(self, self.additions())
    }

    pub fn load_stacked(&self) -> Result<Loaded, RegistryLoadError> {
        load_stacked(self, self.additions())
    }
}

impl PackSource for WithFiles {
    fn read(&self, path: &str) -> Result<Vec<u8>, ReadError> {
        match self.files.get(path) {
            Some(Some(bytes)) => Ok(bytes.clone()),
            Some(None) => Err(ReadError::new(path, "unreadable")),
            None if self.is_hidden(path) => Err(ReadError::new(path, "hidden")),
            None => self.base.read(path),
        }
    }

    fn list(&self, directory: &str) -> Result<Vec<DirectoryEntry>, ReadError> {
        let mut listed = if self.is_hidden(directory) {
            Vec::new()
        } else {
            self.base.list(directory)?
        };
        listed.retain(|entry| !self.is_hidden(&format!("{directory}/{}", entry.name)));
        let prefix = format!("{directory}/");
        for path in self.files.keys() {
            let Some(rest) = path.strip_prefix(&prefix) else {
                continue;
            };
            let (name, directory) = match rest.split_once('/') {
                Some((name, _)) => (name, true),
                None => (rest, false),
            };
            if !listed.iter().any(|entry| entry.name == name) {
                listed.push(DirectoryEntry {
                    name: name.to_owned(),
                    directory,
                });
            }
        }
        Ok(listed)
    }
}
