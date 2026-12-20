#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fingerprint {
    pub packets: [u8; 32],
    pub registries: [u8; 32],
    pub blocks: [u8; 32],
}

#[derive(Debug)]
pub(crate) struct SchemaRow {
    pub(crate) index: usize,
    pub(crate) protocol: i32,
    pub(crate) release: &'static str,
    pub(crate) fingerprint: Fingerprint,
    pub(crate) data_registries: Option<&'static [&'static str]>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    pub(crate) start: usize,
    pub(crate) len: usize,
}

impl Span {
    pub(crate) fn get(self, id: u32) -> Option<u32> {
        let id = usize::try_from(id).ok().filter(|id| *id < self.len)?;
        let at = self.start.checked_add(id)?.checked_mul(2)?;
        let bytes = ENTRIES.get(at..at.checked_add(2)?)?;
        let entry = u16::from_le_bytes(bytes.try_into().ok()?);
        u32::from(entry).checked_sub(1)
    }
}

include!("../generated/tables.rs");

pub mod ids {
    include!("../generated/packet_ids.rs");
}

pub mod registry_ids {
    include!("../generated/registry_ids.rs");
}
