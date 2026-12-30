use std::ops::Range;

use crate::entry::{Record, u32_at};
use crate::{Entry, ZipError};

const CENTRAL_HEADER: u32 = 0x0201_4b50;
const END_OF_DIRECTORY: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const END_RECORD_LEN: usize = 22;

pub type Files = Vec<(String, Vec<u8>)>;

#[derive(Clone, Debug)]
pub struct Directory {
    entries: Vec<Entry>,
    offsets: Vec<u64>,
    start: u64,
}

impl Directory {
    pub fn new(entries: Vec<Entry>, start: u64) -> Self {
        let mut offsets: Vec<u64> = entries.iter().map(|entry| entry.offset).collect();
        offsets.sort_unstable();
        Self {
            entries,
            offsets,
            start,
        }
    }

    pub fn parse(bytes: &[u8], start: u64) -> Result<Self, ZipError> {
        let mut entries = Vec::new();
        let mut rest = bytes;
        while u32_at(rest, 0) == Some(CENTRAL_HEADER) {
            let Record { entry, len } = Record::read(rest).ok_or(ZipError::UnreadableRecord)?;
            entries.push(entry);
            rest = rest.get(len..).ok_or(ZipError::DirectoryTruncated)?;
        }
        if entries.is_empty() {
            return Err(ZipError::EmptyDirectory);
        }
        Ok(Self::new(entries, start))
    }

    pub fn of(zip: &[u8]) -> Result<Self, ZipError> {
        let end = (0..zip.len())
            .rev()
            .filter_map(|at| zip.get(at..))
            .find(|end| end.starts_with(&END_OF_DIRECTORY))
            .filter(|end| end.len() >= END_RECORD_LEN)
            .ok_or(ZipError::NoEndRecord)?;
        let start = u32_at(end, 16).ok_or(ZipError::NoEndRecord)?;
        let bytes = usize::try_from(start)
            .ok()
            .and_then(|start| zip.get(start..))
            .ok_or(ZipError::DirectoryPastEnd)?;
        Self::parse(bytes, u64::from(start))
    }

    pub fn start(&self) -> u64 {
        self.start
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    pub fn extent(&self, entry: &Entry) -> Range<u64> {
        let next = self
            .offsets
            .partition_point(|&offset| offset <= entry.offset);
        entry.offset..self.offsets.get(next).copied().unwrap_or(self.start)
    }

    pub fn read(&self, zip: &[u8], pick: impl FnMut(&str) -> bool) -> Result<Files, ZipError> {
        self.inflated(zip, pick)
            .map(|file| file.map(|(name, bytes)| (name.to_owned(), bytes)))
            .collect()
    }

    pub fn inflated<'a>(
        &'a self,
        zip: &'a [u8],
        mut pick: impl FnMut(&str) -> bool + 'a,
    ) -> impl Iterator<Item = Result<(&'a str, Vec<u8>), ZipError>> + 'a {
        self.entries
            .iter()
            .filter(move |entry| !entry.name.ends_with('/') && pick(&entry.name))
            .map(move |entry| {
                let local = usize::try_from(entry.offset)
                    .ok()
                    .and_then(|offset| zip.get(offset..))
                    .ok_or_else(|| ZipError::EntryPastEnd {
                        name: entry.name.clone(),
                    })?;
                Ok((entry.name.as_str(), entry.inflate(local)?))
            })
    }
}
