use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_nbt::NBT_ARRAY_TAG;
use mcrs_minecraft_nbt::NBT_INT_ARRAY_TAG;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::Decode;
use serde::Deserialize;
use serde::Serialize;
use serde::Serializer;
use serde::ser::Error;
use serde::ser::SerializeMap;
use serde::ser::SerializeSeq;

use mcrs_minecraft_item_shape::ArrayForm;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::FieldDefault;
use mcrs_minecraft_item_shape::FloatRange;
use mcrs_minecraft_item_shape::Held;
use mcrs_minecraft_item_shape::InlineForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NbtForm;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Number;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::Roots;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::Single;
use mcrs_minecraft_item_shape::TextTape;
use mcrs_minecraft_item_shape::ValueSplit;
use mcrs_minecraft_item_shape::Write;
use mcrs_minecraft_item_shape::{IdNames, NameIds};

use crate::stack_key::COMPONENTS;
use crate::stack_key::COUNT;
use crate::stack_key::ID;
use crate::stack_key::ITEM;
use crate::stack_key::MAX;
use crate::stack_key::MIN;
use crate::stack_key::REMOVAL_MARKER;
use crate::stack_key::SLOT;
use crate::stack_key::TAG_MARKER;
use crate::text_writer::listed_tape;

const NO_SAVED_FORM: &str = "the value has no saved form";

pub struct Saved<'a, L> {
    value: Value<'a, L>,
}

impl<'a, L> Saved<'a, L> {
    #[must_use]
    pub fn new(
        table: ShapeTable<'a>,
        component: ComponentType,
        bytes: &'a [u8],
        names: &'a L,
    ) -> Option<Self> {
        if !DataComponentType::ALL
            .get(usize::from(component.0))?
            .is_persistent()
        {
            return None;
        }
        Self::at_root(table, RootId::Component(component), bytes, names)
    }

    #[must_use]
    pub fn at_root(
        table: ShapeTable<'a>,
        root: RootId,
        bytes: &'a [u8],
        names: &'a L,
    ) -> Option<Self> {
        let node = table.root_node(root)?;
        let node = match table.node(node)? {
            Shape::SavedNbt(item) => *item,
            _ => node,
        };
        Some(Self::of_node(table, root, names, node, bytes))
    }

    pub(crate) fn of_node(
        table: ShapeTable<'a>,
        root: RootId,
        names: &'a L,
        node: NodeId,
        bytes: &'a [u8],
    ) -> Self {
        let walk = Walk { table, root, names };
        Self {
            value: Value {
                walk,
                at: At::Node { node, bytes },
            },
        }
    }
}

impl<L: NameIds + IdNames> Serialize for Saved<'_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(serializer)
    }
}

struct Walk<'a, L> {
    table: ShapeTable<'a>,
    root: RootId,
    names: &'a L,
}

impl<L> Clone for Walk<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for Walk<'_, L> {}

