use alloc::vec::Vec;

use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::RepairCost;

use crate::WireError;
use crate::entries::Entries;
use crate::var_int::put_length;
use crate::var_int::put_var_int;
use mcrs_minecraft_item_shape as item_shape;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::shapes::SHAPES;

pub(crate) fn write_patch<L: NameLookup>(
    patch: &[PatchEntry],
    names: &L,
    entries: Entries,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    if patch
        .iter()
        .any(|entry| matches!(entry, PatchEntry::Undecoded(_)))
    {
        return Err(WireError::SavedValueOnly);
    }
    put_length(output, patch.iter().filter(|entry| is_value(entry)).count())?;
    put_length(
        output,
        patch.iter().filter(|entry| is_removal(entry)).count(),
    )?;
    for entry in patch {
        if is_value(entry) {
            put_var_int(output, type_id(entry, names)?);
            match entries {
                Entries::Bare => write_entry_value(entry, names, output)?,
                Entries::LengthPrefixed => write_prefixed_value(entry, names, output)?,
            }
        }
    }
    for entry in patch {
        if is_removal(entry) {
            put_var_int(output, type_id(entry, names)?);
        }
    }
    Ok(())
}

fn is_value(entry: &PatchEntry) -> bool {
    matches!(entry, PatchEntry::Value(_) | PatchEntry::UndecodedWire(_))
}

fn is_removal(entry: &PatchEntry) -> bool {
    matches!(
        entry,
        PatchEntry::Removal(_) | PatchEntry::UndecodedRemoval(_)
    )
}

fn type_id<L: NameLookup>(entry: &PatchEntry, names: &L) -> Result<i32, WireError> {
    let name = match entry {
        PatchEntry::Value(value) => value.key().location().ok_or(WireError::UnregisteredType)?,
        PatchEntry::Removal(key) => key.location().ok_or(WireError::UnregisteredType)?,
        PatchEntry::UndecodedRemoval(component) => return Ok(i32::from(component.0)),
        PatchEntry::UndecodedWire(value) => return Ok(i32::from(value.component().0)),
        PatchEntry::Undecoded(_) | PatchEntry::Custom(_) => {
            return Err(WireError::UnregisteredType);
        }
    };
    names
        .id(NameTable::DataComponentType, name)
        .map(i32::from)
        .ok_or(WireError::UnregisteredType)
}

fn write_entry_value<L: NameLookup>(
    entry: &PatchEntry,
    names: &L,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    match entry {
        PatchEntry::Value(value) => {
            write_value(value, output);
            Ok(())
        }
        PatchEntry::UndecodedWire(value) => {
            item_shape::write_wire(&SHAPES, value.component(), value.bytes(), names, output)
                .map_err(WireError::of_shape)
        }
        _ => Ok(()),
    }
}

fn write_prefixed_value<L: NameLookup>(
    entry: &PatchEntry,
    names: &L,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    let start = output.len();
    write_entry_value(entry, names, output)?;
    let length = output.len().saturating_sub(start);
    let before = output.len();
    put_length(output, length)?;
    let size = output.len().saturating_sub(before);
    if let Some(tail) = output.get_mut(start..) {
        tail.rotate_right(size);
    }
    Ok(())
}

pub(crate) fn write_value(value: &Builtin, output: &mut Vec<u8>) {
    match value {
        Builtin::RepairCost(RepairCost(number)) => put_var_int(output, *number),
    }
}
