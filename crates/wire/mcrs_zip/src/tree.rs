use std::ops::Range;

use crate::{Directory, Entry, ZipError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeFile {
    entry: Entry,
    extent: Range<u64>,
}

impl TreeFile {
    pub(crate) fn path(&self) -> &str {
        &self.entry.name
    }

    pub fn extent(&self) -> Range<u64> {
        self.extent.clone()
    }

    pub fn inflate(&self, extent: &[u8]) -> Result<Vec<u8>, ZipError> {
        self.entry.inflate(extent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeChild<'a> {
    File(&'a str),
    Directory(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipTree {
    files: Vec<TreeFile>,
}

impl ZipTree {
    pub fn new(
        directory: &Directory,
        place: impl Fn(&str) -> Option<&str>,
    ) -> Result<Self, ZipError> {
        let placed: Vec<(&Entry, &str)> = directory
            .entries()
            .iter()
            .filter(|entry| !entry.name.ends_with('/'))
            .filter_map(|entry| Some((entry, place(&entry.name)?)))
            .collect();
        Self::of(directory, &placed)
    }

    fn of(directory: &Directory, placed: &[(&Entry, &str)]) -> Result<Self, ZipError> {
        let mut files = Vec::with_capacity(placed.len());
        for &(entry, path) in placed {
            let name = || entry.name.clone();
            if !is_plain(path) {
                return Err(ZipError::UnsafePath { name: name() });
            }
            let extent = directory.extent(entry);
            if extent.end > directory.start() || extent.is_empty() {
                return Err(ZipError::EntryPastEnd { name: name() });
            }
            let entry = Entry {
                name: path.to_owned(),
                ..entry.clone()
            };
            files.push(TreeFile { entry, extent });
        }
        files.sort_unstable_by(|a, b| a.path().cmp(b.path()));
        if let Some(pair) = files.windows(2).find_map(|pair| match pair {
            [a, b] if a.path() == b.path() => Some(a.path().to_owned()),
            _ => None,
        }) {
            return Err(ZipError::Duplicate { name: pair });
        }
        let tree = Self { files };
        match tree.files.iter().find(|file| tree.holds(file.path())) {
            Some(file) => Err(ZipError::FileIsDirectory {
                name: file.path().to_owned(),
            }),
            None => Ok(tree),
        }
    }

    pub fn file(&self, path: &str) -> Option<&TreeFile> {
        self.files
            .binary_search_by(|file| file.path().cmp(path))
            .ok()
            .and_then(|at| self.files.get(at))
    }

    pub fn children<'a>(
        &'a self,
        directory: &str,
    ) -> Option<impl Iterator<Item = TreeChild<'a>> + use<'a>> {
        let mut rest = self.below(directory);
        let prefix = rest.first().and_then(|file| {
            file.path()
                .len()
                .checked_sub(below_directory(file.path(), directory)?.len())
        })?;
        Some(std::iter::from_fn(move || {
            let (first, after) = rest.split_first()?;
            let below = first.path().get(prefix..)?;
            match below.split_once('/') {
                None => {
                    rest = after;
                    Some(TreeChild::File(below))
                }
                Some((name, _)) => {
                    let end = rest.partition_point(|file| {
                        file.path()
                            .get(prefix..)
                            .is_some_and(|path| below_directory(path, name).is_some())
                    });
                    rest = rest.get(end..)?;
                    Some(TreeChild::Directory(name))
                }
            }
        }))
    }

    pub fn holds(&self, directory: &str) -> bool {
        !self.below(directory).is_empty()
    }

    fn below(&self, directory: &str) -> &[TreeFile] {
        let is_below = |file: &TreeFile| below_directory(file.path(), directory).is_some();
        let start = if directory.is_empty() {
            0
        } else {
            self.files.partition_point(|file| {
                file.path()
                    .bytes()
                    .lt(directory.bytes().chain(std::iter::once(b'/')))
            })
        };
        let from = self.files.get(start..).unwrap_or_default();
        from.get(..from.partition_point(is_below))
            .unwrap_or_default()
    }
}

fn below_directory<'a>(path: &'a str, directory: &str) -> Option<&'a str> {
    if directory.is_empty() {
        Some(path)
    } else {
        path.strip_prefix(directory)?.strip_prefix('/')
    }
}

fn is_plain(path: &str) -> bool {
    path.split('/')
        .all(|part| !matches!(part, "" | "." | "..") && !part.contains(['\\', ':', '\0']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_refuses_paths_that_a_directory_cannot_hold() {
        let unsafe_path = |name: &str| ZipError::UnsafePath {
            name: format!("data/{name}"),
        };
        let duplicate = |name: &str| ZipError::Duplicate { name: name.into() };
        let file_is_directory = |name: &str| ZipError::FileIsDirectory { name: name.into() };
        for (paths, expected) in [
            (["a", "../a"], unsafe_path("../a")),
            (["a", "b/../../a"], unsafe_path("b/../../a")),
            (["a", "b/./c"], unsafe_path("b/./c")),
            (["a", "b//c"], unsafe_path("b//c")),
            (["a", "/etc/a"], unsafe_path("/etc/a")),
            (["a", "b\\c"], unsafe_path("b\\c")),
            (["a", "C:/b"], unsafe_path("C:/b")),
            (["a", "b\0"], unsafe_path("b\0")),
            (["b/a", "b/a"], duplicate("b/a")),
            (["b", "b/a"], file_is_directory("b")),
            (["b/c/a", "b/c"], file_is_directory("b/c")),
        ] {
            let error = tree(&paths).unwrap_err();
            assert_eq!(error.to_string(), expected.to_string(), "{paths:?}");
        }
        assert!(tree(&["b", "b-c", "b.d/a", "bc/a"]).is_ok());
    }

    fn tree(paths: &[&str]) -> Result<ZipTree, ZipError> {
        let entries = paths.iter().zip(0..).map(|(path, offset)| Entry {
            name: format!("data/{path}"),
            offset,
            method: 0,
            crc32: 0,
            compressed: 0,
            size: 0,
        });
        let directory = Directory::new(entries.collect(), paths.len() as u64);
        ZipTree::new(&directory, |name| name.strip_prefix("data/"))
    }
}
