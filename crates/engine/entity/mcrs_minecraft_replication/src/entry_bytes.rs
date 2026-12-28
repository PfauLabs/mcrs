use mcrs_minecraft_protocol::{Encode, Result};
use mcrs_minecraft_protocol_field::entity::MetadataEntry;

const INLINE_BYTES: usize = 22;

#[derive(Clone, Debug)]
pub struct EntryBytes(Storage);

#[derive(Clone, Debug)]
enum Storage {
    Inline {
        length: u8,
        bytes: [u8; INLINE_BYTES],
    },
    Heap(Box<[u8]>),
}

const _: () = assert!(size_of::<EntryBytes>() == 24);

impl Default for EntryBytes {
    fn default() -> Self {
        Self(Storage::Inline {
            length: 0,
            bytes: [0; INLINE_BYTES],
        })
    }
}

impl PartialEq for EntryBytes {
    fn eq(&self, other: &Self) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl Eq for EntryBytes {}

impl EntryBytes {
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        match &self.0 {
            Storage::Inline { length, bytes } => {
                bytes.get(..usize::from(*length)).unwrap_or_default()
            }
            Storage::Heap(bytes) => bytes,
        }
    }

    pub fn push(&mut self, entry: &MetadataEntry<'_>) -> Result<()> {
        if let Storage::Inline { length, bytes } = &mut self.0
            && let Some(mut free) = bytes.get_mut(usize::from(*length)..)
        {
            let before = free.len();
            if entry.encode(&mut free).is_ok() {
                *length = length.saturating_add((before - free.len()) as u8);
                return Ok(());
            }
        }
        let mut joined = self.as_bytes().to_vec();
        entry.encode(&mut joined)?;
        self.0 = Storage::Heap(joined.into_boxed_slice());
        Ok(())
    }
}
