use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::{Encode, Sink};

use crate::WireError;
use crate::wire::Entries;
use crate::wire::read_wire;
use crate::wire::read_wire_not_empty;
use crate::wire::write_wire;
use crate::wire_frame::WireFrame;
use crate::wire_scan::scan_wire;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{IdNames, NameIds};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WireStack(WireFrame);

impl WireStack {
    pub const EMPTY: Self = Self(WireFrame::EMPTY);

    pub fn scan(input: &mut &[u8], budget: &mut Budget) -> Result<Self, WireError> {
        WireFrame::scan(input, Entries::Bare, budget).map(Self)
    }

    pub fn write<L: NameIds + IdNames>(
        stack: Option<&ItemTemplate>,
        names: &L,
    ) -> Result<Self, WireError> {
        let mut bytes = Vec::new();
        write_wire(stack, names, &mut bytes)?;
        WireFrame::written(bytes).map(Self)
    }

    pub fn write_into<L: NameIds + IdNames>(
        stack: Option<&ItemTemplate>,
        names: &L,
        scratch: &mut Vec<u8>,
    ) -> Result<Self, WireError> {
        scratch.clear();
        write_wire(stack, names, scratch)?;
        WireFrame::copied(scratch).map(Self)
    }

    pub fn set_count(&mut self, count: Count) -> Result<(), WireError> {
        self.0.set_count(count)
    }

    pub fn read<L: NameIds + IdNames>(
        &self,
        names: &L,
        budget: &mut Budget,
    ) -> Result<Option<ItemTemplate>, WireError> {
        self.0.read(|input| read_wire(input, names, budget))
    }

    pub fn read_not_empty<L: NameIds + IdNames>(
        &self,
        names: &L,
        budget: &mut Budget,
    ) -> Result<ItemTemplate, WireError> {
        self.0
            .read(|input| read_wire_not_empty(input, names, budget))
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

    pub fn added_types(&self) -> Result<Vec<ComponentType>, WireError> {
        let mut added = Vec::new();
        scan_wire(
            &SHAPES,
            &mut self.bytes(),
            &mut |component, _| added.push(component),
            &mut |_| {},
            &mut Budget::unlimited(),
        )?;
        Ok(added)
    }

    pub fn removed_types(&self) -> Result<Vec<ComponentType>, WireError> {
        let mut removed = Vec::new();
        scan_wire(
            &SHAPES,
            &mut self.bytes(),
            &mut |_, _| {},
            &mut |component| {
                removed.push(component);
            },
            &mut Budget::unlimited(),
        )?;
        Ok(removed)
    }
}

impl Encode for WireStack {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        out.put(self.bytes());
        Ok(())
    }
}

impl Decode<'_> for WireStack {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Self::scan(r, &mut Budget::unlimited()).map_err(mcrs_minecraft_wire::Error::from)
    }
}
