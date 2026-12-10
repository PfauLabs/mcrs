use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_nbt::NBT_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_INT_ARRAY_TAG;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::without_nbt_budget;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::Decode;
use serde::Deserialize;
use serde::Serialize;
use serde::Serializer;
use serde::ser::Error;
use serde::ser::SerializeMap;
use serde::ser::SerializeSeq;

use crate::leaf::Bounds;
use crate::leaf::Leaf;
use crate::name_lookup::NameLookup;
use crate::name_table::NameTable;
use crate::shape::ArrayForm;
use crate::shape::Field;
use crate::shape::FieldDefault;
use crate::shape::Held;
use crate::shape::InlineForm;
use crate::shape::NbtForm;
use crate::shape::Roots;
use crate::shape::Shape;
use crate::shape::Single;
use crate::shape::Tag;
use crate::shape::Write;
use crate::shape_error::ShapeError;
use crate::value_ref::Elements;
use crate::value_ref::Entries;
use crate::value_ref::EntryKey;
use crate::value_ref::EntryRef;
use crate::value_ref::EntrySet;
use crate::value_ref::FieldRef;
use crate::value_ref::Record;
use crate::value_ref::StackRef;
use crate::value_ref::ValueRef;
use crate::value_ref::ValueView;

const ID: &str = "id";
const COUNT: &str = "count";
const COMPONENTS: &str = "components";
const SLOT: &str = "slot";
const ITEM: &str = "item";
const MIN: &str = "min";
const MAX: &str = "max";
const TAG_MARKER: &str = "#";
const REMOVAL_MARKER: &str = "!";
const NO_SAVED_FORM: &str = "the value has no saved form";

pub struct Saved<'a, L> {
    value: Value<'a, L>,
}

impl<'a, L: NameLookup> Saved<'a, L> {
    pub(crate) fn new(value: ValueRef<'a>, component: ComponentType, names: &'a L) -> Self {
        let walk = Walk { component, names };
        Self {
            value: Value {
                walk,
                at: At::Value(value),
            },
        }
    }
}

impl<L: NameLookup> Serialize for Saved<'_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(serializer)
    }
}

struct Walk<'a, L> {
    component: ComponentType,
    names: &'a L,
}

impl<L> Clone for Walk<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for Walk<'_, L> {}

impl<'a, L: NameLookup> Walk<'a, L> {
    fn bad(self) -> ShapeError {
        ShapeError::BadShape(self.component)
    }

    fn name(self, table: NameTable, id: i32) -> Result<ResourceLocation<'a>, ShapeError> {
        u16::try_from(id)
            .ok()
            .and_then(|id| self.names.name(table, id))
            .ok_or(ShapeError::UnknownEntry {
                component: self.component,
                table,
            })
    }

    fn tag_name(self, table: NameTable, id: i32) -> Result<ResourceLocation<'a>, ShapeError> {
        u16::try_from(id)
            .ok()
            .and_then(|id| self.names.tag_name(table, id))
            .ok_or(ShapeError::UnknownTag {
                component: self.component,
                table,
            })
    }

    fn has_saved_entries(self, stack: &StackRef<'a>) -> Result<bool, ShapeError> {
        for entry in stack.values() {
            if let (EntryKey::Component(component), _) = entry?
                && component_type(i32::from(component.0))?.is_persistent()
            {
                return Ok(true);
            }
        }
        for removal in stack.removals() {
            if component_type(removal?)?.is_persistent() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn omits(field: &Field, item: &FieldRef<'_>) -> bool {
    if field.held == Held::No {
        return true;
    }
    let value = item.value();
    let optional = matches!(value.shape(), Some(Shape::Optional(_)));
    if optional && value.bytes().first() == Some(&0) {
        return true;
    }
    if field.write == Write::Always || field.default == FieldDefault::Absent {
        return false;
    }
    item.is_default()
}

fn component_type(raw: i32) -> Result<DataComponentType, ShapeError> {
    usize::try_from(raw)
        .ok()
        .and_then(|id| DataComponentType::ALL.get(id).copied())
        .ok_or(ShapeError::UnknownComponentType(raw))
}

#[derive(Clone, Copy)]
enum Ints<'a> {
    Position([i32; 3]),
    Items(Elements<'a>),
}

#[derive(Clone, Copy)]
enum At<'a> {
    Value(ValueRef<'a>),
    IntArray(Ints<'a>),
    IntList(Ints<'a>),
    Stack(StackRef<'a>),
    Components(StackRef<'a>),
    Slot { slot: i32, item: StackRef<'a> },
}

#[derive(Clone, Copy, PartialEq)]
enum Bound {
    Int(i32),
    Double(f64),
}

impl Serialize for Bound {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Int(int) => serializer.serialize_i32(*int),
            Self::Double(double) => serializer.serialize_f64(*double),
        }
    }
}

struct Value<'a, L> {
    walk: Walk<'a, L>,
    at: At<'a>,
}

impl<L: NameLookup> Serialize for Value<'_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.at {
            At::Value(value) => self.value(value, serializer),
            At::IntArray(ints) => {
                if serializer.is_human_readable() {
                    return self.int_list(ints, serializer);
                }
                serializer.serialize_newtype_variant(
                    NBT_ARRAY_TAG,
                    0,
                    NBT_INT_ARRAY_TAG,
                    &self.at(At::IntList(ints)),
                )
            }
            At::IntList(ints) => self.int_list(ints, serializer),
            At::Stack(stack) => self.stack(&stack, serializer),
            At::Components(stack) => self.components(&stack, serializer),
            At::Slot { slot, item } => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry(SLOT, &slot)?;
                map.serialize_entry(ITEM, &self.at(At::Stack(item)))?;
                map.end()
            }
        }
    }
}

