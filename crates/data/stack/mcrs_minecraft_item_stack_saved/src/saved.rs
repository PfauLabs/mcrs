use alloc::format;
use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_codec::strict;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::Patch;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedValue;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::CompoundRef;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt::TagRef;
use mcrs_minecraft_nbt::TextRef;
use mcrs_minecraft_nbt_serde::NumberDeserializer;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_resource::ResourceLocation;

use crate::nbt_bytes::decode;
use crate::nbt_bytes::encode;
use crate::nbt_depth::check_nbt_depth;
use crate::nbt_depth::check_saved_depth;
use crate::saved_bytes::read_saved_bytes;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_shape_codec::Saved;
use mcrs_minecraft_item_stack::SavedError;
use mcrs_minecraft_nbt::MAX_DEPTH;
use mcrs_minecraft_nbt::Number;

const ID: &str = "id";
const COUNT: &str = "count";
const COMPONENTS: &str = "components";
const SLOT: &str = "Slot";
const SHAPED_CAPACITY: usize = 64;

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct SlotStack<S> {
    pub slot: u8,
    pub stack: S,
}

pub fn read_saved<'a, L: NameIds>(
    saved: impl Into<CompoundRef<'a>>,
    names: &L,
) -> Result<ItemTemplate, SavedError> {
    let saved = saved.into();
    if saved.is_deeper_than(MAX_DEPTH) {
        return Err(SavedError::TooDeep);
    }
    let stack = read_stack(saved, names)?;
    check_nbt_depth(stack.patch())?;
    Ok(stack)
}

fn read_item<L: NameIds>(id: &str, names: &L) -> Result<Kind, SavedError> {
    let item = ResourceLocation::read(id).map_err(|_| SavedError::BadItemId)?;
    if is_air(item) {
        return Err(SavedError::AirItem);
    }
    names
        .id(NameTable::Item, item)
        .map(Kind)
        .ok_or(SavedError::UnknownItem)
}

pub fn read_saved_unpatched<'a, L: NameIds>(
    saved: impl Into<CompoundRef<'a>>,
    names: &L,
) -> Result<ItemTemplate, SavedError> {
    let saved = saved.into();
    let Some(TagRef::String(id)) = saved.get(ID) else {
        return Err(SavedError::BadItemId);
    };
    let kind = read_item(&id.as_str(), names)?;
    let count = match saved.get(COUNT) {
        None => 1,
        Some(count) => TagNumber::of(count).ok_or(SavedError::BadCount)?.to_int(),
    };
    let count = u8::try_from(count)
        .ok()
        .and_then(Count::new)
        .ok_or(SavedError::BadCount)?;
    Ok(ItemTemplate::new(kind, count))
}

fn read_stack<L: NameIds>(saved: CompoundRef<'_>, names: &L) -> Result<ItemTemplate, SavedError> {
    let mut stack = read_saved_unpatched(saved, names)?;
    match saved.get(COMPONENTS) {
        None => {}
        Some(TagRef::Compound(patch)) => read_entries(patch, names, stack.patch_mut())?,
        Some(_) => return Err(SavedError::BadPatch),
    }
    Ok(stack)
}

pub fn read_saved_patch<'a, L: NameIds>(
    saved: impl Into<CompoundRef<'a>>,
    names: &L,
) -> Result<Patch, SavedError> {
    let saved = saved.into();
    if saved.is_deeper_than(MAX_DEPTH) {
        return Err(SavedError::TooDeep);
    }
    let mut patch = Patch::default();
    read_entries(saved, names, &mut patch)?;
    check_nbt_depth(&patch)?;
    Ok(patch)
}

fn read_entries<L: NameIds>(
    saved: CompoundRef<'_>,
    names: &L,
    patch: &mut Patch,
) -> Result<(), SavedError> {
    for (index, (key, value)) in saved.iter().enumerate() {
        let key = key.as_str();
        let key = SavedKey::read(&key)?;
        let before = patch.len();
        let read = read_entry(key, value, names).map(|entry| patch.put_entry(entry));
        if patch.len() == before
            && key.is_repeated(saved.iter().take(index).map(|(earlier, _)| earlier))
        {
            return Err(SavedError::RepeatedKey);
        }
        read?;
    }
    Ok(())
}

