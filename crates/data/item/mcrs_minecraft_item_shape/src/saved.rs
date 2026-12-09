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
use serde::Serialize;
use serde::Serializer;
use serde::ser::Error;
use serde::ser::SerializeMap;
use serde::ser::SerializeSeq;

use crate::name_lookup::NameLookup;
use crate::name_table::NameTable;
use crate::shape::ArrayForm;
use crate::shape::Field;
use crate::shape::FieldDefault;
use crate::shape::Held;
use crate::shape::InlineForm;
use crate::shape::NbtForm;
use crate::shape::NodeId;
use crate::shape::Root;
use crate::shape::Roots;
use crate::shape::Shape;
use crate::shape::Single;
use crate::shape::Tag;
use crate::shape::Write;
use crate::shape_error::ShapeError;
use crate::wire_writer::WireWriter;
use crate::wire_writer::read_var_int;

const ID: &str = "id";
const COUNT: &str = "count";
const COMPONENTS: &str = "components";
const SLOT: &str = "slot";
const ITEM: &str = "item";
const TAG_MARKER: &str = "#";
const REMOVAL_MARKER: &str = "!";
const NO_SAVED_FORM: &str = "the value has no saved form";

pub struct Saved<'a, L> {
    value: Value<'a, L>,
}

impl<'a, L: NameLookup> Saved<'a, L> {
    pub(crate) fn new(
        nodes: &'a [Shape],
        components: &'a [Root],
        component: ComponentType,
        bytes: &'a [u8],
        names: &'a L,
    ) -> Option<Self> {
        let index = usize::from(component.0);
        if !DataComponentType::ALL.get(index)?.is_persistent() {
            return None;
        }
        let node = components.get(index)?.node;
        if matches!(
            nodes.get(usize::from(node.0)),
            None | Some(Shape::SavedNbt(_))
        ) {
            return None;
        }
        let walk = Walk {
            nodes,
            components,
            component,
            names,
        };
        Some(Self {
            value: Value { walk, node, bytes },
        })
    }
}

impl<L: NameLookup> Serialize for Saved<'_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(serializer)
    }
}

