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
    pub(crate) fn as_bytes(&self) -> &[u8] {
        match &self.0 {
            Storage::Inline { length, bytes } => {
                bytes.get(..usize::from(*length)).unwrap_or_default()
            }
            Storage::Heap(bytes) => bytes,
        }
    }

    #[must_use]
    pub fn copy_of(entries: &[u8]) -> Self {
        let mut bytes = [0; INLINE_BYTES];
        match bytes.get_mut(..entries.len()) {
            Some(inline) => {
                for (inline, &entry) in inline.iter_mut().zip(entries) {
                    *inline = entry;
                }
                Self(Storage::Inline {
                    length: entries.len() as u8,
                    bytes,
                })
            }
            None => Self(Storage::Heap(Box::from(entries))),
        }
    }
}