pub fn write_saved<L: NameIds + IdNames>(
    stack: &ItemTemplate,
    names: &L,
) -> Result<Compound, SavedError> {
    let item = names
        .name(NameTable::Item, stack.kind.0)
        .ok_or(SavedError::UnnamedId(NameTable::Item))?;
    if is_air(item) {
        return Err(SavedError::AirItem);
    }
    let count = stack.count.get();
    check_saved_depth(stack.patch(), names)?;
    let mut saved = Compound::new();
    saved.insert(ID, Tag::from(item.to_string()));
    saved.insert(COUNT, Tag::Int(i32::from(count)));
    let mut patch = Compound::new();
    for entry in stack.patch() {
        write_entry(entry, names, &mut patch)?;
    }
    if !patch.is_empty() {
        saved.insert(COMPONENTS, Tag::Compound(patch));
    }
    Ok(saved)
}

pub fn read_saved_template<'a, L: NameIds>(
    saved: impl Into<TagRef<'a>>,
    names: &L,
) -> Result<ItemTemplate, SavedError> {
    match saved.into() {
        TagRef::String(id) => Ok(ItemTemplate::new(
            read_item(&id.as_str(), names)?,
            Count::ONE,
        )),
        TagRef::Compound(saved) => read_saved(saved, names),
        _ => Err(SavedError::BadItemId),
    }
}

pub fn read_saved_optional<'a, L: NameIds>(
    saved: impl Into<CompoundRef<'a>>,
    names: &L,
) -> Result<Option<ItemTemplate>, SavedError> {
    let saved = saved.into();
    if saved.is_empty() {
        Ok(None)
    } else {
        read_saved(saved, names).map(Some)
    }
}

pub fn write_saved_optional<L: NameIds + IdNames>(
    stack: Option<&ItemTemplate>,
    names: &L,
) -> Result<Compound, SavedError> {
    match stack {
        Some(stack) => write_saved(stack, names),
        None => Ok(Compound::new()),
    }
}

pub fn read_slot(number: Number) -> Option<u8> {
    strict(NumberDeserializer::<mcrs_minecraft_nbt::Error>::new(number)).ok()
}

pub fn read_saved_with_slot<'a, L: NameIds>(
    saved: impl Into<CompoundRef<'a>>,
    names: &L,
) -> Result<SlotStack<ItemTemplate>, SavedError> {
    let saved = saved.into();
    let slot = match saved.get(SLOT) {
        None => 0,
        Some(tag) => tag
            .as_number()
            .and_then(read_slot)
            .ok_or(SavedError::BadSlot)?,
    };
    let stack = read_saved(saved, names)?;
    Ok(SlotStack { slot, stack })
}

pub fn write_saved_with_slot<L: NameIds + IdNames>(
    slot: u8,
    stack: &ItemTemplate,
    names: &L,
) -> Result<Compound, SavedError> {
    let mut saved = write_saved(stack, names)?;
    saved.insert(SLOT, Tag::Byte(slot.cast_signed()));
    Ok(saved)
}

fn read_entry<L: NameIds>(
    key: SavedKey<'_>,
    value: TagRef<'_>,
    names: &L,
) -> Result<PatchEntry, SavedError> {
    let name = key.name;
    let kind = DataComponentType::get(name);
    if kind.is_none() && names.id(NameTable::DataComponentType, name).is_none() {
        return Err(SavedError::UnknownComponentType);
    }
    if let Some(kind) = kind.filter(|kind| !kind.is_persistent()) {
        return Err(SavedError::WireValueOnly(ComponentType(kind.id().number())));
    }
    match key.kind {
        KeyKind::Removal => read_removal(kind, value),
        KeyKind::Value => read_shaped(name, kind, value, names),
    }
}

