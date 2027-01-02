use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::{Encode, Sink};

use crate::WireError;
use crate::var_int::length;
use crate::var_int::read_var_int;
use crate::wire::STACK_LEVEL;
use crate::wire_scan;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WireItemCost {
    bytes: Vec<u8>,
    kind: Kind,
}

impl WireItemCost {
    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[must_use]
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn scan(input: &mut &[u8], budget: &mut Budget) -> Result<Self, WireError> {
        let start = *input;
        let kind = scan_cost(input, budget)?;
        let used = start.len().saturating_sub(input.len());
        let bytes = start.get(..used).ok_or(WireError::Malformed)?;
        Ok(Self {
            bytes: bytes.to_vec(),
            kind,
        })
    }
}

fn scan_cost(input: &mut &[u8], budget: &mut Budget) -> Result<Kind, WireError> {
    let id = read_var_int(input, WireError::of_frame)?;
    let kind = u16::try_from(id)
        .map(Kind)
        .map_err(|_| WireError::UnknownItem(id))?;
    u8::try_from(read_var_int(input, WireError::of_frame)?)
        .ok()
        .and_then(Count::new)
        .ok_or(WireError::CountOutOfRange)?;
    let mut listed: Vec<ComponentType> = Vec::new();
    for _ in 0..length(input)? {
        let component = wire_scan::read_type(&SHAPES, input)?;
        if listed.contains(&component) {
            return Err(WireError::RepeatedComponentType(component));
        }
        listed.push(component);
        SHAPES
            .check(component, input, STACK_LEVEL + 2, budget)
            .map_err(WireError::of_shape)?;
    }
    Ok(kind)
}

impl Encode for WireItemCost {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        out.put(self.bytes());
        Ok(())
    }
}

impl Decode<'_> for WireItemCost {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Self::scan(r, &mut Budget::unlimited()).map_err(mcrs_minecraft_wire::Error::from)
    }
}