struct Walk<'a, L> {
    nodes: &'a [Shape],
    components: &'a [Root],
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
    fn writer(self) -> WireWriter<'a, L> {
        WireWriter::new(self.nodes, self.components, self.component, self.names)
    }

    fn bad(self) -> ShapeError {
        ShapeError::BadShape(self.component)
    }

    fn shape(self, node: NodeId) -> Result<&'a Shape, ShapeError> {
        self.nodes.get(usize::from(node.0)).ok_or(self.bad())
    }

    fn next(self, node: NodeId, input: &mut &'a [u8]) -> Result<Value<'a, L>, ShapeError> {
        let bytes = self.writer().split(node, input)?;
        Ok(Value {
            walk: self,
            node,
            bytes,
        })
    }

    fn rest(self, node: NodeId, input: &'a [u8]) -> Value<'a, L> {
        Value {
            walk: self,
            node,
            bytes: input,
        }
    }

    fn var_int(self, input: &mut &[u8]) -> Result<i32, ShapeError> {
        read_var_int(input, self.bad())
    }

    fn count(self, input: &mut &[u8]) -> Result<usize, ShapeError> {
        usize::try_from(self.var_int(input)?).map_err(|_| self.bad())
    }

    fn boolean(self, input: &mut &[u8]) -> Result<bool, ShapeError> {
        let (byte, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        match byte {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(self.bad()),
        }
    }

    fn fixed<const N: usize>(self, input: &mut &[u8]) -> Result<[u8; N], ShapeError> {
        let (bytes, rest) = input
            .split_first_chunk::<N>()
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        Ok(*bytes)
    }

    fn string(self, input: &mut &'a [u8]) -> Result<&'a str, ShapeError> {
        let length = self.count(input)?;
        let (bytes, rest) = input
            .split_at_checked(length)
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        core::str::from_utf8(bytes).map_err(|_| self.bad())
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

    fn component_type(self, input: &mut &[u8]) -> Result<DataComponentType, ShapeError> {
        let raw = self.var_int(input)?;
        usize::try_from(raw)
            .ok()
            .and_then(|id| DataComponentType::ALL.get(id).copied())
            .ok_or(ShapeError::UnknownComponentType(raw))
    }

    fn component_root(self, kind: DataComponentType) -> Result<NodeId, ShapeError> {
        self.components
            .get(usize::from(kind.id().number()))
            .map(|root| root.node)
            .ok_or(self.bad())
    }

    fn omits(
        self,
        fields: &[Field],
        index: usize,
        value: &Value<'a, L>,
        record: &[u8],
    ) -> Result<bool, ShapeError> {
        let field = fields.get(index).ok_or(self.bad())?;
        if field.held == Held::No {
            return Ok(true);
        }
        let optional = matches!(self.shape(value.node)?, Shape::Optional(_));
        if optional && value.bytes.first() == Some(&0) {
            return Ok(true);
        }
        if field.write == Write::Always {
            return Ok(false);
        }
        let default = match field.default {
            FieldDefault::Absent => return Ok(false),
            FieldDefault::Constant(bytes) => bytes,
            FieldDefault::Field(other) => {
                let range = self
                    .writer()
                    .field_range(fields, usize::from(other), record)?;
                record.get(range).ok_or(self.bad())?
            }
        };
        Ok(value.bytes == default)
    }

    fn fields<M: SerializeMap>(
        self,
        map: &mut M,
        fields: &[Field],
        record: &'a [u8],
    ) -> Result<(), M::Error> {
        let mut rest = record;
        for (index, field) in fields.iter().enumerate() {
            let node = self.writer().defaulted_item(field).unwrap_or(field.shape);
            let value = self.next(node, &mut rest).map_err(M::Error::custom)?;
            if !self
                .omits(fields, index, &value, record)
                .map_err(M::Error::custom)?
            {
                map.serialize_entry(field.name, &value)?;
            }
        }
        Ok(())
    }

    fn has_saved_entries(
        self,
        values: usize,
        removals: usize,
        input: &'a [u8],
    ) -> Result<bool, ShapeError> {
        let mut rest = input;
        for _ in 0..values {
            let kind = self.component_type(&mut rest)?;
            if kind.is_persistent() {
                return Ok(true);
            }
            self.next(self.component_root(kind)?, &mut rest)?;
        }
        for _ in 0..removals {
            if self.component_type(&mut rest)?.is_persistent() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

struct Value<'a, L> {
    walk: Walk<'a, L>,
    node: NodeId,
    bytes: &'a [u8],
}

impl<L: NameLookup> Serialize for Value<'_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let mut input = self.bytes;
        let input = &mut input;
        let shape = walk.shape(self.node).map_err(S::Error::custom)?;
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
            Shape::Int { .. } => {
                serializer.serialize_i32(walk.var_int(input).map_err(S::Error::custom)?)
            }
            Shape::FixedInt(_) => serializer.serialize_i32(i32::from_be_bytes(
                walk.fixed(input).map_err(S::Error::custom)?,
            )),
            Shape::Long => serializer.serialize_i64(i64::from_be_bytes(
                walk.fixed(input).map_err(S::Error::custom)?,
            )),
            Shape::Float(_) => serializer.serialize_f32(f32::from_be_bytes(
                walk.fixed(input).map_err(S::Error::custom)?,
            )),
            Shape::Double => serializer.serialize_f64(f64::from_be_bytes(
                walk.fixed(input).map_err(S::Error::custom)?,
            )),
            Shape::String { .. } => {
                serializer.serialize_str(walk.string(input).map_err(S::Error::custom)?)
            }
            Shape::Name => {
                let text = walk.string(input).map_err(S::Error::custom)?;
                let name =
                    ResourceLocation::read(text).map_err(|_| S::Error::custom(walk.bad()))?;
                serializer.collect_str(&name)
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
            Shape::Text => text(self.bytes)
                .map_err(S::Error::custom)?
                .serialize(serializer),
            Shape::Nbt(NbtForm::Network) => NetworkNbt(self.bytes).serialize(serializer),
            Shape::Nbt(NbtForm::Snbt) => {
                let tag = nbt(self.bytes).map_err(S::Error::custom)?;
                serializer.serialize_str(&mcrs_minecraft_snbt::write(&tag))
            }
            Shape::Position => Ints {
                walk,
                form: IntRead::VarInt,
                count: 3,
                bytes: self.bytes,
            }
            .serialize(serializer),
            Shape::Optional(item) => {
                if !walk.boolean(input).map_err(S::Error::custom)? {
                    return Err(S::Error::custom(NO_SAVED_FORM));
                }
                walk.rest(*item, input).serialize(serializer)
            }
            _ => self.compound(shape, input, serializer),
        }
    }
}

impl<'a, L: NameLookup> Value<'a, L> {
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
                    return walk.rest(*item, input).serialize(serializer);
                }
                Items::new(walk, *item, count, input).serialize(serializer)
            }
            Shape::Set { item } | Shape::Multimap { item, .. } => {
                let count = walk.count(input).map_err(S::Error::custom)?;
                Items::new(walk, *item, count, input).serialize(serializer)
            }
            Shape::Repeat { item, count, saved } => {
                let count = usize::try_from(*count).map_err(|_| S::Error::custom(walk.bad()))?;
                match saved {
                    ArrayForm::List => Items::new(walk, *item, count, input).serialize(serializer),
                    ArrayForm::IntArray => {
                        let form = match walk.shape(*item).map_err(S::Error::custom)? {
                            Shape::Int { .. } => IntRead::VarInt,
                            Shape::FixedInt(_) => IntRead::Fixed,
                            _ => return Err(S::Error::custom(walk.bad())),
                        };
                        Ints {
                            walk,
                            form,
                            count,
                            bytes: input,
                        }
                        .serialize(serializer)
                    }
                }
            }
            Shape::Record { fields, .. } => {
                let mut map = serializer.serialize_map(None)?;
                walk.fields(&mut map, fields, input)?;
                map.end()
            }
            Shape::Map { key, value } => {
                let count = walk.count(input).map_err(S::Error::custom)?;
                let mut map = serializer.serialize_map(Some(count))?;
                for _ in 0..count {
                    let key = walk.next(*key, input).map_err(S::Error::custom)?;
                    let value = walk.next(*value, input).map_err(S::Error::custom)?;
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
                    walk.rest(*inline, input).serialize(serializer)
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
            Shape::Stack => self.stack(input, serializer),
            Shape::Slots { .. } => {
                let count = walk.count(input).map_err(S::Error::custom)?;
                let mut list = serializer.serialize_seq(None)?;
                for slot in 0..count {
                    if walk.boolean(input).map_err(S::Error::custom)? {
                        let slot = i32::try_from(slot).map_err(|_| S::Error::custom(walk.bad()))?;
                        let item = StackValue::split(walk, input).map_err(S::Error::custom)?;
                        list.serialize_element(&SlotEntry { slot, item })?;
                    }
                }
                list.end()
            }
            Shape::TypedNbt(table) => {
                let id = walk.var_int(input).map_err(S::Error::custom)?;
                let name = walk.name(*table, id).map_err(S::Error::custom)?;
                let Ok(NbtTag::Compound(compound)) = nbt(input) else {
                    return Err(S::Error::custom(walk.bad()));
                };
                let mut map = serializer.serialize_map(None)?;
                for (key, value) in &compound.child_tags {
                    map.serialize_entry(key, value)?;
                }
                map.serialize_entry(ID, &Named::plain(name))?;
                map.end()
            }
            _ => Err(S::Error::custom(NO_SAVED_FORM)),
        }
    }
}

impl<'a, L: NameLookup> Value<'a, L> {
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
                    let value = walk.next(root, input).map_err(S::Error::custom)?;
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
                    let value = mcrs_minecraft_nbt::split_wire(input)
                        .map_err(|_| S::Error::custom(walk.bad()))?;
                    map.serialize_entry(key, &NetworkNbt(value))?;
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
                let name = walk.tag_name(table, id).map_err(S::Error::custom)?;
                Named {
                    marker: TAG_MARKER,
                    name,
                }
                .serialize(serializer)
            }
            2 => {
                let id = walk.var_int(input).map_err(S::Error::custom)?;
                serializer.collect_str(&walk.name(table, id).map_err(S::Error::custom)?)
            }
            size => {
                let mut list = serializer.serialize_seq(Some(size.saturating_sub(1)))?;
                for _ in 1..size {
                    let id = walk.var_int(input).map_err(S::Error::custom)?;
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
        cases: &[NodeId],
        input: &mut &'a [u8],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let walk = self.walk;
        let index = match tag {
            Tag::Bool => usize::from(walk.boolean(input).map_err(S::Error::custom)?),
            Tag::Entry { .. } | Tag::Word { .. } => walk.count(input).map_err(S::Error::custom)?,
        };
        let case = *cases
            .get(index)
            .ok_or_else(|| S::Error::custom(walk.bad()))?;
        let (key, name) = match tag {
            Tag::Bool => return walk.rest(case, input).serialize(serializer),
            Tag::Word { key, words } => {
                let word = words
                    .get(index)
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
        match walk.shape(case).map_err(S::Error::custom)? {
            Shape::Record { fields, .. } => walk.fields(&mut map, fields, input)?,
            Shape::Unit => {}
            _ => return Err(S::Error::custom(NO_SAVED_FORM)),
        }
        match name {
            CaseName::Word(word) => map.serialize_entry(key, word)?,
            CaseName::Entry(name) => map.serialize_entry(key, &Named::plain(name))?,
        }
        map.end()
    }

    fn stack<S: Serializer>(&self, input: &mut &'a [u8], serializer: S) -> Result<S::Ok, S::Error> {
        StackValue::split(self.walk, input)
            .map_err(S::Error::custom)?
            .serialize(serializer)
    }
}

enum CaseName<'a> {
    Word(&'static str),
    Entry(ResourceLocation<'a>),
}

struct Items<'a, L> {
    walk: Walk<'a, L>,
    item: NodeId,
    count: usize,
    bytes: &'a [u8],
}

impl<'a, L: NameLookup> Items<'a, L> {
    fn new(walk: Walk<'a, L>, item: NodeId, count: usize, bytes: &'a [u8]) -> Self {
        Self {
            walk,
            item,
            count,
            bytes,
        }
    }
}

impl<L: NameLookup> Serialize for Items<'_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut rest = self.bytes;
        let mut list = serializer.serialize_seq(Some(self.count))?;
        for _ in 0..self.count {
            let item = self
                .walk
                .next(self.item, &mut rest)
                .map_err(S::Error::custom)?;
            list.serialize_element(&item)?;
        }
        list.end()
    }
}

#[derive(Clone, Copy)]
enum IntRead {
    VarInt,
    Fixed,
}

struct Ints<'a, L> {
    walk: Walk<'a, L>,
    form: IntRead,
    count: usize,
    bytes: &'a [u8],
}

impl<L: NameLookup> Ints<'_, L> {
    fn int(&self, input: &mut &[u8]) -> Result<i32, ShapeError> {
        match self.form {
            IntRead::VarInt => self.walk.var_int(input),
            IntRead::Fixed => self.walk.fixed(input).map(i32::from_be_bytes),
        }
    }
}

