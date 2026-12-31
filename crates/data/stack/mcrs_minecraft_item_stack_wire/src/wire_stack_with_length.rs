use alloc::vec::Vec;

use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::{Encode, Sink};

use crate::WireError;
use crate::wire::Entries;
use crate::wire::read_frame;
use crate::wire::write_frame;
use crate::wire_frame::WireFrame;
use mcrs_minecraft_item_shape::{IdNames, NameIds};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WireStackWithLength(WireFrame);

impl WireStackWithLength {
    pub fn scan(input: &mut &[u8]) -> Result<Self, WireError> {
        WireFrame::scan(input, Entries::LengthPrefixed).map(Self)
    }

    pub const EMPTY: Self = Self(WireFrame::EMPTY);

    pub fn write<L: NameIds + IdNames>(
        stack: Option<&ItemTemplate>,
        names: &L,
    ) -> Result<Self, WireError> {
        let mut bytes = Vec::new();
        write_frame(stack, names, Entries::LengthPrefixed, &mut bytes)?;
        WireFrame::written(bytes).map(Self)
    }

    pub fn read<L: NameIds + IdNames>(&self, names: &L) -> Result<Option<ItemTemplate>, WireError> {
        self.0
            .read(|input| read_frame(input, names, Entries::LengthPrefixed))
    }

    #[must_use]
    pub fn count(&self) -> i32 {
        self.0.count()
    }

    #[must_use]
    pub fn kind(&self) -> Option<Kind> {
        self.0.kind()
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.0.bytes()
    }
}

impl Encode for WireStackWithLength {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        out.put(self.bytes());
        Ok(())
    }
}

impl Decode<'_> for WireStackWithLength {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Self::scan(r).map_err(mcrs_minecraft_wire::Error::from)
    }
}
