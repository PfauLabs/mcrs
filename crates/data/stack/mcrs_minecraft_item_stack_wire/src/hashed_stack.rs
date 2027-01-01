use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::Sink;
use mcrs_minecraft_wire::VarInt;
use mcrs_minecraft_wire::encode_count;

use crate::WireError;
use crate::var_int::read_var_int;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HashedStack {
    pub kind: Kind,
    pub count: i32,
    pub values: Vec<HashedComponent>,
    pub removals: Vec<ComponentType>,
}

pub const MAX_HASHED_ENTRIES: usize = 256;

impl HashedStack {
    pub fn check(&self) -> Result<(), WireError> {
        check_entries(&self.values, |value| value.component)?;
        check_entries(&self.removals, |component| *component)
    }
}

impl Encode for HashedStack {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        self.check().map_err(mcrs_minecraft_wire::Error::from)?;
        VarInt(i32::from(self.kind.0)).encode(out)?;
        VarInt(self.count).encode(out)?;
        encode_count(self.values.len(), MAX_HASHED_ENTRIES, out)?;
        for value in &self.values {
            VarInt(i32::from(value.component.0)).encode(out)?;
            value.hash.encode(out)?;
        }
        encode_count(self.removals.len(), MAX_HASHED_ENTRIES, out)?;
        for component in &self.removals {
            VarInt(i32::from(component.0)).encode(out)?;
        }
        Ok(())
    }
}

impl Decode<'_> for HashedStack {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        read_hashed(r).map_err(mcrs_minecraft_wire::Error::from)
    }
}

fn read_hashed(input: &mut &[u8]) -> Result<HashedStack, WireError> {
    let id = read_var_int(input, WireError::of_frame)?;
    let kind = u16::try_from(id).map_err(|_| WireError::UnknownItem(id))?;
    let count = read_var_int(input, WireError::of_frame)?;
    let value_count = entry_count(input)?;
    let mut values: Vec<HashedComponent> = Vec::with_capacity(value_count);
    for _ in 0..value_count {
        let component = component_type(input)?;
        let (hash, rest) = input
            .split_first_chunk::<4>()
            .ok_or(WireError::UnexpectedEnd)?;
        *input = rest;
        let hash = i32::from_be_bytes(*hash);
        match values.iter_mut().find(|value| value.component == component) {
            Some(value) => value.hash = hash,
            None => values.push(HashedComponent { component, hash }),
        }
    }
    let removal_count = entry_count(input)?;
    let mut removals: Vec<ComponentType> = Vec::with_capacity(removal_count);
    for _ in 0..removal_count {
        let component = component_type(input)?;
        if !removals.contains(&component) {
            removals.push(component);
        }
    }
    Ok(HashedStack {
        kind: Kind(kind),
        count,
        values,
        removals,
    })
}

fn entry_count(input: &mut &[u8]) -> Result<usize, WireError> {
    let count = usize::try_from(read_var_int(input, WireError::of_frame)?)
        .map_err(|_| WireError::Malformed)?;
    if count > MAX_HASHED_ENTRIES {
        return Err(WireError::TooManyEntries);
    }
    Ok(count)
}

fn component_type(input: &mut &[u8]) -> Result<ComponentType, WireError> {
    let raw = read_var_int(input, WireError::of_frame)?;
    u16::try_from(raw)
        .ok()
        .filter(|id| DataComponentType::from_protocol_id(*id).is_some())
        .map(ComponentType)
        .ok_or(WireError::UnknownComponentType(raw))
}

fn check_entries<T>(entries: &[T], component: fn(&T) -> ComponentType) -> Result<(), WireError> {
    if entries.len() > MAX_HASHED_ENTRIES {
        return Err(WireError::TooManyEntries);
    }
    let mut rest = entries;
    while let Some((first, others)) = rest.split_first() {
        let first = component(first);
        if others.iter().any(|other| component(other) == first) {
            return Err(WireError::RepeatedComponentType(first));
        }
        rest = others;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HashedComponent {
    pub component: ComponentType,
    pub hash: i32,
}
