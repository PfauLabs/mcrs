use alloc::vec::Vec;

use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_nbt::NbtBudget;

use crate::WireError;
use crate::check_saved_form::check_saved_form;
use crate::entries::Entries;
use crate::fault::Fault;
use crate::is_air::is_air;
use crate::nbt_depth::check_nbt_depth;
use crate::nbt_level::STACK_LEVEL;
use crate::var_int::put_var_int;
use crate::var_int::read_var_int;
use crate::wire_read::read_patch;
use crate::wire_write::write_patch;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;

pub fn read_wire<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
) -> Result<Option<ItemTemplate>, WireError> {
    read_frame(input, names, Entries::Bare)
}

pub fn read_wire_not_empty<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
) -> Result<ItemTemplate, WireError> {
    read_wire(input, names)?.ok_or(WireError::EmptyStack)
}

pub fn write_wire<L: NameLookup>(
    stack: Option<&ItemTemplate>,
    names: &L,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    write_frame(stack, names, Entries::Bare, output)
}

pub fn write_wire_not_empty<L: NameLookup>(
    stack: &ItemTemplate,
    names: &L,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    if present(Some(stack), names, WireError::UnnamedId(NameTable::Item))?.is_none() {
        return Err(WireError::EmptyStack);
    }
    write_wire(Some(stack), names, output)
}

pub(crate) fn read_frame<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    entries: Entries,
) -> Result<Option<ItemTemplate>, WireError> {
    mcrs_minecraft_nbt::with_nbt_budget(NbtBudget::default(), || {
        read_budgeted_frame(input, names, entries)
    })
    .unwrap_or(Err(WireError::QuotaExceeded))
}

fn read_budgeted_frame<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    entries: Entries,
) -> Result<Option<ItemTemplate>, WireError> {
    let count = read_var_int(input, WireError::of_frame)?;
    if count <= 0 {
        return Ok(None);
    }
    let count = u8::try_from(count)
        .ok()
        .and_then(Count::new)
        .ok_or(WireError::CountOutOfRange)?;
    let kind = u16::try_from(read_var_int(input, WireError::of_frame)?)
        .map_err(|_| WireError::UnknownItem)?;
    let item = names
        .name(NameTable::Item, kind)
        .ok_or(WireError::UnknownItem)?;
    let mut stack = ItemTemplate::new(Kind(kind), count);
    read_patch(input, names, entries, STACK_LEVEL, &mut stack)?;
    if is_air(item) {
        return Ok(None);
    }
    check_nbt_depth(stack.patch(), names).map_err(Fault::into_wire)?;
    Ok(Some(stack))
}

pub(crate) fn present<'stack, L: NameLookup, E>(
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

pub(crate) fn write_frame<L: NameLookup>(
    stack: Option<&ItemTemplate>,
    names: &L,
    entries: Entries,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    let start = output.len();
    let written = match present(stack, names, WireError::UnnamedId(NameTable::Item)) {
        Ok(Some(stack)) => write_present(stack, names, entries, output),
        Ok(None) => {
            put_var_int(output, 0);
            Ok(())
        }
        Err(error) => Err(error),
    };
    if written.is_err() {
        output.truncate(start);
    }
    written
}

fn write_present<L: NameLookup>(
    stack: &ItemTemplate,
    names: &L,
    entries: Entries,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    check_saved_form(stack.patch(), names)?;
    put_var_int(output, i32::from(stack.count.get()));
    put_var_int(output, i32::from(stack.kind.0));
    write_patch(stack.patch(), names, entries, STACK_LEVEL, output)
}