impl<L: NameLookup> Serialize for Ints<'_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if !serializer.is_human_readable() {
            return serializer.serialize_newtype_variant(
                NBT_ARRAY_TAG,
                0,
                NBT_INT_ARRAY_TAG,
                &IntList(self),
            );
        }
        IntList(self).serialize(serializer)
    }
}

struct IntList<'r, 'a, L>(&'r Ints<'a, L>);

impl<L: NameLookup> Serialize for IntList<'_, '_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut rest = self.0.bytes;
        let mut list = serializer.serialize_seq(Some(self.0.count))?;
        for _ in 0..self.0.count {
            list.serialize_element(&self.0.int(&mut rest).map_err(S::Error::custom)?)?;
        }
        list.end()
    }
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

struct StackValue<'a, L> {
    walk: Walk<'a, L>,
    item: ResourceLocation<'a>,
    count: i32,
    values: usize,
    removals: usize,
    entries: &'a [u8],
}

impl<'a, L: NameLookup> StackValue<'a, L> {
    fn split(walk: Walk<'a, L>, input: &mut &'a [u8]) -> Result<Self, ShapeError> {
        let item = walk.var_int(input)?;
        let item = walk.name(NameTable::Item, item)?;
        let count = walk.var_int(input)?;
        let values = walk.count(input)?;
        let removals = walk.count(input)?;
        let start = *input;
        for _ in 0..values {
            let kind = walk.component_type(input)?;
            walk.next(walk.component_root(kind)?, input)?;
        }
        for _ in 0..removals {
            walk.component_type(input)?;
        }
        let used = start.len().saturating_sub(input.len());
        Ok(Self {
            walk,
            item,
            count,
            values,
            removals,
            entries: start.get(..used).ok_or(walk.bad())?,
        })
    }
}

