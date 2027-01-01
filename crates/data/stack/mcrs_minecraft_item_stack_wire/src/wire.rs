use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_nbt::Budget;

use crate::WireError;
use crate::prefixed_value::prefixed_value;
use crate::var_int::length;
use crate::var_int::put_length;
use crate::var_int::put_var_int;
use crate::var_int::read_var_int;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_shape_codec as shape_codec;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entries {
    Bare,
    LengthPrefixed,
}

pub(crate) const STACK_LEVEL: u32 = 1;
pub const STACK_COMPONENTS_LEVEL: u32 = STACK_LEVEL + 1;

pub fn read_wire<L: NameIds + IdNames>(
    input: &mut &[u8],
    names: &L,
    budget: &mut Budget,
) -> Result<Option<ItemTemplate>, WireError> {
    read_frame(input, names, Entries::Bare, budget)
}

pub fn read_wire_not_empty<L: NameIds + IdNames>(
    input: &mut &[u8],
    names: &L,
    budget: &mut Budget,
) -> Result<ItemTemplate, WireError> {
    read_wire(input, names, budget)?.ok_or(WireError::EmptyStack)
}

pub fn write_wire<L: NameIds + IdNames>(
    stack: Option<&ItemTemplate>,
    names: &L,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    write_frame(stack, names, Entries::Bare, output)
}

pub fn write_wire_not_empty<L: NameIds + IdNames>(
    stack: &ItemTemplate,
    names: &L,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    if present(Some(stack), names, WireError::UnnamedId(NameTable::Item))?.is_none() {
        return Err(WireError::EmptyStack);
    }
    write_wire(Some(stack), names, output)
}

pub(crate) fn read_frame<L: NameIds + IdNames>(
    input: &mut &[u8],
    names: &L,
    entries: Entries,
    budget: &mut Budget,
) -> Result<Option<ItemTemplate>, WireError> {
    let count = read_var_int(input, WireError::of_frame)?;
    if count <= 0 {
        return Ok(None);
    }
    let count = u8::try_from(count)
        .ok()
        .and_then(Count::new)
        .ok_or(WireError::CountOutOfRange)?;
    let id = read_var_int(input, WireError::of_frame)?;
    let kind = u16::try_from(id).map_err(|_| WireError::UnknownItem(id))?;
    let item = names
        .name(NameTable::Item, kind)
        .ok_or(WireError::UnknownItem(id))?;
    let mut stack = ItemTemplate::new(Kind(kind), count);
    read_patch(input, names, entries, STACK_LEVEL, &mut stack, budget)?;
    if is_air(item) {
        return Ok(None);
    }
    check_saved_form(stack.patch(), names)?;
    Ok(Some(stack))
}

pub fn present<'stack, L: IdNames, E>(
    stack: Option<&'stack ItemTemplate>,
    names: &L,
    unnamed: E,
) -> Result<Option<&'stack ItemTemplate>, E> {
    let Some(stack) = stack else {
        return Ok(None);
    };
    let item = names.name(NameTable::Item, stack.kind.0).ok_or(unnamed)?;
    Ok((!is_air(item)).then_some(stack))
}

pub(crate) fn write_frame<L: NameIds + IdNames>(
    stack: Option<&ItemTemplate>,
    names: &L,
    entries: Entries,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    let start = output.len();
    let written = match present(stack, names, WireError::UnnamedId(NameTable::Item)) {
        Ok(Some(stack)) => write_present(stack, names, entries, output),
        Ok(None) => {
            put_var_int(output, 0)?;
            Ok(())
        }
        Err(error) => Err(error),
    };
    if written.is_err() {
        output.truncate(start);
    }
    written
}

fn write_present<L: NameIds + IdNames>(
    stack: &ItemTemplate,
    names: &L,
    entries: Entries,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    put_var_int(output, i32::from(stack.count.get()))?;
    put_var_int(output, i32::from(stack.kind.0))?;
    write_patch(stack.patch(), names, entries, output)
}

pub(crate) fn check_kind<L: IdNames>(kind: Kind, names: &L) -> Result<(), WireError> {
    let item = names
        .name(NameTable::Item, kind.0)
        .ok_or(WireError::UnknownItem(i32::from(kind.0)))?;
    if is_air(item) {
        return Err(WireError::EmptyStack);
    }
    Ok(())
}

