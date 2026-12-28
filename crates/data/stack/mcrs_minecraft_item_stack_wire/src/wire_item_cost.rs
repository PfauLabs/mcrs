use std::io::Write;

use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;

use crate::WireError;
use crate::var_int::length;
use crate::var_int::put_length;
use crate::var_int::put_var_int;
use crate::var_int::read_var_int;
use crate::wire;
use crate::wire::STACK_LEVEL;
use crate::wire_frame::codec_error;
use crate::wire_scan;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WireItemCost {
    bytes: Vec<u8>,
    kind: Kind,
    count: Count,
}

impl WireItemCost {
    pub fn write<L: NameIds + IdNames>(cost: &ItemTemplate, names: &L) -> Result<Self, WireError> {
        let item = names
            .name(NameTable::Item, cost.kind.0)
            .ok_or(WireError::UnnamedId(NameTable::Item))?;
        if is_air(item) {
            return Err(WireError::EmptyStack);
        }
        let mut bytes = Vec::new();
        put_var_int(&mut bytes, i32::from(cost.kind.0))?;
        put_var_int(&mut bytes, i32::from(cost.count.get()))?;
        put_length(&mut bytes, cost.patch().len())?;
        for entry in cost.patch() {
            match entry {
                PatchEntry::Value(value) => {
                    put_var_int(&mut bytes, i32::from(value.component().0))?;
                    wire::write_value(value, names, &mut bytes)?;
                }
                PatchEntry::Removal(_) => return Err(WireError::RemovalInCost),
                PatchEntry::Unknown(_) => return Err(WireError::SavedValueOnly),
            }
        }
        Ok(Self {
            bytes,
            kind: cost.kind,
            count: cost.count,
        })
    }

    pub fn read<L: NameIds + IdNames>(&self, names: &L) -> Result<ItemTemplate, WireError> {
        let item = names
            .name(NameTable::Item, self.kind.0)
            .ok_or(WireError::UnknownItem(i32::from(self.kind.0)))?;
        if is_air(item) {
            return Err(WireError::EmptyStack);
        }
        mcrs_minecraft_nbt::with_nbt_budget(NbtBudget::default(), || self.read_listed(names))
            .unwrap_or(Err(WireError::QuotaExceeded))
    }

    fn read_listed<L: NameIds + IdNames>(&self, names: &L) -> Result<ItemTemplate, WireError> {
        let mut input = self.bytes.as_slice();
        read_var_int(&mut input, WireError::of_frame)?;
        read_var_int(&mut input, WireError::of_frame)?;
        let mut cost = ItemTemplate::new(self.kind, self.count);
        for _ in 0..length(&mut input)? {
            let component = wire::read_type(&mut input, names)?;
            let value = wire::read_value(&mut input, names, component, STACK_LEVEL)?;
            wire::put_new(&mut cost, PatchEntry::Value(value), component)?;
        }
        if !input.is_empty() {
            return Err(WireError::Malformed);
        }
        Ok(cost)
    }

    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[must_use]
    pub fn count(&self) -> Count {
        self.count
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn scan(input: &mut &[u8]) -> Result<Self, WireError> {
        let start = *input;
        let (kind, count) =
            mcrs_minecraft_nbt::with_nbt_budget(NbtBudget::default(), || scan_cost(input))
                .unwrap_or(Err(WireError::QuotaExceeded))?;
        let used = start.len().saturating_sub(input.len());
        let bytes = start.get(..used).ok_or(WireError::Malformed)?;
        Ok(Self {
            bytes: bytes.to_vec(),
            kind,
            count,
        })
    }
}

fn scan_cost(input: &mut &[u8]) -> Result<(Kind, Count), WireError> {
    let id = read_var_int(input, WireError::of_frame)?;
    let kind = u16::try_from(id)
        .map(Kind)
        .map_err(|_| WireError::UnknownItem(id))?;
    let count = u8::try_from(read_var_int(input, WireError::of_frame)?)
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
            .check(component, input, STACK_LEVEL + 2)
            .map_err(WireError::of_shape)?;
    }
    Ok((kind, count))
}

impl Encode for WireItemCost {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_wire::Result<()> {
        Ok(w.write_all(self.bytes())?)
    }
}

impl Decode<'_> for WireItemCost {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Self::scan(r).map_err(codec_error)
    }
}