impl<'a, L: NameLookup> Value<'a, L> {
    fn at(&self, at: At<'a>) -> Self {
        Self {
            walk: self.walk,
            at,
        }
    }

    fn rest(&self, value: ValueRef<'a>) -> Self {
        self.at(At::Value(value))
    }

    fn value<S: Serializer>(&self, value: ValueRef<'a>, serializer: S) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let shape = value.shape();
        match value.view().map_err(S::Error::custom)? {
            ValueView::Leaf(leaf) => self.leaf(leaf, serializer),
            ValueView::Optional(Some(item)) => self.rest(item).serialize(serializer),
            ValueView::Optional(None) => Err(S::Error::custom(NO_SAVED_FORM)),
            ValueView::Elements(items) => self.elements(shape, items, serializer),
            ValueView::Entries(entries) => self.entries(shape, entries, serializer),
            ValueView::Record(record) => {
                let Some(Shape::Record { fields, .. }) = shape else {
                    return Err(S::Error::custom(walk.bad()));
                };
                let mut map = serializer.serialize_map(None)?;
                self.fields(&mut map, fields, &record)?;
                map.end()
            }
            ValueView::Entry(entry) => self.entry(shape, entry, serializer),
            ValueView::EntrySet(set) => {
                let Some(Shape::EntrySet(table)) = shape else {
                    return Err(S::Error::custom(walk.bad()));
                };
                self.entry_set(*table, set, serializer)
            }
            ValueView::Case { index, value } => {
                let Some(Shape::Choice { tag, .. }) = shape else {
                    return Err(S::Error::custom(walk.bad()));
                };
                self.choice(*tag, index, value, serializer)
            }
            ValueView::Stack(stack) => self.stack(&stack, serializer),
            ValueView::Nbt(bytes) => match shape {
                Some(Shape::Nbt(NbtForm::Snbt)) => {
                    let tag = nbt(bytes).map_err(S::Error::custom)?;
                    serializer.serialize_str(&mcrs_minecraft_snbt::write(&tag))
                }
                _ => NetworkNbt(bytes).serialize(serializer),
            },
            ValueView::TypedNbt { entry, nbt: bytes } => {
                let Some(Shape::TypedNbt(table)) = shape else {
                    return Err(S::Error::custom(walk.bad()));
                };
                let name = walk.name(*table, entry).map_err(S::Error::custom)?;
                let Ok(NbtTag::Compound(compound)) = nbt(bytes) else {
                    return Err(S::Error::custom(walk.bad()));
                };
                let mut map = serializer.serialize_map(None)?;
                for (key, value) in &compound.child_tags {
                    map.serialize_entry(key, value)?;
                }
                map.serialize_entry(ID, &Named::plain(name))?;
                map.end()
            }
        }
    }

