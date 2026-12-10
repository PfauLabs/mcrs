use alloc::vec::Vec;
use core::mem;

use mcrs_minecraft_item_component::BeeOccupant;
use mcrs_minecraft_item_component::Bees;
use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::BundleContents;
use mcrs_minecraft_item_component::ChargedProjectiles;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::EnchantmentGlintOverride;
use mcrs_minecraft_item_component::EntityData;
use mcrs_minecraft_item_component::EntityTypeId;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::MapId;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::Profile;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_nbt::MAX_DEPTH;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_wire::Decode;

use crate::WireError;
use crate::entries::Entries;
use crate::is_air::is_air;
use crate::nbt_level::LIST_TEMPLATE_LEVELS;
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
        Some(key) => read_value_at(key, input, names, depth).map(PatchEntry::Value),
        None => read_shaped_value(input, names, component.id, depth),
    }
}

fn read_prefixed_value<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    component: &TypeRef,
) -> Result<PatchEntry, WireError> {
    prefixed_value(input, component.id, |value| match component.builtin {
        Some(key) => read_value_at(key, value, names, STACK_LEVEL).map(PatchEntry::Value),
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

pub(crate) fn read_value_at<L: NameLookup>(
    component: BuiltinKey,
    input: &mut &[u8],
    names: &L,
    depth: u32,
) -> Result<Builtin, WireError> {
    let reader = Reader {
        component,
        names,
        depth,
    };
    match component {
        BuiltinKey::ChargedProjectiles => reader
            .list_templates(input, ChargedProjectiles::MAX_PROJECTILES)
            .map(|stacks| Builtin::ChargedProjectiles(ChargedProjectiles(stacks))),
        BuiltinKey::BundleContents => reader
            .list_templates(input, usize::MAX)
            .map(|stacks| Builtin::BundleContents(BundleContents(stacks))),
        _ => read_flat_value(&reader, input),
    }
}

#[inline(never)]
fn read_flat_value<L: NameLookup>(
    reader: &Reader<'_, L>,
    input: &mut &[u8],
) -> Result<Builtin, WireError> {
    let component = reader.component;
    Ok(match component {
        BuiltinKey::RepairCost => Builtin::RepairCost(RepairCost(reader.var_int(input)?)),
        BuiltinKey::MapId => Builtin::MapId(MapId(reader.var_int(input)?)),
        BuiltinKey::Profile => Builtin::Profile(
            Profile::decode(input).map_err(|error| WireError::of_value(&error, component))?,
        ),
        BuiltinKey::EnchantmentGlintOverride => {
            Builtin::EnchantmentGlintOverride(EnchantmentGlintOverride(reader.boolean(input)?))
        }
        BuiltinKey::ChargedProjectiles | BuiltinKey::BundleContents => {
            return read_value_at(component, input, reader.names, reader.depth);
        }
        BuiltinKey::Bees => Builtin::Bees(Bees(reader.list(input, Reader::bee)?)),
    })
}

struct Reader<'names, L> {
    component: BuiltinKey,
    names: &'names L,
    depth: u32,
}

impl<L: NameLookup> Reader<'_, L> {
    fn bad(&self) -> WireError {
        WireError::BadValue(self.component)
    }

    fn var_int(&self, input: &mut &[u8]) -> Result<i32, WireError> {
        read_var_int(input, |error| WireError::of_value(error, self.component))
    }

    fn length(&self, input: &mut &[u8]) -> Result<usize, WireError> {
        usize::try_from(self.var_int(input)?).map_err(|_| self.bad())
    }

    fn known_id(&self, input: &mut &[u8], table: NameTable) -> Result<u16, WireError> {
        let id = self.var_int(input)?;
        self.named_id(id, table)
    }

    fn bytes<const N: usize>(&self, input: &mut &[u8]) -> Result<[u8; N], WireError> {
        let (bytes, rest) = input
            .split_first_chunk::<N>()
            .ok_or(WireError::UnexpectedEnd)?;
        *input = rest;
        Ok(*bytes)
    }

    fn boolean(&self, input: &mut &[u8]) -> Result<bool, WireError> {
        match self.bytes(input)? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(self.bad()),
        }
    }

    fn named_id(&self, id: i32, table: NameTable) -> Result<u16, WireError> {
        u16::try_from(id)
            .ok()
            .filter(|id| self.names.name(table, *id).is_some())
            .ok_or(WireError::UnknownEntry {
                component: self.component,
                table,
            })
    }

    fn list<T>(
        &self,
        input: &mut &[u8],
        read: impl FnMut(&Self, &mut &[u8]) -> Result<T, WireError>,
    ) -> Result<Vec<T>, WireError> {
        let count = self.length(input)?;
        let budget = input.len() / mem::size_of::<T>().max(1);
        self.elements(input, count, Vec::with_capacity(count.min(budget)), read)
    }

    fn templates<T>(
        &self,
        input: &mut &[u8],
        max: usize,
        read: impl FnMut(&Self, &mut &[u8]) -> Result<T, WireError>,
    ) -> Result<Vec<T>, WireError> {
        let count = self.length(input)?;
        if count > max {
            return Err(WireError::OutOfRange(self.component));
        }
        self.elements(input, count, Vec::new(), read)
    }

    fn elements<T>(
        &self,
        input: &mut &[u8],
        count: usize,
        mut values: Vec<T>,
        mut read: impl FnMut(&Self, &mut &[u8]) -> Result<T, WireError>,
    ) -> Result<Vec<T>, WireError> {
        for _ in 0..count {
            values.push(read(self, input)?);
        }
        Ok(values)
    }

    fn list_templates(
        &self,
        input: &mut &[u8],
        max: usize,
    ) -> Result<Vec<ItemTemplate>, WireError> {
        self.templates(input, max, |reader, input| {
            reader.template(input, LIST_TEMPLATE_LEVELS)
        })
    }

    fn template(&self, input: &mut &[u8], levels: u32) -> Result<ItemTemplate, WireError> {
        let depth = self.depth.saturating_add(levels);
        if depth > MAX_DEPTH {
            return Err(WireError::TooDeep);
        }
        let kind = u16::try_from(self.var_int(input)?).map_err(|_| WireError::UnknownItem)?;
        let item = self
            .names
            .name(NameTable::Item, kind)
            .ok_or(WireError::UnknownItem)?;
        let air = is_air(item);
        let count = self.var_int(input)?;
        let mut stack = ItemTemplate::new(Kind(kind), Count::ONE);
        read_patch(input, self.names, Entries::Bare, depth, &mut stack)?;
        if air {
            return Err(WireError::EmptyStack);
        }
        stack.count = match u8::try_from(count) {
            Ok(0) => return Err(WireError::EmptyStack),
            Ok(count) => Count::new(count).ok_or(WireError::CountOutOfRange)?,
            Err(_) if count < 0 => return Err(self.bad()),
            Err(_) => return Err(WireError::CountOutOfRange),
        };
        Ok(stack)
    }

    fn custom_data(&self, input: &mut &[u8]) -> Result<NbtCompound, WireError> {
        let mut bytes = mcrs_minecraft_nbt::split_wire(input)
            .map_err(|error| WireError::of_value(&error, self.component))?;
        match mcrs_minecraft_nbt::without_nbt_budget(|| NbtTag::decode(&mut bytes)) {
            Ok(NbtTag::Compound(compound)) => Ok(compound),
            Ok(_) => Err(self.bad()),
            Err(error) => Err(WireError::of_value(&error, self.component)),
        }
    }

    fn bee(&self, input: &mut &[u8]) -> Result<BeeOccupant, WireError> {
        let entity_type = EntityTypeId(self.known_id(input, NameTable::EntityType)?);
        Ok(BeeOccupant {
            entity_data: EntityData::new(entity_type, self.custom_data(input)?),
            ticks_in_hive: self.var_int(input)?,
            min_ticks_in_hive: self.var_int(input)?,
        })
    }
}