impl<'a, L: IdNames> Walk<'a, L> {
    fn splitter(self) -> ValueSplit<'a> {
        ValueSplit::new(self.table, self.root)
    }

    fn bad(self) -> ShapeError {
        ShapeError::bad_shape(self.root)
    }

    fn shape(self, node: NodeId) -> Result<&'a Shape, ShapeError> {
        self.table.node(node).ok_or(self.bad())
    }

    fn split(self, node: NodeId, input: &mut &'a [u8]) -> Result<&'a [u8], ShapeError> {
        self.splitter().split(node, input)
    }

    fn var_int(self, input: &mut &[u8]) -> Result<i32, ShapeError> {
        self.splitter().var_int(input)
    }

    fn int_in(self, min: i32, max: i32, input: &mut &[u8]) -> Result<i32, ShapeError> {
        let int = self.var_int(input)?;
        (min..=max).contains(&int).then_some(int).ok_or(self.bad())
    }

    fn float_in(self, range: FloatRange, input: &mut &[u8]) -> Result<f32, ShapeError> {
        let float = f32::from_be_bytes(self.fixed(input)?);
        range.contains(float).then_some(float).ok_or(self.bad())
    }

    fn count(self, input: &mut &[u8]) -> Result<usize, ShapeError> {
        usize::try_from(self.var_int(input)?).map_err(|_| self.bad())
    }

    fn boolean(self, input: &mut &[u8]) -> Result<bool, ShapeError> {
        self.splitter().boolean(input)
    }

    fn bound(self, number: Number, input: &mut &[u8]) -> Result<Option<Bound>, ShapeError> {
        if !self.boolean(input)? {
            return Ok(None);
        }
        let bound = match number {
            Number::Int => Bound::Int(self.var_int(input)?),
            Number::Double => Bound::Double(f64::from_be_bytes(self.fixed(input)?)),
        };
        Ok(Some(bound))
    }

    fn fixed<const N: usize>(self, input: &mut &[u8]) -> Result<[u8; N], ShapeError> {
        self.splitter().fixed(input)
    }

    fn string(self, input: &mut &'a [u8]) -> Result<&'a str, ShapeError> {
        let length = self.count(input)?;
        let bytes = self.splitter().take(input, length)?;
        core::str::from_utf8(bytes).map_err(|_| self.bad())
    }

    fn location(self, input: &mut &'a [u8]) -> Result<ResourceLocation<'a>, ShapeError> {
        ResourceLocation::read(self.string(input)?).map_err(|_| self.bad())
    }

    fn name(self, table: NameTable, id: i32) -> Result<ResourceLocation<'a>, ShapeError> {
        u16::try_from(id)
            .ok()
            .and_then(|id| self.names.name(table, id))
            .ok_or(ShapeError::unknown_entry(self.root, table))
    }

    fn tag_name(self, table: NameTable, id: i32) -> Result<ResourceLocation<'a>, ShapeError> {
        u16::try_from(id)
            .ok()
            .and_then(|id| self.names.tag_name(table, id))
            .ok_or(ShapeError::unknown_tag(self.root, table))
    }

    fn component_type(self, input: &mut &[u8]) -> Result<DataComponentType, ShapeError> {
        let raw = self.var_int(input)?;
        usize::try_from(raw)
            .ok()
            .and_then(|id| DataComponentType::ALL.get(id).copied())
            .ok_or(ShapeError::UnknownComponentType(raw))
    }

    fn component_root(self, kind: DataComponentType) -> Result<NodeId, ShapeError> {
        self.table
            .component_root(ComponentType(kind.id().number()))
            .ok_or(self.bad())
    }

    fn omits(
        self,
        fields: &[Field],
        index: usize,
        node: NodeId,
        bytes: &[u8],
        record: &[u8],
    ) -> Result<bool, ShapeError> {
        let field = fields.get(index).ok_or(self.bad())?;
        if field.held == Held::No {
            return Ok(true);
        }
        let optional = matches!(self.shape(node)?, Shape::Optional(_));
        if optional && bytes.first() == Some(&0) {
            return Ok(true);
        }
        if field.write == Write::Always {
            return Ok(false);
        }
        let default = match field.default {
            FieldDefault::Absent | FieldDefault::Unstated => return Ok(false),
            FieldDefault::Constant(bytes) => bytes,
            FieldDefault::Field(other) => {
                let range = self
                    .splitter()
                    .field_range(fields, usize::from(other), record)?;
                record.get(range).ok_or(self.bad())?
            }
        };
        Ok(bytes == default)
    }

    fn has_saved_entries(self, stack: &Stack<'a>) -> Result<bool, ShapeError> {
        let mut rest = stack.entries;
        for _ in 0..stack.values {
            let kind = self.component_type(&mut rest)?;
            if kind.is_persistent() {
                return Ok(true);
            }
            self.split(self.component_root(kind)?, &mut rest)?;
        }
        for _ in 0..stack.removals {
            if self.component_type(&mut rest)?.is_persistent() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn stack(self, input: &mut &'a [u8]) -> Result<Stack<'a>, ShapeError> {
        let item = self.var_int(input)?;
        let item = self.name(NameTable::Item, item)?;
        let count = self.var_int(input)?;
        let values = self.count(input)?;
        let removals = self.count(input)?;
        let start = *input;
        for _ in 0..values {
            let kind = self.component_type(input)?;
            self.split(self.component_root(kind)?, input)?;
        }
        for _ in 0..removals {
            self.component_type(input)?;
        }
        let used = start.len().saturating_sub(input.len());
        Ok(Stack {
            item,
            count,
            values,
            removals,
            entries: start.get(..used).ok_or(self.bad())?,
        })
    }

    fn int(self, ints: &Ints<'_>, input: &mut &[u8]) -> Result<i32, ShapeError> {
        match ints.form {
            IntRead::VarInt => self.var_int(input),
            IntRead::Fixed => self.fixed(input).map(i32::from_be_bytes),
        }
    }
}

#[derive(Clone, Copy)]
struct Stack<'a> {
    item: ResourceLocation<'a>,
    count: i32,
    values: usize,
    removals: usize,
    entries: &'a [u8],
}

#[derive(Clone, Copy)]
enum IntRead {
    VarInt,
    Fixed,
}

#[derive(Clone, Copy)]
struct Ints<'a> {
    form: IntRead,
    count: usize,
    bytes: &'a [u8],
}

#[derive(Clone, Copy)]
enum At<'a> {
    Node { node: NodeId, bytes: &'a [u8] },
    IntArray(Ints<'a>),
    IntList(Ints<'a>),
    Stack(Stack<'a>),
    Components(Stack<'a>),
    Slot { slot: i32, item: Stack<'a> },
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

impl<L: NameIds + IdNames> Serialize for Value<'_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.at {
            At::Node { node, bytes } => self.node(node, bytes, serializer),
            At::IntArray(ints) => {
                if serializer.is_human_readable() {
                    return self.int_list(&ints, serializer);
                }
                serializer.serialize_newtype_variant(
                    NBT_ARRAY_TAG,
                    0,
                    NBT_INT_ARRAY_TAG,
                    &self.at(At::IntList(ints)),
                )
            }
            At::IntList(ints) => self.int_list(&ints, serializer),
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

impl<'a, L: NameIds + IdNames> Value<'a, L> {
    fn at(&self, at: At<'a>) -> Self {
        Self {
            walk: self.walk,
            at,
        }
    }

    fn next(&self, node: NodeId, input: &mut &'a [u8]) -> Result<Self, ShapeError> {
        let bytes = self.walk.split(node, input)?;
        Ok(self.at(At::Node { node, bytes }))
    }

    fn rest(&self, node: NodeId, bytes: &'a [u8]) -> Self {
        self.at(At::Node { node, bytes })
    }

    fn node<S: Serializer>(
        &self,
        node: NodeId,
        bytes: &'a [u8],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let mut input = bytes;
        let input = &mut input;
        let shape = walk.shape(node).map_err(S::Error::custom)?;
        match shape {
            Shape::Unit => serializer.serialize_map(Some(0))?.end(),
            Shape::Bool => {
                serializer.serialize_bool(walk.boolean(input).map_err(S::Error::custom)?)
            }
            Shape::Byte(_) => {
                let byte = walk.var_int(input).map_err(S::Error::custom)?;
                let byte = u8::try_from(byte).map_err(|_| S::Error::custom(walk.bad()))?;
                serializer.serialize_i8(byte.cast_signed())
            }
            Shape::Int { min, max, .. } => {
                serializer.serialize_i32(walk.int_in(*min, *max, input).map_err(S::Error::custom)?)
            }
            Shape::FixedInt(_) => serializer.serialize_i32(i32::from_be_bytes(
                walk.fixed(input).map_err(S::Error::custom)?,
            )),
            Shape::Long => serializer.serialize_i64(i64::from_be_bytes(
                walk.fixed(input).map_err(S::Error::custom)?,
            )),
            Shape::Float(range) => {
                serializer.serialize_f32(walk.float_in(*range, input).map_err(S::Error::custom)?)
            }
            Shape::Double => serializer.serialize_f64(f64::from_be_bytes(
                walk.fixed(input).map_err(S::Error::custom)?,
            )),
            Shape::String { .. } => {
                serializer.serialize_str(walk.string(input).map_err(S::Error::custom)?)
            }
            Shape::Name => serializer.collect_str(&walk.location(input).map_err(S::Error::custom)?),
            Shape::TagName => {
                let name = walk.location(input).map_err(S::Error::custom)?;
                serializer.collect_str(&format_args!("{TAG_MARKER}{name}"))
            }
            Shape::Entry(table) => {
                let id = walk.var_int(input).map_err(S::Error::custom)?;
                serializer.collect_str(&walk.name(*table, id).map_err(S::Error::custom)?)
            }
            Shape::Word(words) => {
                let id = walk.var_int(input).map_err(S::Error::custom)?;
                let word = words
                    .iter()
                    .find(|word| word.id == id)
                    .ok_or_else(|| S::Error::custom(walk.bad()))?;
                serializer.serialize_str(word.name)
            }
            Shape::Text if serializer.is_human_readable() => {
                let text = <Text>::deserialize(TextTape::binary(bytes))
                    .map_err(|_| S::Error::custom(walk.bad()))?;
                text.serialize(serializer)
            }
            Shape::Text => match listed_tape(bytes, walk.names) {
                Some(text) => text.serialize(serializer),
                None => TextTape::binary(bytes).serialize(serializer),
            },
            Shape::Nbt(NbtForm::Network | NbtForm::Compound) => {
                NetworkNbt(bytes).serialize(serializer)
            }
            Shape::Nbt(NbtForm::Snbt) => {
                let tag = nbt(bytes).map_err(S::Error::custom)?;
                serializer.serialize_str(&mcrs_minecraft_snbt::write(&tag))
            }
            Shape::Position => self
                .at(At::IntArray(Ints {
                    form: IntRead::VarInt,
                    count: 3,
                    bytes,
                }))
                .serialize(serializer),
            Shape::Optional(item) => {
                if !walk.boolean(input).map_err(S::Error::custom)? {
                    return Err(S::Error::custom(NO_SAVED_FORM));
                }
                self.rest(*item, input).serialize(serializer)
            }
            Shape::SavedNbt(item) => self.rest(*item, bytes).serialize(serializer),
            Shape::Bounds(number) => {
                let min = walk.bound(*number, input).map_err(S::Error::custom)?;
                let max = walk.bound(*number, input).map_err(S::Error::custom)?;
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
            _ => self.compound(shape, input, serializer),
        }
    }

    fn compound<S: Serializer>(
        &self,
        shape: &'a Shape,
        input: &mut &'a [u8],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        match shape {
            Shape::List { item, single, .. } => {
                let count = walk.count(input).map_err(S::Error::custom)?;
                if *single == Single::Bare && count == 1 {
                    return self.rest(*item, input).serialize(serializer);
                }
                self.items(*item, count, input, serializer)
            }
            Shape::Set { item } | Shape::Multimap { item, .. } => {
                let count = walk.count(input).map_err(S::Error::custom)?;
                self.items(*item, count, input, serializer)
            }
            Shape::Repeat { item, count, saved } => {
                let count = usize::try_from(*count).map_err(|_| S::Error::custom(walk.bad()))?;
                match saved {
                    ArrayForm::List => self.items(*item, count, input, serializer),
                    ArrayForm::IntArray => {
                        let form = match walk.shape(*item).map_err(S::Error::custom)? {
                            Shape::Int { .. } => IntRead::VarInt,
                            Shape::FixedInt(_) => IntRead::Fixed,
                            _ => return Err(S::Error::custom(walk.bad())),
                        };
                        self.at(At::IntArray(Ints {
                            form,
                            count,
                            bytes: input,
                        }))
                        .serialize(serializer)
                    }
                }
            }
            Shape::Record { fields, .. } => {
                let mut map = serializer.serialize_map(None)?;
                self.fields(&mut map, fields, input)?;
                map.end()
            }
            Shape::Map { key, value } => {
                let count = walk.count(input).map_err(S::Error::custom)?;
                let mut map = serializer.serialize_map(Some(count))?;
                for _ in 0..count {
                    let key = self.next(*key, input).map_err(S::Error::custom)?;
                    let value = self.next(*value, input).map_err(S::Error::custom)?;
                    map.serialize_entry(&key, &value)?;
                }
                map.end()
            }
            Shape::KeyedMap { roots, .. } => self.keyed_map(*roots, input, serializer),
            Shape::EntryOrInline {
                registry,
                inline,
                saved,
            } => match (
                walk.var_int(input).map_err(S::Error::custom)?,
                inline,
                saved,
            ) {
                (0, Some(inline), InlineForm::Both) => {
                    self.rest(*inline, input).serialize(serializer)
                }
                (0, _, _) => Err(S::Error::custom(NO_SAVED_FORM)),
                (id, _, _) => {
                    let name = walk
                        .name(*registry, id.saturating_sub(1))
                        .map_err(S::Error::custom)?;
                    serializer.collect_str(&name)
                }
            },
            Shape::EntrySet(table) => self.entry_set(*table, input, serializer),
            Shape::Choice { tag, cases, .. } => self.choice(*tag, cases, input, serializer),
            Shape::Stack => {
                let stack = walk.stack(input).map_err(S::Error::custom)?;
                self.stack(&stack, serializer)
            }
            Shape::Slots { .. } => self.slots(input, serializer),
            Shape::TypedNbt(table) => {
                let id = walk.var_int(input).map_err(S::Error::custom)?;
                let name = walk.name(*table, id).map_err(S::Error::custom)?;
                let Ok(Tag::Compound(compound)) = nbt(input) else {
                    return Err(S::Error::custom(walk.bad()));
                };
                let mut map = serializer.serialize_map(None)?;
                for (key, value) in compound {
                    map.serialize_entry(&key, &value)?;
                }
                map.serialize_entry(ID, &Named::plain(name))?;
                map.end()
            }
            _ => Err(S::Error::custom(NO_SAVED_FORM)),
        }
    }

    fn fields<M: SerializeMap>(
        &self,
        map: &mut M,
        fields: &[Field],
        record: &'a [u8],
    ) -> Result<(), M::Error> {
        let walk = self.walk;
        let mut rest = record;
        for (index, field) in fields.iter().enumerate() {
            let node = walk.splitter().value_node(field);
            let bytes = walk.split(node, &mut rest).map_err(M::Error::custom)?;
            if !walk
                .omits(fields, index, node, bytes, record)
                .map_err(M::Error::custom)?
            {
                map.serialize_entry(field.name, &self.rest(node, bytes))?;
            }
        }
        Ok(())
    }

    fn items<S: Serializer>(
        &self,
        item: NodeId,
        count: usize,
        bytes: &'a [u8],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let mut rest = bytes;
        let mut list = serializer.serialize_seq(Some(count))?;
        for _ in 0..count {
            let item = self.next(item, &mut rest).map_err(S::Error::custom)?;
            list.serialize_element(&item)?;
        }
        list.end()
    }

    fn int_list<S: Serializer>(&self, ints: &Ints<'a>, serializer: S) -> Result<S::Ok, S::Error> {
        let mut rest = ints.bytes;
        let mut list = serializer.serialize_seq(Some(ints.count))?;
        for _ in 0..ints.count {
            list.serialize_element(&self.walk.int(ints, &mut rest).map_err(S::Error::custom)?)?;
        }
        list.end()
    }

    fn keyed_map<S: Serializer>(
        &self,
        roots: Roots,
        input: &mut &'a [u8],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let count = walk.count(input).map_err(S::Error::custom)?;
        let mut map = serializer.serialize_map(Some(count))?;
        for _ in 0..count {
            match roots {
                Roots::Component => {
                    let kind = walk.component_type(input).map_err(S::Error::custom)?;
                    let root = walk.component_root(kind).map_err(S::Error::custom)?;
                    let value = self.next(root, input).map_err(S::Error::custom)?;
                    map.serialize_entry(kind.as_static_str(), &value)?;
                }
                Roots::Predicate => {
                    let predicate = walk.boolean(input).map_err(S::Error::custom)?;
                    let raw = walk.var_int(input).map_err(S::Error::custom)?;
                    let id = usize::try_from(raw).map_err(|_| S::Error::custom(walk.bad()))?;
                    let key = if predicate {
                        DataComponentPredicateType::ALL
                            .get(id)
                            .map(|kind| kind.as_static_str())
                    } else {
                        DataComponentType::ALL
                            .get(id)
                            .map(|kind| kind.as_static_str())
                    };
                    let key = key.ok_or_else(|| S::Error::custom(walk.bad()))?;
                    if predicate {
                        let root = walk.splitter().predicate_root(raw);
                        let value = self.next(root.map_err(S::Error::custom)?, input);
                        map.serialize_entry(key, &value.map_err(S::Error::custom)?)?;
                    } else {
                        let value = walk
                            .splitter()
                            .split_nbt(input)
                            .map_err(S::Error::custom)?
                            .as_bytes();
                        map.serialize_entry(key, &NetworkNbt(value))?;
                    }
                }
                Roots::PredicateOnly => {
                    let raw = walk.var_int(input).map_err(S::Error::custom)?;
                    let key = usize::try_from(raw)
                        .ok()
                        .and_then(|id| DataComponentPredicateType::ALL.get(id))
                        .map(|kind| kind.as_static_str())
                        .ok_or_else(|| S::Error::custom(walk.bad()))?;
                    let root = walk.splitter().predicate_root(raw);
                    let value = self.next(root.map_err(S::Error::custom)?, input);
                    map.serialize_entry(key, &value.map_err(S::Error::custom)?)?;
                }
            }
        }
        map.end()
    }

    fn entry_set<S: Serializer>(
        &self,
        table: NameTable,
        input: &mut &'a [u8],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        match walk.count(input).map_err(S::Error::custom)? {
            0 => {
                let id = walk.var_int(input).map_err(S::Error::custom)?;
                let members = u16::try_from(id)
                    .ok()
                    .and_then(|id| walk.names.tag_members(table, id));
                match members {
                    Some(&[id]) => self.one_entry(table, i32::from(id), serializer),
                    Some(members) => {
                        let ids = members.iter().map(|&id| Ok(i32::from(id)));
                        self.entry_list(table, members.len(), ids, serializer)
                    }
                    None => {
                        let name = walk.tag_name(table, id).map_err(S::Error::custom)?;
                        Named {
                            marker: Some(TAG_MARKER),
                            name,
                        }
                        .serialize(serializer)
                    }
                }
            }
            2 => {
                let id = walk.var_int(input).map_err(S::Error::custom)?;
                self.one_entry(table, id, serializer)
            }
            size => {
                let count = size.saturating_sub(1);
                let ids = (0..count).map(|_| walk.var_int(input));
                self.entry_list(table, count, ids, serializer)
            }
        }
    }

    fn one_entry<S: Serializer>(
        &self,
        table: NameTable,
        id: i32,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.walk.name(table, id).map_err(S::Error::custom)?)
    }

    fn entry_list<S: Serializer>(
        &self,
        table: NameTable,
        count: usize,
        ids: impl Iterator<Item = Result<i32, ShapeError>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let mut list = serializer.serialize_seq(Some(count))?;
        for id in ids {
            let id = id.map_err(S::Error::custom)?;
            let name = self.walk.name(table, id).map_err(S::Error::custom)?;
            list.serialize_element(&Named::plain(name))?;
        }
        list.end()
    }

    fn choice<S: Serializer>(
        &self,
        tag: mcrs_minecraft_item_shape::Tag,
        cases: &[NodeId],
        input: &mut &'a [u8],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let index = match tag {
            mcrs_minecraft_item_shape::Tag::Bool => {
                usize::from(walk.boolean(input).map_err(S::Error::custom)?)
            }
            mcrs_minecraft_item_shape::Tag::Entry { .. }
            | mcrs_minecraft_item_shape::Tag::Word { .. } => {
                walk.count(input).map_err(S::Error::custom)?
            }
        };
        let case = *cases
            .get(index)
            .ok_or_else(|| S::Error::custom(walk.bad()))?;
        let (key, name) = match tag {
            mcrs_minecraft_item_shape::Tag::Bool => {
                return self.rest(case, input).serialize(serializer);
            }
            mcrs_minecraft_item_shape::Tag::Word { key, words } => {
                let word = words
                    .get(index)
                    .ok_or_else(|| S::Error::custom(walk.bad()))?;
                (key, CaseName::Word(word))
            }
            mcrs_minecraft_item_shape::Tag::Entry { key, registry } => {
                let id = i32::try_from(index).map_err(|_| S::Error::custom(walk.bad()))?;
                (
                    key,
                    CaseName::Entry(walk.name(registry, id).map_err(S::Error::custom)?),
                )
            }
        };
        let mut map = serializer.serialize_map(None)?;
        match walk.shape(case).map_err(S::Error::custom)? {
            Shape::Record { fields, .. } => self.fields(&mut map, fields, input)?,
            Shape::Unit => {}
            _ => return Err(S::Error::custom(NO_SAVED_FORM)),
        }
        match name {
            CaseName::Word(word) => map.serialize_entry(key, word)?,
            CaseName::Entry(name) => map.serialize_entry(key, &Named::plain(name))?,
        }
        map.end()
    }

    fn slots<S: Serializer>(&self, input: &mut &'a [u8], serializer: S) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let count = walk.count(input).map_err(S::Error::custom)?;
        let mut list = serializer.serialize_seq(None)?;
        for slot in 0..count {
            if walk.boolean(input).map_err(S::Error::custom)? {
                let slot = i32::try_from(slot).map_err(|_| S::Error::custom(walk.bad()))?;
                let item = walk.stack(input).map_err(S::Error::custom)?;
                list.serialize_element(&self.at(At::Slot { slot, item }))?;
            }
        }
        list.end()
    }

    fn stack<S: Serializer>(&self, stack: &Stack<'a>, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry(ID, &Named::plain(stack.item))?;
        if stack.count != 1 {
            map.serialize_entry(COUNT, &stack.count)?;
        }
        let saved = self
            .walk
            .has_saved_entries(stack)
            .map_err(S::Error::custom)?;
        if saved {
            map.serialize_entry(COMPONENTS, &self.at(At::Components(*stack)))?;
        }
        map.end()
    }

    fn components<S: Serializer>(
        &self,
        stack: &Stack<'a>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let mut rest = stack.entries;
        let mut map = serializer.serialize_map(None)?;
        for _ in 0..stack.values {
            let kind = walk.component_type(&mut rest).map_err(S::Error::custom)?;
            let root = walk.component_root(kind).map_err(S::Error::custom)?;
            let value = self.next(root, &mut rest).map_err(S::Error::custom)?;
            if kind.is_persistent() {
                map.serialize_entry(kind.as_static_str(), &value)?;
            }
        }
        for _ in 0..stack.removals {
            let kind = walk.component_type(&mut rest).map_err(S::Error::custom)?;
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
    marker: Option<char>,
    name: ResourceLocation<'a>,
}

impl<'a> Named<'a> {
    fn plain(name: ResourceLocation<'a>) -> Self {
        Self { marker: None, name }
    }
}

impl Serialize for Named<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.marker {
            Some(marker) => serializer.collect_str(&format_args!("{marker}{}", self.name)),
            None => serializer.collect_str(&self.name),
        }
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

fn nbt(mut bytes: &[u8]) -> Result<Tag, &'static str> {
    Tag::decode(&mut bytes).map_err(|_| NO_SAVED_FORM)
}
