use alloc::format;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::ops::RangeInclusive;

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
use mcrs_minecraft_item_component::UndecodedValue;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_resource::{DEFAULT_NAMESPACE, ResourceLocation};
use mcrs_minecraft_snbt::parse_compound;

use crate::SavedError;
use crate::SlotStack;
use crate::fault::Fault;
use crate::is_air::is_air;
use crate::nbt_bytes::decode;
use crate::nbt_bytes::encode;
use crate::nbt_depth::check_nbt_depth;
use crate::nbt_depth::check_saved_depth;
use crate::nbt_level::LIST_TEMPLATE_LEVELS;
use crate::nbt_level::STACK_LEVEL;
use crate::saved_bytes::read_saved_bytes;
use crate::saved_form::saved_form;
use crate::saved_key::KeyKind;
use crate::saved_key::REMOVAL_MARKER;
use crate::saved_key::SavedKey;
use crate::tag_number::TagNumber;
use crate::tag_sink::TagSink;
use crate::value_range::NOT_NEGATIVE;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::Saved;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_nbt::MAX_DEPTH;

const ID: &str = "id";
const COUNT: &str = "count";
const COMPONENTS: &str = "components";
const SLOT: &str = "Slot";
const SHAPED_CAPACITY: usize = 64;

pub fn read_saved<L: NameLookup>(
    saved: &NbtCompound,
    names: &L,
) -> Result<ItemTemplate, SavedError> {
    if saved.depth(MAX_DEPTH) > MAX_DEPTH {
        return Err(SavedError::TooDeep);
    }
    let stack = read_stack(saved, names, STACK_LEVEL)?;
    check_nbt_depth(stack.patch(), names).map_err(Fault::into_saved)?;
    Ok(stack)
}

fn read_item<L: NameLookup>(id: &str, names: &L) -> Result<Kind, SavedError> {
    let item = ResourceLocation::read(id).map_err(|_| SavedError::BadItemId)?;
    if is_air(item) {
        return Err(SavedError::AirItem);
    }
    names
        .id(NameTable::Item, item)
        .map(Kind)
        .ok_or(SavedError::UnknownItem)
}

fn read_stack<L: NameLookup>(
    saved: &NbtCompound,
    names: &L,
    depth: u32,
) -> Result<ItemTemplate, SavedError> {
    let Some(NbtTag::String(id)) = saved.get(ID) else {
        return Err(SavedError::BadItemId);
    };
    let kind = read_item(id, names)?;
    let count = match saved.get(COUNT) {
        None => 1,
        Some(count) => TagNumber::of(count).ok_or(SavedError::BadCount)?.to_int(),
    };
    let count = u8::try_from(count)
        .ok()
        .and_then(Count::new)
        .ok_or(SavedError::BadCount)?;
    let mut stack = ItemTemplate::new(kind, count);
    match saved.get(COMPONENTS) {
        None => {}
        Some(NbtTag::Compound(patch)) => {
            for (index, (key, value)) in patch.child_tags.iter().enumerate() {
                let key = SavedKey::read(key)?;
                if key.is_repeated(patch.child_tags.get(..index).unwrap_or_default()) {
                    return Err(SavedError::RepeatedKey);
                }
                let entry = read_entry(key, value, names, depth)?;
                stack.put_entry(entry);
            }
        }
        Some(_) => return Err(SavedError::BadPatch),
    }
    Ok(stack)
}

pub fn write_saved<L: NameLookup>(
    stack: &ItemTemplate,
    names: &L,
) -> Result<NbtCompound, SavedError> {
    let item = names
        .name(NameTable::Item, stack.kind.0)
        .ok_or(SavedError::UnnamedId(NameTable::Item))?;
    if is_air(item) {
        return Err(SavedError::AirItem);
    }
    let count = stack.count.get();
    check_saved_depth(stack.patch(), names).map_err(Fault::into_saved)?;
    let mut saved = NbtCompound::new();
    saved.put(ID, NbtTag::String(item.to_string()));
    saved.put(COUNT, NbtTag::Int(i32::from(count)));
    let mut patch = NbtCompound::new();
    for entry in stack.patch() {
        write_entry(entry, names, &mut patch)?;
    }
    if !patch.is_empty() {
        saved.put(COMPONENTS, NbtTag::Compound(patch));
    }
    Ok(saved)
}

