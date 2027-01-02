use core::hash::Hash;
use core::hash::Hasher;
use mcrs_minecraft_item_stack::ItemTemplate;

use alloc::vec::Vec;

use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_nbt::Budget;

use crate::WireError;
use crate::var_int::read_var_int;
use crate::wire::Entries;
use crate::wire_scan::WireHead;
use crate::wire_scan::read_head;
use crate::wire_scan::scan_stack;

const INLINE: usize = 22;

#[derive(Clone, Debug)]
enum FrameBytes {
    Inline { len: u8, bytes: [u8; INLINE] },
    Heap(Vec<u8>),
}

impl FrameBytes {
    const EMPTY: Self = Self::Inline {
        len: 1,
        bytes: [0; INLINE],
    };

    fn copied(source: &[u8]) -> Self {
        Self::inline(source).unwrap_or_else(|| Self::Heap(source.to_vec()))
    }

    fn owned(source: Vec<u8>) -> Self {
        Self::inline(&source).unwrap_or(Self::Heap(source))
    }

    fn inline(source: &[u8]) -> Option<Self> {
        let len = u8::try_from(source.len()).ok()?;
        let mut bytes = [0; INLINE];
        bytes.get_mut(..source.len())?.copy_from_slice(source);
        Some(Self::Inline { len, bytes })
    }

    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Inline { len, bytes } => bytes.get(..usize::from(*len)).unwrap_or_default(),
            Self::Heap(bytes) => bytes,
        }
    }

    fn replace_head(&mut self, width: usize, head: u8) {
        match self {
            Self::Inline { len, bytes } => {
                let used = usize::from(*len);
                let tail = bytes.get(width..used).unwrap_or_default();
                let mut shifted = [0; INLINE];
                for (slot, byte) in shifted
                    .iter_mut()
                    .zip(core::iter::once(head).chain(tail.iter().copied()))
                {
                    *slot = byte;
                }
                *len = len.saturating_sub(u8::try_from(width.saturating_sub(1)).unwrap_or(0));
                *bytes = shifted;
            }
            Self::Heap(bytes) => {
                let mut index = 0;
                bytes.retain(|_| {
                    index += 1;
                    index == 1 || index > width
                });
                if let Some(first) = bytes.first_mut() {
                    *first = head;
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct WireFrame {
    bytes: FrameBytes,
    head: WireHead,
}

impl WireFrame {
    pub(crate) const EMPTY: Self = Self {
        bytes: FrameBytes::EMPTY,
        head: WireHead { count: 0, item: 0 },
    };

    pub(crate) fn scan(
        input: &mut &[u8],
        entries: Entries,
        budget: &mut Budget,
    ) -> Result<Self, WireError> {
        let start = *input;
        let head = scan_stack(input, entries, budget)?;
        let length = start.len().saturating_sub(input.len());
        let bytes = start.get(..length).ok_or(WireError::Malformed)?;
        Ok(Self::new(head, FrameBytes::copied(bytes)))
    }

    pub(crate) fn written(bytes: Vec<u8>) -> Result<Self, WireError> {
        let head = read_head(&mut bytes.as_slice())?;
        Ok(Self::new(head, FrameBytes::owned(bytes)))
    }

    pub(crate) fn copied(bytes: &[u8]) -> Result<Self, WireError> {
        let head = read_head(&mut &*bytes)?;
        Ok(Self::new(head, FrameBytes::copied(bytes)))
    }

    fn new(head: WireHead, bytes: FrameBytes) -> Self {
        Self { bytes, head }
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        self.bytes.as_slice()
    }

    pub(crate) fn count(&self) -> i32 {
        self.head.count
    }

    pub(crate) fn kind(&self) -> Option<Kind> {
        self.head.kind()
    }

    pub(crate) fn set_count(&mut self, count: Count) -> Result<(), WireError> {
        if self.head.count <= 0 {
            return Err(WireError::EmptyStack);
        }
        let mut input = self.bytes();
        let before = input.len();
        read_var_int(&mut input, WireError::of_frame)?;
        let width = before.saturating_sub(input.len());
        self.bytes.replace_head(width, count.get());
        self.head.count = i32::from(count.get());
        Ok(())
    }

    pub(crate) fn read(
        &self,
        read: impl FnOnce(&mut &[u8]) -> Result<Option<ItemTemplate>, WireError>,
    ) -> Result<Option<ItemTemplate>, WireError> {
        let mut input = self.bytes();
        let value = read(&mut input)?;
        if !input.is_empty() {
            return Err(WireError::Malformed);
        }
        Ok(value)
    }
}

impl PartialEq for WireFrame {
    fn eq(&self, other: &Self) -> bool {
        self.bytes() == other.bytes()
    }
}

impl Eq for WireFrame {}

impl Hash for WireFrame {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bytes().hash(state);
    }
}
