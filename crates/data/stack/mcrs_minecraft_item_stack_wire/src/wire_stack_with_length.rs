use alloc::vec::Vec;

use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::{Encode, Sink};

use crate::WireError;
use crate::wire::Entries;
use crate::wire::read_frame;
use crate::wire::write_frame;
use crate::wire_scan::WireHead;
use crate::wire_scan::read_head;
use crate::wire_scan::scan_stack;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WireStackWithLength<'a> {
    bytes: &'a [u8],
    head: WireHead,
}

impl<'a> WireStackWithLength<'a> {
    pub const EMPTY: Self = Self {
        bytes: &[0],
        head: WireHead { count: 0, item: 0 },
    };

    pub fn scan(input: &mut &'a [u8], budget: &mut Budget) -> Result<Self, WireError> {
        let mut rest = *input;
        let head = scan_stack(&mut rest, Entries::LengthPrefixed, budget)?;
        let bytes = input
            .split_off(..input.len().saturating_sub(rest.len()))
            .ok_or(WireError::Malformed)?;
        Ok(Self { bytes, head })
    }

    pub fn write<L: NameIds + IdNames>(
        stack: Option<&ItemTemplate>,
        names: &L,
        scratch: &'a mut Vec<u8>,
    ) -> Result<Self, WireError> {
        scratch.clear();
        write_frame(stack, names, Entries::LengthPrefixed, scratch)?;
        let head = read_head(&mut scratch.as_slice())?;
        Ok(Self {
            bytes: scratch,
            head,
        })
    }

    pub fn read<L: NameIds + IdNames>(
        &self,
        names: &L,
        budget: &mut Budget,
    ) -> Result<Option<ItemTemplate>, WireError> {
        let mut input = self.bytes;
        let stack = read_frame(&mut input, names, Entries::LengthPrefixed, budget)?;
        if !input.is_empty() {
            return Err(WireError::Malformed);
        }
        Ok(stack)
    }

    pub fn charge(&self, budget: &mut Budget) -> Result<(), WireError> {
        scan_stack(&mut { self.bytes }, Entries::LengthPrefixed, budget).map(drop)
    }

    #[must_use]
    pub fn count(&self) -> i32 {
        self.head.count
    }

    #[must_use]
    pub fn kind(&self) -> Option<Kind> {
        self.head.kind()
    }

    #[must_use]
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

impl Encode for WireStackWithLength<'_> {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        out.put(self.bytes());
        Ok(())
    }
}

impl<'a> Decode<'a> for WireStackWithLength<'a> {
    fn decode(r: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        Self::scan(r, &mut Budget::unlimited()).map_err(mcrs_minecraft_wire::Error::from)
    }
}