pub fn read_saved_optional<L: NameLookup>(
    saved: &NbtCompound,
    names: &L,
) -> Result<Option<ItemTemplate>, SavedError> {
    if saved.is_empty() {
        Ok(None)
    } else {
        read_saved(saved, names).map(Some)
    }
}

pub fn write_saved_optional<L: NameLookup>(
    stack: Option<&ItemTemplate>,
    names: &L,
) -> Result<NbtCompound, SavedError> {
    match stack {
        Some(stack) => write_saved(stack, names),
        None => Ok(NbtCompound::new()),
    }
}

pub fn read_saved_with_slot<L: NameLookup>(
    saved: &NbtCompound,
    names: &L,
) -> Result<SlotStack<ItemTemplate>, SavedError> {
    let slot = match saved.get(SLOT) {
        None => 0,
        Some(NbtTag::Byte(slot)) => slot.cast_unsigned(),
        Some(_) => return Err(SavedError::BadSlot),
    };
    let stack = read_saved(saved, names)?;
    Ok(SlotStack { slot, stack })
}

pub fn write_saved_with_slot<L: NameLookup>(
    slot: u8,
    stack: &ItemTemplate,
    names: &L,
) -> Result<NbtCompound, SavedError> {
    let mut saved = write_saved(stack, names)?;
    saved.put(SLOT, NbtTag::Byte(slot.cast_signed()));
    Ok(saved)
}

fn read_entry<L: NameLookup>(
    key: SavedKey<'_>,
    value: &NbtTag,
    names: &L,
    depth: u32,
) -> Result<PatchEntry, SavedError> {
    let name = key.name;
    let builtin = BuiltinKey::from_location(name);
    if builtin.is_none() && names.id(NameTable::DataComponentType, name).is_none() {
        return Err(SavedError::UnknownComponentType);
    }
    match (key.kind, builtin) {
        (KeyKind::Removal, _) => read_removal(builtin, name, value),
        (KeyKind::Value, Some(component)) => {
            read_value_at(component, value, names, depth).map(PatchEntry::Value)
        }
        (KeyKind::Value, None) => read_shaped(name, value, names),
    }
}

#[inline(never)]
fn read_shaped<L: NameLookup>(
    name: ResourceLocation<'_>,
    value: &NbtTag,
    names: &L,
) -> Result<PatchEntry, SavedError> {
    let Some(kind) = DataComponentType::get(name) else {
        return read_undecoded(name, value);
    };
    let component = ComponentType(kind.id().number());
    let mut bytes = Vec::with_capacity(SHAPED_CAPACITY);
    if read_saved_bytes(component, value, names, &mut bytes)?.is_none() {
        return read_undecoded(name, value);
    }
    Ok(PatchEntry::UndecodedWire(UndecodedWireValue::new(
        component, None, bytes,
    )))
}

#[inline(never)]
fn read_removal(
    builtin: Option<BuiltinKey>,
    name: ResourceLocation<'_>,
    value: &NbtTag,
) -> Result<PatchEntry, SavedError> {
    if !matches!(value, NbtTag::Compound(_)) {
        return Err(SavedError::BadRemovalValue);
    }
    match builtin {
        Some(component) => Ok(PatchEntry::Removal(component)),
        None => DataComponentType::get(name)
            .map(|kind| PatchEntry::UndecodedRemoval(ComponentType(kind.id().number())))
            .ok_or(SavedError::UnknownComponentType),
    }
}

#[inline(never)]
fn read_undecoded(name: ResourceLocation<'_>, value: &NbtTag) -> Result<PatchEntry, SavedError> {
    Ok(PatchEntry::Undecoded(UndecodedValue {
        name: name.to_buf(),
        bytes: encode(value)?,
    }))
}

