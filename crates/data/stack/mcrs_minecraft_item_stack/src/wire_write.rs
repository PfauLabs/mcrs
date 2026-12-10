use alloc::vec::Vec;

use mcrs_minecraft_item_component::BeeOccupant;
use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::ChargedProjectiles;
use mcrs_minecraft_item_component::EnchantmentGlintOverride;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::MapId;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_nbt::MAX_DEPTH;
use mcrs_minecraft_wire::Encode;

use crate::WireError;
use crate::entries::Entries;
use crate::is_air::is_air;
use crate::nbt_level::LIST_TEMPLATE_LEVELS;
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
    depth: u32,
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
                Entries::Bare => write_entry_value(entry, names, depth, output)?,
                Entries::LengthPrefixed => write_prefixed_value(entry, names, depth, output)?,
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
    depth: u32,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    match entry {
        PatchEntry::Value(value) => write_value(value, names, depth, output),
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
    depth: u32,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    let start = output.len();
    write_entry_value(entry, names, depth, output)?;
    let length = output.len().saturating_sub(start);
    let before = output.len();
    put_length(output, length)?;
    let size = output.len().saturating_sub(before);
    if let Some(tail) = output.get_mut(start..) {
        tail.rotate_right(size);
    }
    Ok(())
}

pub(crate) fn write_value<L: NameLookup>(
    value: &Builtin,
    names: &L,
    depth: u32,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    let writer = Writer {
        component: value.key(),
        names,
        depth,
    };
    match value {
        Builtin::RepairCost(RepairCost(number)) | Builtin::MapId(MapId(number)) => {
            put_var_int(output, *number);
        }
        Builtin::Profile(profile) => profile
            .encode(&mut *output)
            .map_err(|_| WireError::BadValue(writer.component))?,
        Builtin::EnchantmentGlintOverride(EnchantmentGlintOverride(value)) => {
            put_boolean(output, *value);
        }
        Builtin::ChargedProjectiles(value) => writer.charged_projectiles(value, output)?,
        Builtin::BundleContents(value) => writer.list(&value.0, output, Writer::list_template)?,
        Builtin::Bees(value) => writer.list(&value.0, output, Writer::bee)?,
    }
    Ok(())
}

fn put_boolean(output: &mut Vec<u8>, value: bool) {
    output.push(u8::from(value));
}

struct Writer<'names, L> {
    component: BuiltinKey,
    names: &'names L,
    depth: u32,
}

impl<L: NameLookup> Writer<'_, L> {
    fn list<T>(
        &self,
        values: &[T],
        output: &mut Vec<u8>,
        mut write: impl FnMut(&Self, &T, &mut Vec<u8>) -> Result<(), WireError>,
    ) -> Result<(), WireError> {
        put_length(output, values.len())?;
        for value in values {
            write(self, value, output)?;
        }
        Ok(())
    }

    fn list_template(&self, stack: &ItemTemplate, output: &mut Vec<u8>) -> Result<(), WireError> {
        self.template(stack, output, LIST_TEMPLATE_LEVELS)
    }

    fn template(
        &self,
        stack: &ItemTemplate,
        output: &mut Vec<u8>,
        levels: u32,
    ) -> Result<(), WireError> {
        let depth = self.depth.saturating_add(levels);
        if depth > MAX_DEPTH {
            return Err(WireError::TooDeep);
        }
        let item = self
            .names
            .name(NameTable::Item, stack.kind.0)
            .ok_or(WireError::UnnamedId(NameTable::Item))?;
        if is_air(item) {
            return Err(WireError::EmptyStack);
        }
        put_var_int(output, i32::from(stack.kind.0));
        put_var_int(output, i32::from(stack.count.get()));
        write_patch(stack.patch(), self.names, Entries::Bare, depth, output)
    }

    fn charged_projectiles(
        &self,
        ChargedProjectiles(projectiles): &ChargedProjectiles,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        self.limited_list(
            projectiles,
            ChargedProjectiles::MAX_PROJECTILES,
            output,
            Self::list_template,
        )
    }

    fn limited_list<T>(
        &self,
        values: &[T],
        max: usize,
        output: &mut Vec<u8>,
        write: impl FnMut(&Self, &T, &mut Vec<u8>) -> Result<(), WireError>,
    ) -> Result<(), WireError> {
        if values.len() > max {
            return Err(WireError::OutOfRange(self.component));
        }
        self.list(values, output, write)
    }

    fn bee(&self, occupant: &BeeOccupant, output: &mut Vec<u8>) -> Result<(), WireError> {
        put_var_int(output, i32::from(occupant.entity_data.entity_type.0));
        occupant
            .entity_data
            .data()
            .encode(&mut *output)
            .map_err(|_| WireError::BadValue(self.component))?;
        put_var_int(output, occupant.ticks_in_hive);
        put_var_int(output, occupant.min_ticks_in_hive);
        Ok(())
    }
}
