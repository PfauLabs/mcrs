use std::ops::Range;

use mcrs_zip::{Directory, Entry, Files};

use crate::JarError;

pub(crate) const VERSION: &str = "version.json";

pub(crate) trait DirectoryExt {
    fn assets(&self, pick: impl FnMut(&str) -> bool) -> impl Iterator<Item = (&str, &Entry)>;

    fn spans(&self, pick: impl FnMut(&str) -> bool) -> Vec<Range<u64>>;

    fn unpack(
        &self,
        chunks: &[(u64, &[u8])],
        pick: impl FnMut(&str) -> bool,
    ) -> Result<Files, JarError>;
}

impl DirectoryExt for Directory {
    fn assets(&self, mut pick: impl FnMut(&str) -> bool) -> impl Iterator<Item = (&str, &Entry)> {
        self.entries().iter().filter_map(move |entry| {
            asset_name(&entry.name)
                .filter(|name| pick(name))
                .map(|name| (name, entry))
        })
    }

    fn spans(&self, mut pick: impl FnMut(&str) -> bool) -> Vec<Range<u64>> {
        let mut picked = Vec::new();
        let mut folders = Vec::new();
        for entry in self.entries() {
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

    fn unpack(
        &self,
        chunks: &[(u64, &[u8])],
        pick: impl FnMut(&str) -> bool,
    ) -> Result<Files, JarError> {
        self.assets(pick)
            .map(|(name, entry)| {
                let local = chunks
                    .iter()
                    .find(|(start, chunk)| {
                        (*start..*start + chunk.len() as u64).contains(&entry.offset)
                    })
                    .and_then(|(start, chunk)| chunk.get((entry.offset - start) as usize..))
                    .ok_or_else(|| JarError::EntryNotHeld {
                        name: entry.name.clone(),
                    })?;
                Ok((name.to_owned(), entry.inflate(local)?))
            })
            .collect()
    }
}

pub(crate) fn data_spans(directory: &Directory) -> Vec<Range<u64>> {
    let mut extents: Vec<Range<u64>> = directory
        .entries()
        .iter()
        .filter(|entry| entry.name == VERSION || entry.name.starts_with("data/"))
        .map(|entry| directory.extent(entry))
        .collect();
    extents.sort_unstable_by_key(|extent| extent.start);
    merge(extents)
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

fn asset_name(name: &str) -> Option<&str> {
    name.strip_prefix("assets/")
        .filter(|name| !name.is_empty() && !name.ends_with('/'))
}