fn write_entry<L: NameLookup>(
    entry: &PatchEntry,
    names: &L,
    patch: &mut NbtCompound,
) -> Result<(), SavedError> {
    match entry {
        PatchEntry::Value(value) => {
            let key = format!("{DEFAULT_NAMESPACE}:{}", value.key().path());
            patch.put(&key, write_value(value, names)?);
        }
        PatchEntry::Removal(component) => {
            let key = format!("{REMOVAL_MARKER}{DEFAULT_NAMESPACE}:{}", component.path());
            patch.put(&key, NbtTag::Compound(NbtCompound::new()));
        }
        PatchEntry::Undecoded(value) => patch.put(value.name.as_str(), decode(&value.bytes)?),
        PatchEntry::UndecodedRemoval(component) => {
            let kind = DataComponentType::ALL
                .get(usize::from(component.0))
                .ok_or(SavedError::UnknownComponentType)?;
            let key = format!("{REMOVAL_MARKER}{}", kind.location());
            patch.put(&key, NbtTag::Compound(NbtCompound::new()));
        }
        PatchEntry::UndecodedWire(value) => {
            let component = value.component();
            let refused = SavedError::WireValueOnly(component);
            let kind = DataComponentType::ALL
                .get(usize::from(component.0))
                .ok_or(refused)?;
            if kind.is_persistent() {
                let saved = Saved::new(SHAPES, component, value.bytes(), names).ok_or(refused)?;
                patch.put(
                    kind.as_static_str(),
                    to_nbt_tag(&saved).map_err(|_| refused)?,
                );
            }
        }
        PatchEntry::Custom(_) => {}
    }
    Ok(())
}

pub(crate) fn read_value<L: NameLookup>(
    component: BuiltinKey,
    tag: &NbtTag,
    names: &L,
) -> Result<Builtin, SavedError> {
    read_value_at(component, tag, names, STACK_LEVEL)
}

fn read_value_at<L: NameLookup>(
    component: BuiltinKey,
    tag: &NbtTag,
    names: &L,
    depth: u32,
) -> Result<Builtin, SavedError> {
    let reader = Reader {
        component,
        names,
        depth,
    };
    match component {
        BuiltinKey::ChargedProjectiles => {
            let list = reader.list(tag)?;
            if list.len() > ChargedProjectiles::MAX_PROJECTILES {
                return Err(SavedError::OutOfRange(component));
            }
            reader
                .templates(list)
                .map(|stacks| Builtin::ChargedProjectiles(ChargedProjectiles(stacks)))
        }
        BuiltinKey::BundleContents => reader
            .templates(reader.list(tag)?)
            .map(|stacks| Builtin::BundleContents(BundleContents(stacks))),
        _ => read_flat_value(&reader, tag),
    }
}

#[inline(never)]
fn read_flat_value<L: NameLookup>(
    reader: &Reader<'_, L>,
    tag: &NbtTag,
) -> Result<Builtin, SavedError> {
    let component = reader.component;
    Ok(match component {
        BuiltinKey::RepairCost => Builtin::RepairCost(RepairCost(reader.int(tag, NOT_NEGATIVE)?)),
        BuiltinKey::MapId => Builtin::MapId(MapId(reader.number(tag)?.to_int())),
        BuiltinKey::Profile => Builtin::Profile(reader.profile(tag)?),
        BuiltinKey::EnchantmentGlintOverride => {
            Builtin::EnchantmentGlintOverride(EnchantmentGlintOverride(reader.boolean(tag)?))
        }
        BuiltinKey::ChargedProjectiles | BuiltinKey::BundleContents => {
            return read_value_at(component, tag, reader.names, reader.depth);
        }
        BuiltinKey::Bees => Builtin::Bees(Bees(reader.each(reader.list(tag)?, Reader::bee)?)),
    })
}

struct Reader<'names, L> {
    component: BuiltinKey,
    names: &'names L,
    depth: u32,
}

