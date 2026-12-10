use alloc::vec::Vec;

use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_component_key::component_type::ComponentType;

use crate::WireError;
use crate::entries::Entries;
use crate::nbt_level::STACK_LEVEL;
use crate::prefixed_value::prefixed_value;
use crate::var_int::length;
use crate::var_int::read_var_int;
use mcrs_minecraft_item_shape as item_shape;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::shapes::SHAPES;

pub(crate) fn read_patch<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    entries: Entries,
    depth: u32,
    stack: &mut ItemTemplate,
) -> Result<(), WireError> {
    let values = length(input)?;
    let removals = length(input)?;
    for _ in 0..values {
        let component = read_type(input, names)?;
        match entries {
            Entries::Bare => read_bare_value(input, names, &component, depth),
            Entries::LengthPrefixed => read_prefixed_value(input, names, &component),
        }
        .and_then(|entry| put_new(stack, entry, component.id))?;
    }
    read_removals(input, names, removals, stack)
}

#[inline(never)]
fn read_removals<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    removals: usize,
    stack: &mut ItemTemplate,
) -> Result<(), WireError> {
    for _ in 0..removals {
        let component = read_type(input, names)?;
        let entry = match component.builtin {
            Some(key) => PatchEntry::Removal(key),
            None => PatchEntry::UndecodedRemoval(component.id),
        };
        put_new(stack, entry, component.id)?;
    }
    Ok(())
}

struct TypeRef {
    id: ComponentType,
    builtin: Option<BuiltinKey>,
}

fn read_type<L: NameLookup>(input: &mut &[u8], names: &L) -> Result<TypeRef, WireError> {
    let raw = read_var_int(input, WireError::of_frame)?;
    let id = u16::try_from(raw).map_err(|_| WireError::UnknownComponentType(raw))?;
    let name = names
        .name(NameTable::DataComponentType, id)
        .ok_or(WireError::UnknownComponentType(raw))?;
    Ok(TypeRef {
        id: ComponentType(id),
        builtin: BuiltinKey::from_location(name),
    })
}

fn read_bare_value<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    component: &TypeRef,
    depth: u32,
) -> Result<PatchEntry, WireError> {
    match component.builtin {
        Some(key) => read_value_at(key, input).map(PatchEntry::Value),
        None => read_shaped_value(input, names, component.id, depth),
    }
}

fn read_prefixed_value<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    component: &TypeRef,
) -> Result<PatchEntry, WireError> {
    prefixed_value(input, component.id, |value| match component.builtin {
        Some(key) => read_value_at(key, value).map(PatchEntry::Value),
        None => read_shaped_value(value, names, component.id, STACK_LEVEL),
    })
}

fn read_shaped_value<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    component: ComponentType,
    depth: u32,
) -> Result<PatchEntry, WireError> {
    let mut value = Vec::new();
    item_shape::read_wire(
        &SHAPES,
        component,
        input,
        depth.saturating_add(2),
        names,
        &mut value,
    )
    .map_err(WireError::of_shape)?;
    Ok(PatchEntry::UndecodedWire(UndecodedWireValue::new(
        component, None, value,
    )))
}

fn put_new(
    stack: &mut ItemTemplate,
    entry: PatchEntry,
    component: ComponentType,
) -> Result<(), WireError> {
    let before = stack.patch().len();
    stack.put_entry(entry);
    if stack.patch().len() == before {
        return Err(WireError::RepeatedComponentType(component));
    }
    Ok(())
}

pub(crate) fn read_value_at(
    component: BuiltinKey,
    input: &mut &[u8],
) -> Result<Builtin, WireError> {
    match component {
        BuiltinKey::RepairCost => {
            read_var_int(input, |error| WireError::of_value(error, component))
                .map(|number| Builtin::RepairCost(RepairCost(number)))
        }
    }
}
