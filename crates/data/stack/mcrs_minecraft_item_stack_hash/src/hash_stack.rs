use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_resource::ResourceLocation;

use crate::HashError;
use crate::node_hash::MapEntry;
use crate::node_serializer::hash_of;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_shape_codec::Saved;
use mcrs_minecraft_item_stack_wire::HashedComponent;
use mcrs_minecraft_item_stack_wire::HashedStack;
use mcrs_minecraft_item_stack_wire::present;

#[derive(Clone, Debug, Default)]
pub struct HashScratch {
    entries: Vec<MapEntry>,
}

pub fn hash_stack<L: NameIds + IdNames>(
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
        }
    }
    Ok(Some(hashed))
}

pub fn matches_hashed<L: NameIds + IdNames>(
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
            Err(error) => {
                if let PatchEntry::Removal(_) = entry {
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

fn is_empty<L: IdNames>(hashed: &HashedStack, names: &L) -> bool {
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
}

fn hashed_entry<L: NameIds + IdNames>(
    entry: &PatchEntry,
    names: &L,
    scratch: &mut HashScratch,
) -> Result<HashedEntry, HashError> {
    match entry {
        PatchEntry::Removal(component) => Ok(HashedEntry::Removal(*component)),
        PatchEntry::Unknown(value) => Err(HashError::UndecodedComponent(type_of(
            value.name.as_location(),
            names,
        )?)),
        PatchEntry::Value(value) => {
            let component = value.component();
            let hash = Saved::new(SHAPES, component, value.bytes(), names)
                .and_then(|saved| hash_of(&saved, &mut scratch.entries).ok())
                .ok_or(HashError::UndecodedComponent(component))?;
            Ok(HashedEntry::Value(HashedComponent {
                component,
                hash: hash.as_i32(),
            }))
        }
    }
}

fn type_of<L: NameIds>(name: ResourceLocation<'_>, names: &L) -> Result<ComponentType, HashError> {
    names
        .id(NameTable::DataComponentType, name)
        .map(ComponentType)
        .ok_or(HashError::UnregisteredType)
}