impl<L: NameLookup> Reader<'_, L> {
    fn bad(&self) -> SavedError {
        SavedError::BadValue(self.component)
    }

    fn number(&self, tag: &NbtTag) -> Result<TagNumber, SavedError> {
        TagNumber::of(tag).ok_or(self.bad())
    }

    fn int(&self, tag: &NbtTag, range: RangeInclusive<i32>) -> Result<i32, SavedError> {
        let value = self.number(tag)?.to_int();
        if range.contains(&value) {
            Ok(value)
        } else {
            Err(SavedError::OutOfRange(self.component))
        }
    }

    fn boolean(&self, tag: &NbtTag) -> Result<bool, SavedError> {
        Ok(self.number(tag)?.is_true())
    }

    fn string<'tag>(&self, tag: &'tag NbtTag) -> Result<&'tag str, SavedError> {
        tag.extract_string().ok_or(self.bad())
    }

    fn map<'tag>(&self, tag: &'tag NbtTag) -> Result<&'tag NbtCompound, SavedError> {
        tag.extract_compound().ok_or(self.bad())
    }

    fn list<'tag>(&self, tag: &'tag NbtTag) -> Result<&'tag [NbtTag], SavedError> {
        tag.extract_list().ok_or(self.bad())
    }

    fn necessary<'tag>(
        &self,
        map: &'tag NbtCompound,
        field: &str,
    ) -> Result<&'tag NbtTag, SavedError> {
        map.get(field).ok_or(self.bad())
    }

    fn location<'text>(&self, text: &'text str) -> Result<ResourceLocation<'text>, SavedError> {
        ResourceLocation::read(text).map_err(|_| self.bad())
    }

    fn entry(&self, table: NameTable, name: ResourceLocation<'_>) -> Result<u16, SavedError> {
        self.names.id(table, name).ok_or(SavedError::UnknownEntry {
            component: self.component,
            table,
        })
    }

    fn profile(&self, tag: &NbtTag) -> Result<Profile, SavedError> {
        from_tag(tag.clone()).map_err(|_| self.bad())
    }

    fn entity_type(&self, text: &str) -> Result<EntityTypeId, SavedError> {
        self.entry(NameTable::EntityType, self.location(text)?)
            .map(EntityTypeId)
    }

    fn custom_data(&self, tag: &NbtTag) -> Result<NbtCompound, SavedError> {
        match tag {
            NbtTag::Compound(compound) => Ok(compound.clone()),
            NbtTag::String(text) => parse_compound(text).map_err(|_| self.bad()),
            _ => Err(self.bad()),
        }
    }

    fn each<T>(
        &self,
        list: &[NbtTag],
        mut read: impl FnMut(&Self, &NbtTag) -> Result<T, SavedError>,
    ) -> Result<Vec<T>, SavedError> {
        let mut values: Vec<T> = Vec::with_capacity(list.len());
        for element in list {
            values.push(read(self, element)?);
        }
        Ok(values)
    }

    fn templates(&self, list: &[NbtTag]) -> Result<Vec<ItemTemplate>, SavedError> {
        let mut stacks: Vec<ItemTemplate> = Vec::new();
        for element in list {
            stacks.push(self.template(element, LIST_TEMPLATE_LEVELS)?);
        }
        Ok(stacks)
    }

    fn template(&self, tag: &NbtTag, levels: u32) -> Result<ItemTemplate, SavedError> {
        let depth = self.depth.saturating_add(levels);
        if depth > MAX_DEPTH {
            return Err(SavedError::TooDeep);
        }
        match tag {
            NbtTag::String(id) => Ok(ItemTemplate::new(read_item(id, self.names)?, Count::ONE)),
            NbtTag::Compound(map) => read_stack(map, self.names, depth),
            _ => Err(self.bad()),
        }
    }

    fn entity_data(&self, tag: &NbtTag) -> Result<EntityData, SavedError> {
        let data = self.custom_data(tag)?;
        let entity_type = self.string(self.necessary(&data, EntityData::TYPE_KEY)?)?;
        let entity_type = self.entity_type(entity_type)?;
        Ok(EntityData::new(entity_type, data))
    }

    fn bee(&self, tag: &NbtTag) -> Result<BeeOccupant, SavedError> {
        let map = self.map(tag)?;
        Ok(BeeOccupant {
            entity_data: self.entity_data(self.necessary(map, "entity_data")?)?,
            ticks_in_hive: self.number(self.necessary(map, "ticks_in_hive")?)?.to_int(),
            min_ticks_in_hive: self
                .number(self.necessary(map, "min_ticks_in_hive")?)?
                .to_int(),
        })
    }
}

fn write_value<L: NameLookup>(value: &Builtin, names: &L) -> Result<NbtTag, SavedError> {
    saved_form(value, names, &mut TagSink).map_err(Fault::into_saved)
}
