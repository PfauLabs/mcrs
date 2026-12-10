use std::io::Write;

use alloc::vec::Vec;

use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;

use crate::HashError;
use crate::HashScratch;
use crate::HashedComponent;
use crate::WireError;
use crate::component_hash::component_hash;
use crate::is_air::is_air;
use crate::node_serializer::hash_of;
use crate::var_int::read_var_int;
use crate::wire::present;
use crate::wire_frame::codec_error;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::Saved;
use mcrs_minecraft_item_shape::shapes::SHAPES;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HashedStack {
    pub kind: Kind,
    pub count: i32,
    pub values: Vec<HashedComponent>,
    pub removals: Vec<ComponentType>,
}

pub fn hash_stack<L: NameLookup>(
    stack: Option<&ItemTemplate>,
    names: &L,
    scratch: &mut HashScratch,
) -> Result<Option<HashedStack>, HashError> {
    let Some(stack) = present(stack, names, HashError::UnknownItem)? else {
        return Ok(None);
    };
    let mut hashed = HashedStack {
        kind: stack.kind,
        count: i32::from(stack.count.get()),
        values: Vec::new(),
        removals: Vec::new(),
    };
    for entry in stack.patch() {
        match hashed_entry(entry, names, scratch)? {
            HashedEntry::Value(value) => hashed.values.push(value),
            HashedEntry::Removal(component) => hashed.removals.push(component),
            HashedEntry::Skipped => {}
        }
    }
    Ok(Some(hashed))
}

pub fn matches_hashed<L: NameLookup>(
    hashed: Option<&HashedStack>,
    stack: Option<&ItemTemplate>,
    names: &L,
    scratch: &mut HashScratch,
) -> Result<bool, HashError> {
    let (hashed, stack) = match (hashed, present(stack, names, HashError::UnknownItem)?) {
        (None, None) => return Ok(true),
        (Some(hashed), None) => return Ok(is_empty(hashed, names)),
        (Some(hashed), Some(stack)) => (hashed, stack),
        (None, Some(_)) => return Ok(false),
    };
    if hashed.kind != stack.kind || hashed.count != i32::from(stack.count.get()) {
        return Ok(false);
    }
    let mut values = 0_usize;
    let mut removals = 0_usize;
    let mut undecided: Option<HashError> = None;
    for entry in stack.patch() {
        match hashed_entry(entry, names, scratch) {
            Ok(HashedEntry::Value(value)) => {
                values = values.saturating_add(1);
                if !hashed.values.contains(&value) {
                    return Ok(false);
                }
            }
            Ok(HashedEntry::Removal(component)) => {
                removals = removals.saturating_add(1);
                if !hashed.removals.contains(&component) {
                    return Ok(false);
                }
            }
            Ok(HashedEntry::Skipped) => {}
            Err(error) => {
                if let PatchEntry::UndecodedRemoval(_) = entry {
                    removals = removals.saturating_add(1);
                } else {
                    values = values.saturating_add(1);
                }
                undecided.get_or_insert(error);
            }
        }
    }
    if values != hashed.values.len() || removals != hashed.removals.len() {
        return Ok(false);
    }
    match undecided {
        Some(error) => Err(error),
        None => Ok(true),
    }
}

fn is_empty<L: NameLookup>(hashed: &HashedStack, names: &L) -> bool {
    hashed.count == 0
        && hashed.values.is_empty()
        && hashed.removals.is_empty()
        && names
            .name(NameTable::Item, hashed.kind.0)
            .is_some_and(is_air)
}

enum HashedEntry {
    Value(HashedComponent),
    Removal(ComponentType),
    Skipped,
}

fn hashed_entry<L: NameLookup>(
    entry: &PatchEntry,
    names: &L,
    scratch: &mut HashScratch,
) -> Result<HashedEntry, HashError> {
    match entry {
        PatchEntry::Value(value) => Ok(HashedEntry::Value(HashedComponent {
            component: builtin_type(value.key(), names)?,
            hash: component_hash(value, names, scratch)?.as_i32(),
        })),
        PatchEntry::Removal(key) => Ok(HashedEntry::Removal(builtin_type(*key, names)?)),
        PatchEntry::UndecodedRemoval(name) => {
            Ok(HashedEntry::Removal(type_of(name.as_location(), names)?))
        }
        PatchEntry::Undecoded(value) => Err(HashError::UndecodedComponent(type_of(
            value.name.as_location(),
            names,
        )?)),
        PatchEntry::UndecodedWire(value) => {
            let component = value.component();
            let hash = Saved::new(SHAPES, component, value.bytes(), names)
                .and_then(|saved| hash_of(&saved, &mut scratch.entries).ok())
                .ok_or(HashError::UndecodedComponent(component))?;
            Ok(HashedEntry::Value(HashedComponent {
                component,
                hash: hash.as_i32(),
            }))
        }
        PatchEntry::Custom(_) => Ok(HashedEntry::Skipped),
    }
}

fn builtin_type<L: NameLookup>(key: BuiltinKey, names: &L) -> Result<ComponentType, HashError> {
    let name = key.location().ok_or(HashError::UnregisteredType)?;
    type_of(name, names)
}

fn type_of<L: NameLookup>(
    name: ResourceLocation<'_>,
    names: &L,
) -> Result<ComponentType, HashError> {
    names
        .id(NameTable::DataComponentType, name)
        .map(ComponentType)
        .ok_or(HashError::UnregisteredType)
}

const MAX_ENTRIES: usize = 256;

impl Encode for HashedStack {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_wire::Result<()> {
        let values = check_entries(&self.values, |value| value.component).map_err(codec_error)?;
        let removals =
            check_entries(&self.removals, |component| *component).map_err(codec_error)?;
        VarInt(i32::from(self.kind.0)).encode(&mut w)?;
        VarInt(self.count).encode(&mut w)?;
        values.encode(&mut w)?;
        for value in &self.values {
            VarInt(i32::from(value.component.0)).encode(&mut w)?;
            value.hash.encode(&mut w)?;
        }
        removals.encode(&mut w)?;
        for component in &self.removals {
            VarInt(i32::from(component.0)).encode(&mut w)?;
        }
        Ok(())
    }
}

impl Decode<'_> for HashedStack {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        read_hashed(r).map_err(codec_error)
    }
}

fn read_hashed(input: &mut &[u8]) -> Result<HashedStack, WireError> {
    let kind = u16::try_from(read_var_int(input, WireError::of_frame)?)
        .map_err(|_| WireError::UnknownItem)?;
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
    if count > MAX_ENTRIES {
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

fn check_entries<T>(
    entries: &[T],
    component: fn(&T) -> ComponentType,
) -> Result<VarInt, WireError> {
    if entries.len() > MAX_ENTRIES {
        return Err(WireError::TooManyEntries);
    }
    let length = i32::try_from(entries.len()).map_err(|_| WireError::TooManyEntries)?;
    let mut rest = entries;
    while let Some((first, others)) = rest.split_first() {
        let first = component(first);
        if others.iter().any(|other| component(other) == first) {
            return Err(WireError::RepeatedComponentType(first));
        }
        rest = others;
    }
    Ok(VarInt(length))
}