pub(crate) fn read_patch<L: NameIds + IdNames>(
    input: &mut &[u8],
    names: &L,
    entries: Entries,
    depth: u32,
    stack: &mut ItemTemplate,
    budget: &mut Budget,
) -> Result<(), WireError> {
    let values = length(input)?;
    let removals = length(input)?;
    for _ in 0..values {
        let component = read_type(input, names)?;
        let value = match entries {
            Entries::Bare => read_value(input, names, component, depth, budget),
            Entries::LengthPrefixed => prefixed_value(input, component, |value| {
                read_value(value, names, component, STACK_LEVEL, budget)
            }),
        }?;
        put_new(stack, PatchEntry::Value(value), component)?;
    }
    for _ in 0..removals {
        let component = read_type(input, names)?;
        put_new(stack, PatchEntry::Removal(component), component)?;
    }
    Ok(())
}

pub(crate) fn read_type<L: IdNames>(
    input: &mut &[u8],
    names: &L,
) -> Result<ComponentType, WireError> {
    let raw = read_var_int(input, WireError::of_frame)?;
    let id = u16::try_from(raw).map_err(|_| WireError::UnknownComponentType(raw))?;
    names
        .name(NameTable::DataComponentType, id)
        .ok_or(WireError::UnknownComponentType(raw))?;
    Ok(ComponentType(id))
}

pub(crate) fn read_value<L: NameIds + IdNames>(
    input: &mut &[u8],
    names: &L,
    component: ComponentType,
    depth: u32,
    budget: &mut Budget,
) -> Result<UndecodedWireValue, WireError> {
    let mut value = Vec::new();
    shape_codec::read_wire(
        &SHAPES,
        component,
        input,
        depth.saturating_add(2),
        names,
        &mut value,
        budget,
    )
    .map_err(WireError::of_shape)?;
    Ok(UndecodedWireValue::new(component, value))
}

pub(crate) fn put_new(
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

pub(crate) fn write_patch<L: NameIds + IdNames>(
    patch: &[PatchEntry],
    names: &L,
    entries: Entries,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    if patch
        .iter()
        .any(|entry| matches!(entry, PatchEntry::Unknown(_)))
    {
        return Err(WireError::SavedValueOnly);
    }
    let values = patch
        .iter()
        .filter(|entry| matches!(entry, PatchEntry::Value(_)))
        .count();
    put_length(output, values)?;
    put_length(output, patch.len().saturating_sub(values))?;
    for entry in patch {
        if let PatchEntry::Value(value) = entry {
            put_var_int(output, i32::from(value.component().0))?;
            match entries {
                Entries::Bare => write_value(value, names, output)?,
                Entries::LengthPrefixed => write_prefixed_value(value, names, output)?,
            }
        }
    }
    for entry in patch {
        if let PatchEntry::Removal(component) = entry {
            put_var_int(output, i32::from(component.0))?;
        }
    }
    Ok(())
}

pub(crate) fn write_value<L: NameIds + IdNames>(
    value: &UndecodedWireValue,
    names: &L,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    shape_codec::write_wire(&SHAPES, value.component(), value.bytes(), names, output)
        .map_err(WireError::of_shape)
}

fn write_prefixed_value<L: NameIds + IdNames>(
    value: &UndecodedWireValue,
    names: &L,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    let start = output.len();
    write_value(value, names, output)?;
    let length = output.len().saturating_sub(start);
    let before = output.len();
    put_length(output, length)?;
    let size = output.len().saturating_sub(before);
    if let Some(tail) = output.get_mut(start..) {
        tail.rotate_right(size);
    }
    Ok(())
}

fn check_saved_form<L: NameIds + IdNames>(
    patch: &[PatchEntry],
    names: &L,
) -> Result<(), WireError> {
    let book = ComponentType(DataComponentType::WrittenBookContent.id().number());
    for entry in patch {
        let PatchEntry::Value(value) = entry else {
            continue;
        };
        if value.component() == book {
            check_rereads(value, names)?;
        }
    }
    Ok(())
}

fn check_rereads<L: NameIds + IdNames>(
    value: &UndecodedWireValue,
    names: &L,
) -> Result<(), WireError> {
    let component = value.component();
    let saved = shape_codec::Saved::new(SHAPES, component, value.bytes(), names)
        .ok_or(WireError::BadShape(component))?;
    let mut again = Vec::new();
    shape_codec::SavedSeed::new(SHAPES, component, names, &mut again)
        .ok_or(WireError::BadShape(component))?
        .write(&saved)
        .map_err(|_| WireError::BadShape(component))
}