    fn leaf<S: Serializer>(&self, leaf: Leaf<'a>, serializer: S) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        match leaf {
            Leaf::Unit => serializer.serialize_map(Some(0))?.end(),
            Leaf::Bool(value) => serializer.serialize_bool(value),
            Leaf::Byte(byte) => serializer.serialize_i8(byte.cast_signed()),
            Leaf::Int(int) => serializer.serialize_i32(int),
            Leaf::Long(long) => serializer.serialize_i64(long),
            Leaf::Float(float) => serializer.serialize_f32(float),
            Leaf::Double(double) => serializer.serialize_f64(double),
            Leaf::String(text) => serializer.serialize_str(text),
            Leaf::Name(text) => {
                let name =
                    ResourceLocation::read(text).map_err(|_| S::Error::custom(walk.bad()))?;
                serializer.collect_str(&name)
            }
            Leaf::Word(word) => serializer.serialize_str(word.name),
            Leaf::Text(tape) if serializer.is_human_readable() => {
                let text = <Text>::deserialize(tape).map_err(|_| S::Error::custom(walk.bad()))?;
                text.serialize(serializer)
            }
            Leaf::Text(tape) => tape.serialize(serializer),
            Leaf::Position { x, y, z } => self
                .at(At::IntArray(Ints::Position([x, y, z])))
                .serialize(serializer),
            Leaf::Bounds(bounds) => {
                let (min, max) = match bounds {
                    Bounds::Int { min, max } => (min.map(Bound::Int), max.map(Bound::Int)),
                    Bounds::Double { min, max } => (min.map(Bound::Double), max.map(Bound::Double)),
                };
                match (min, max) {
                    (Some(min), Some(max)) if min == max => min.serialize(serializer),
                    _ => {
                        let mut map = serializer.serialize_map(None)?;
                        if let Some(min) = min {
                            map.serialize_entry(MIN, &min)?;
                        }
                        if let Some(max) = max {
                            map.serialize_entry(MAX, &max)?;
                        }
                        map.end()
                    }
                }
            }
        }
    }

    fn elements<S: Serializer>(
        &self,
        shape: Option<&'a Shape>,
        mut items: Elements<'a>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match shape {
            Some(Shape::List {
                single: Single::Bare,
                ..
            }) if items.len() == 1 => {
                let item = items
                    .next()
                    .ok_or_else(|| S::Error::custom(self.walk.bad()))?;
                self.rest(item.map_err(S::Error::custom)?)
                    .serialize(serializer)
            }
            Some(Shape::Repeat {
                saved: ArrayForm::IntArray,
                ..
            }) => self
                .at(At::IntArray(Ints::Items(items)))
                .serialize(serializer),
            Some(Shape::Slots { .. }) => self.slots(items, serializer),
            _ => {
                let mut list = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    list.serialize_element(&self.rest(item.map_err(S::Error::custom)?))?;
                }
                list.end()
            }
        }
    }

    fn entries<S: Serializer>(
        &self,
        shape: Option<&'a Shape>,
        entries: Entries<'a>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let mut map = serializer.serialize_map(Some(entries.len()))?;
        for entry in entries {
            let (key, value) = entry.map_err(S::Error::custom)?;
            match (shape, key) {
                (Some(Shape::Map { .. }), EntryKey::Value(key)) => {
                    map.serialize_entry(&self.rest(key), &self.rest(value))?;
                }
                (
                    Some(Shape::KeyedMap {
                        roots: Roots::Component,
                        ..
                    }),
                    EntryKey::Component(component),
                ) => {
                    let kind = component_type(i32::from(component.0)).map_err(S::Error::custom)?;
                    map.serialize_entry(kind.as_static_str(), &self.rest(value))?;
                }
                (
                    Some(Shape::KeyedMap {
                        roots: Roots::Predicate,
                        ..
                    }),
                    EntryKey::Component(component),
                ) => {
                    let key = DataComponentType::ALL
                        .get(usize::from(component.0))
                        .ok_or_else(|| S::Error::custom(walk.bad()))?;
                    map.serialize_entry(key.as_static_str(), &self.rest(value))?;
                }
                (
                    Some(Shape::KeyedMap {
                        roots: Roots::Predicate,
                        ..
                    }),
                    EntryKey::Predicate(id),
                ) => {
                    let key = DataComponentPredicateType::ALL
                        .get(usize::from(id))
                        .ok_or_else(|| S::Error::custom(walk.bad()))?;
                    map.serialize_entry(key.as_static_str(), &self.rest(value))?;
                }
                _ => return Err(S::Error::custom(walk.bad())),
            }
        }
        map.end()
    }

    fn entry<S: Serializer>(
        &self,
        shape: Option<&'a Shape>,
        entry: EntryRef<'a>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        match (shape, entry) {
            (Some(Shape::Entry(table)), EntryRef::Id(id))
            | (
                Some(Shape::EntryOrInline {
                    registry: table, ..
                }),
                EntryRef::Id(id),
            ) => serializer.collect_str(&walk.name(*table, id).map_err(S::Error::custom)?),
            (
                Some(Shape::EntryOrInline {
                    saved: InlineForm::Both,
                    ..
                }),
                EntryRef::Inline(value),
            ) => self.rest(value).serialize(serializer),
            (Some(Shape::EntryOrInline { .. }), EntryRef::Inline(_)) => {
                Err(S::Error::custom(NO_SAVED_FORM))
            }
            _ => Err(S::Error::custom(walk.bad())),
        }
    }

    fn fields<M: SerializeMap>(
        &self,
        map: &mut M,
        fields: &[Field],
        record: &Record<'a>,
    ) -> Result<(), M::Error> {
        for (field, item) in fields.iter().zip(record.fields()) {
            let item = item.map_err(M::Error::custom)?;
            if !omits(field, &item) {
                map.serialize_entry(field.name, &self.rest(item.value()))?;
            }
        }
        Ok(())
    }

    fn int_list<S: Serializer>(&self, ints: Ints<'a>, serializer: S) -> Result<S::Ok, S::Error> {
        match ints {
            Ints::Position(ints) => {
                let mut list = serializer.serialize_seq(Some(ints.len()))?;
                for int in ints {
                    list.serialize_element(&int)?;
                }
                list.end()
            }
            Ints::Items(items) => {
                let mut list = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    let item = item.map_err(S::Error::custom)?;
                    let ValueView::Leaf(Leaf::Int(int)) = item.view().map_err(S::Error::custom)?
                    else {
                        return Err(S::Error::custom(self.walk.bad()));
                    };
                    list.serialize_element(&int)?;
                }
                list.end()
            }
        }
    }

    fn entry_set<S: Serializer>(
        &self,
        table: NameTable,
        set: EntrySet<'a>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        match set {
            EntrySet::Tag(id) => {
                let name = walk.tag_name(table, id).map_err(S::Error::custom)?;
                Named {
                    marker: TAG_MARKER,
                    name,
                }
                .serialize(serializer)
            }
            EntrySet::Ids(mut ids) if ids.len() == 1 => {
                let id = ids
                    .next()
                    .ok_or_else(|| S::Error::custom(walk.bad()))?
                    .map_err(S::Error::custom)?;
                serializer.collect_str(&walk.name(table, id).map_err(S::Error::custom)?)
            }
            EntrySet::Ids(ids) => {
                let mut list = serializer.serialize_seq(Some(ids.len()))?;
                for id in ids {
                    let id = id.map_err(S::Error::custom)?;
                    let name = walk.name(table, id).map_err(S::Error::custom)?;
                    list.serialize_element(&Named::plain(name))?;
                }
                list.end()
            }
        }
    }

    fn choice<S: Serializer>(
        &self,
        tag: Tag,
        index: u32,
        value: ValueRef<'a>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let (key, name) = match tag {
            Tag::Bool => return self.rest(value).serialize(serializer),
            Tag::Word { key, words } => {
                let word = usize::try_from(index)
                    .ok()
                    .and_then(|index| words.get(index))
                    .ok_or_else(|| S::Error::custom(walk.bad()))?;
                (key, CaseName::Word(word))
            }
            Tag::Entry { key, registry } => {
                let id = i32::try_from(index).map_err(|_| S::Error::custom(walk.bad()))?;
                (
                    key,
                    CaseName::Entry(walk.name(registry, id).map_err(S::Error::custom)?),
                )
            }
        };
        let mut map = serializer.serialize_map(None)?;
        match (value.shape(), value.view().map_err(S::Error::custom)?) {
            (Some(Shape::Record { fields, .. }), ValueView::Record(record)) => {
                self.fields(&mut map, fields, &record)?;
            }
            (_, ValueView::Leaf(Leaf::Unit)) => {}
            _ => return Err(S::Error::custom(NO_SAVED_FORM)),
        }
        match name {
            CaseName::Word(word) => map.serialize_entry(key, word)?,
            CaseName::Entry(name) => map.serialize_entry(key, &Named::plain(name))?,
        }
        map.end()
    }

    fn slots<S: Serializer>(&self, items: Elements<'a>, serializer: S) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let mut list = serializer.serialize_seq(None)?;
        for (slot, item) in items.enumerate() {
            let item = item.map_err(S::Error::custom)?;
            let ValueView::Optional(item) = item.view().map_err(S::Error::custom)? else {
                return Err(S::Error::custom(walk.bad()));
            };
            let Some(item) = item else {
                continue;
            };
            let ValueView::Stack(item) = item.view().map_err(S::Error::custom)? else {
                return Err(S::Error::custom(walk.bad()));
            };
            let slot = i32::try_from(slot).map_err(|_| S::Error::custom(walk.bad()))?;
            list.serialize_element(&self.at(At::Slot { slot, item }))?;
        }
        list.end()
    }

    fn stack<S: Serializer>(&self, stack: &StackRef<'a>, serializer: S) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let item = walk
            .name(NameTable::Item, stack.item())
            .map_err(S::Error::custom)?;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry(ID, &Named::plain(item))?;
        if stack.count() != 1 {
            map.serialize_entry(COUNT, &stack.count())?;
        }
        let saved = walk.has_saved_entries(stack).map_err(S::Error::custom)?;
        if saved {
            map.serialize_entry(COMPONENTS, &self.at(At::Components(*stack)))?;
        }
        map.end()
    }

    fn components<S: Serializer>(
        &self,
        stack: &StackRef<'a>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let mut map = serializer.serialize_map(None)?;
        for entry in stack.values() {
            let (key, value) = entry.map_err(S::Error::custom)?;
            let EntryKey::Component(component) = key else {
                return Err(S::Error::custom(walk.bad()));
            };
            let kind = component_type(i32::from(component.0)).map_err(S::Error::custom)?;
            if kind.is_persistent() {
                map.serialize_entry(kind.as_static_str(), &self.rest(value))?;
            }
        }
        for removal in stack.removals() {
            let kind =
                component_type(removal.map_err(S::Error::custom)?).map_err(S::Error::custom)?;
            if kind.is_persistent() {
                map.serialize_entry(&Removal(kind.as_static_str()), &EmptyMap)?;
            }
        }
        map.end()
    }
}

enum CaseName<'a> {
    Word(&'static str),
    Entry(ResourceLocation<'a>),
}

struct NetworkNbt<'a>(&'a [u8]);

impl Serialize for NetworkNbt<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Serialize::serialize(&nbt(self.0).map_err(S::Error::custom)?, serializer)
    }
}

struct Named<'a> {
    marker: &'static str,
    name: ResourceLocation<'a>,
}

impl<'a> Named<'a> {
    fn plain(name: ResourceLocation<'a>) -> Self {
        Self { marker: "", name }
    }
}

impl Serialize for Named<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("{}{}", self.marker, self.name))
    }
}

struct Removal(&'static str);

impl Serialize for Removal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("{REMOVAL_MARKER}{}", self.0))
    }
}

struct EmptyMap;

impl Serialize for EmptyMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_map(Some(0))?.end()
    }
}

fn nbt(mut bytes: &[u8]) -> Result<NbtTag, &'static str> {
    without_nbt_budget(|| NbtTag::decode(&mut bytes)).map_err(|_| NO_SAVED_FORM)
}
