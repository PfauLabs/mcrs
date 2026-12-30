#[derive(Debug)]
pub(crate) struct SchemaRow {
    pub(crate) index: usize,
    pub(crate) protocol: i32,
    pub(crate) data_registries: Option<&'static [&'static str]>,
    pub(crate) releases: &'static [&'static str],
    pub(crate) added_entries: &'static [(&'static str, &'static str)],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    pub(crate) start: usize,
    pub(crate) len: usize,
}

impl Span {
    pub(crate) fn entries(self) -> Option<&'static [[u8; 2]]> {
        let end = self.start.checked_add(self.len)?;
        ENTRIES.as_chunks::<2>().0.get(self.start..end)
    }

    pub(crate) fn get(self, id: u32) -> Option<u32> {
        entry(self.entries()?, id)
    }
}

#[inline]
pub(crate) fn entry(entries: &[[u8; 2]], id: u32) -> Option<u32> {
    let bytes = entries.get(usize::try_from(id).ok()?)?;
    u32::from(u16::from_le_bytes(*bytes)).checked_sub(1)
}

include!("../generated/tables.rs");
