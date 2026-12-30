use std::ops::Range;

use crate::entry::{Packed, inflate};
use crate::{Directory, Entry, ZipError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    name_end: u32,
    start: u32,
    len: u32,
    compressed: u32,
    size: u32,
    crc32: u32,
    method: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeFile<'a> {
    path: &'a str,
    row: &'a Row,
}

impl TreeFile<'_> {
    pub fn extent(&self) -> Range<u64> {
        let start = u64::from(self.row.start);
        start..start.saturating_add(u64::from(self.row.len))
    }

    pub fn inflate(&self, extent: &[u8]) -> Result<Vec<u8>, ZipError> {
        let packed = Packed {
            method: self.row.method,
            crc32: self.row.crc32,
            compressed: u64::from(self.row.compressed),
            size: u64::from(self.row.size),
        };
        inflate(self.path, packed, extent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeChild<'a> {
    File(&'a str),
    Directory(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipTree {
    names: String,
    files: Vec<Row>,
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
        let mut rows = Vec::with_capacity(placed.len());
        let mut names_len = 0u32;
        for &(entry, path) in placed {
            let name = || entry.name.clone();
            if !is_plain(path) {
                return Err(ZipError::UnsafePath { name: name() });
            }
            let extent = directory.extent(entry);
            if extent.end > directory.start() || extent.is_empty() {
                return Err(ZipError::EntryPastEnd { name: name() });
            }
            let narrow = |value: u64| {
                u32::try_from(value).map_err(|_| ZipError::EntryPastEnd { name: name() })
            };
            let row = Row {
                name_end: 0,
                start: narrow(extent.start)?,
                len: narrow(extent.end.saturating_sub(extent.start))?,
                compressed: narrow(entry.compressed)?,
                size: narrow(entry.size)?,
                crc32: entry.crc32,
                method: entry.method,
            };
            names_len = u32::try_from(path.len())
                .ok()
                .and_then(|len| names_len.checked_add(len))
                .ok_or_else(|| ZipError::EntryPastEnd { name: name() })?;
            rows.push((path, row));
        }
        rows.sort_unstable_by_key(|&(path, _)| path);
        if let Some(pair) = rows.windows(2).find_map(|pair| match pair {
            [(a, _), (b, _)] if a == b => Some((*a).to_owned()),
            _ => None,
        }) {
            return Err(ZipError::Duplicate { name: pair });
        }
        let mut names = String::with_capacity(names_len as usize);
        let files = rows
            .into_iter()
            .map(|(path, mut row)| {
                names.push_str(path);
                row.name_end = names.len() as u32;
                row
            })
            .collect::<Vec<_>>();
        let tree = Self { names, files };
        match (0..tree.files.len())
            .map(|at| tree.path(at))
            .find(|path| tree.holds(path))
        {
            Some(path) => Err(ZipError::FileIsDirectory {
                name: path.to_owned(),
            }),
            None => Ok(tree),
        }
    }

    pub fn file(&self, path: &str) -> Option<TreeFile<'_>> {
        let at = self.partition_point(0..self.files.len(), |held| held < path);
        let held = self.path(at);
        let row = self.files.get(at)?;
        (held == path).then_some(TreeFile { path: held, row })
    }

    pub fn children<'a>(
        &'a self,
        directory: &str,
    ) -> Option<impl Iterator<Item = TreeChild<'a>> + use<'a>> {
        let mut rest = self.below(directory);
        if rest.is_empty() {
            return None;
        }
        let first = self.path(rest.start);
        let prefix = first
            .len()
            .checked_sub(below_directory(first, directory)?.len())?;
        Some(std::iter::from_fn(move || {
            if rest.is_empty() {
                return None;
            }
            let below = self.path(rest.start).get(prefix..)?;
            match below.split_once('/') {
                None => {
                    rest.start = rest.start.saturating_add(1);
                    Some(TreeChild::File(below))
                }
                Some((name, _)) => {
                    rest.start = self.partition_point(rest.clone(), |path| {
                        path.get(prefix..)
                            .is_some_and(|path| below_directory(path, name).is_some())
                    });
                    Some(TreeChild::Directory(name))
                }
            }
        }))
    }

    pub fn holds(&self, directory: &str) -> bool {
        !self.below(directory).is_empty()
    }

    fn path(&self, at: usize) -> &str {
        let end_of = |at: usize| self.files.get(at).map(|row| row.name_end as usize);
        let start = at.checked_sub(1).and_then(end_of).unwrap_or_default();
        end_of(at)
            .and_then(|end| self.names.get(start..end))
            .unwrap_or_default()
    }

    fn partition_point(&self, within: Range<usize>, before: impl Fn(&str) -> bool) -> usize {
        let Range { mut start, mut end } = within;
        while start < end {
            let middle = usize::midpoint(start, end);
            if before(self.path(middle)) {
                start = middle.saturating_add(1);
            } else {
                end = middle;
            }
        }
        start
    }

    fn below(&self, directory: &str) -> Range<usize> {
        let count = self.files.len();
        let start = if directory.is_empty() {
            0
        } else {
            self.partition_point(0..count, |path| {
                path.bytes()
                    .lt(directory.bytes().chain(std::iter::once(b'/')))
            })
        };
        let end = self.partition_point(start..count, |path| {
            below_directory(path, directory).is_some()
        });
        start..end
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