#[inline(never)]
fn read_shaped<L: NameIds>(
    name: ResourceLocation<'_>,
    kind: Option<DataComponentType>,
    value: TagRef<'_>,
    names: &L,
) -> Result<PatchEntry, SavedError> {
    let Some(kind) = kind else {
        return read_undecoded(name, value);
    };
    let component = ComponentType(kind.id().number());
    let mut bytes = Vec::with_capacity(SHAPED_CAPACITY);
    if read_saved_bytes(component, value, names, &mut bytes)?.is_none() {
        return read_undecoded(name, value);
    }
    Ok(PatchEntry::Value(UndecodedWireValue::new(component, bytes)))
}

#[inline(never)]
fn read_removal(
    kind: Option<DataComponentType>,
    value: TagRef<'_>,
) -> Result<PatchEntry, SavedError> {
    if !matches!(value, TagRef::Compound(_)) {
        return Err(SavedError::BadRemovalValue);
    }
    kind.map(|kind| PatchEntry::Removal(ComponentType(kind.id().number())))
        .ok_or(SavedError::UnknownComponentType)
}

#[inline(never)]
fn read_undecoded(name: ResourceLocation<'_>, value: TagRef<'_>) -> Result<PatchEntry, SavedError> {
    Ok(PatchEntry::Unknown(UndecodedValue {
        name: name.to_buf(),
        bytes: encode(value)?,
    }))
}

fn write_entry<L: NameIds + IdNames>(
    entry: &PatchEntry,
    names: &L,
    patch: &mut Compound,
) -> Result<(), SavedError> {
    let (component, value) = match entry {
        PatchEntry::Unknown(value) => {
            patch.insert(value.name.as_str(), decode(&value.bytes)?);
            return Ok(());
        }
        PatchEntry::Removal(component) => (*component, None),
        PatchEntry::Value(value) => (value.component(), Some(value)),
    };
    let refused = match value {
        Some(_) => SavedError::WireValueOnly(component),
        None => SavedError::UnknownComponentType,
    };
    let kind = DataComponentType::ALL
        .get(usize::from(component.0))
        .ok_or(refused)?;
    if !kind.is_persistent() {
        return Ok(());
    }
    match value {
        None => {
            let key = format!("{REMOVAL_MARKER}{}", kind.location());
            patch.insert(&key, Tag::Compound(Compound::new()));
        }
        Some(value) => {
            let saved = Saved::new(SHAPES, component, value.bytes(), names).ok_or(refused)?;
            patch.insert(
                kind.as_static_str(),
                to_nbt_tag(&saved).map_err(|_| refused)?,
            );
        }
    }
    Ok(())
}

const REMOVAL_MARKER: &str = "!";

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyKind {
    Value,
    Removal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct SavedKey<'key> {
    kind: KeyKind,
    name: ResourceLocation<'key>,
}

impl<'key> SavedKey<'key> {
    fn read(key: &'key str) -> Result<Self, SavedError> {
        let (kind, name) = match key.strip_prefix(REMOVAL_MARKER) {
            Some(name) => (KeyKind::Removal, name),
            None => (KeyKind::Value, key),
        };
        let name = ResourceLocation::read(name).map_err(|_| SavedError::BadKey)?;
        Ok(Self { kind, name })
    }

    fn is_repeated<'earlier>(self, mut earlier: impl Iterator<Item = TextRef<'earlier>>) -> bool {
        earlier.any(|key| SavedKey::read(&key.as_str()).is_ok_and(|key| key == self))
    }
}

#[derive(Clone, Copy)]
enum TagNumber {
    Integer(i64),
    Float(f32),
    Double(f64),
}

impl TagNumber {
    fn of(tag: TagRef<'_>) -> Option<Self> {
        match tag {
            TagRef::Byte(value) => Some(Self::Integer(i64::from(value))),
            TagRef::Short(value) => Some(Self::Integer(i64::from(value))),
            TagRef::Int(value) => Some(Self::Integer(i64::from(value))),
            TagRef::Long(value) => Some(Self::Integer(value)),
            TagRef::Float(value) => Some(Self::Float(value)),
            TagRef::Double(value) => Some(Self::Double(value)),
            _ => None,
        }
    }

    fn to_int(self) -> i32 {
        match self {
            Self::Integer(value) => value as i32,
            Self::Float(value) => value as i32,
            Self::Double(value) => value as i32,
        }
    }
}