impl<L: NameLookup> Serialize for StackValue<'_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry(ID, &Named::plain(self.item))?;
        if self.count != 1 {
            map.serialize_entry(COUNT, &self.count)?;
        }
        let saved = self
            .walk
            .has_saved_entries(self.values, self.removals, self.entries)
            .map_err(S::Error::custom)?;
        if saved {
            map.serialize_entry(COMPONENTS, &Components(self))?;
        }
        map.end()
    }
}

struct Components<'r, 'a, L>(&'r StackValue<'a, L>);

impl<L: NameLookup> Serialize for Components<'_, '_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let walk = self.0.walk;
        let mut rest = self.0.entries;
        let mut map = serializer.serialize_map(None)?;
        for _ in 0..self.0.values {
            let kind = walk.component_type(&mut rest).map_err(S::Error::custom)?;
            let root = walk.component_root(kind).map_err(S::Error::custom)?;
            let value = walk.next(root, &mut rest).map_err(S::Error::custom)?;
            if kind.is_persistent() {
                map.serialize_entry(kind.as_static_str(), &value)?;
            }
        }
        for _ in 0..self.0.removals {
            let kind = walk.component_type(&mut rest).map_err(S::Error::custom)?;
            if kind.is_persistent() {
                map.serialize_entry(&Removal(kind.as_static_str()), &EmptyMap)?;
            }
        }
        map.end()
    }
}

struct SlotEntry<'a, L> {
    slot: i32,
    item: StackValue<'a, L>,
}

impl<L: NameLookup> Serialize for SlotEntry<'_, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(2))?;
        map.serialize_entry(SLOT, &self.slot)?;
        map.serialize_entry(ITEM, &self.item)?;
        map.end()
    }
}

fn nbt(mut bytes: &[u8]) -> Result<NbtTag, &'static str> {
    without_nbt_budget(|| NbtTag::decode(&mut bytes)).map_err(|_| NO_SAVED_FORM)
}

fn text(mut bytes: &[u8]) -> Result<Text, &'static str> {
    without_nbt_budget(|| Text::decode(&mut bytes)).map_err(|_| NO_SAVED_FORM)
}
