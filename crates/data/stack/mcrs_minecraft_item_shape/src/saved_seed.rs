use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::ops::Range;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::de;
use serde::de::DeserializeSeed;
use serde::de::IgnoredAny;
use serde::de::MapAccess;
use serde::de::SeqAccess;
use serde::de::Visitor;

use crate::name_lookup::NameLookup;
use crate::name_table::NameTable;
use crate::shape::CharRange;
use crate::shape::Field;
use crate::shape::FieldDefault;
use crate::shape::FloatRange;
use crate::shape::Held;
use crate::shape::InlineForm;
use crate::shape::IntForm;
use crate::shape::NbtForm;
use crate::shape::NodeId;
use crate::shape::Number;
use crate::shape::Read;
use crate::shape::RootId;
use crate::shape::Roots;
use crate::shape::Shape;
use crate::shape::Single;
use crate::shape::Tag;
use crate::shape_error::ShapeError;
use crate::shape_table::ShapeTable;
use crate::tape;
use crate::tape::Capture;
use crate::tape::Replay;
use crate::tape::TapeForm;
use crate::tape::TextTape;
use crate::value_ref::Earlier;
use crate::value_ref::ValueSplit;
use crate::value_ref::read_var_int;

const ID: &str = "id";
const COUNT: &str = "count";
const COMPONENTS: &str = "components";
const SLOT: &str = "slot";
const ITEM: &str = "item";
const TAG_MARKER: char = '#';
const REMOVAL_MARKER: char = '!';
const MAX_COUNT: i32 = 99;
const VALUE: u8 = 0;
const REMOVAL: u8 = 1;
const SLOT_SIZE: usize = 4;
const MIN: &str = "min";
const MAX: &str = "max";

pub struct SavedSeed<'a, L> {
    seed: NodeSeed<'a, 'a, L>,
}

impl<'a, L: NameLookup> SavedSeed<'a, L> {
    #[must_use]
    pub fn new(
        table: ShapeTable<'a>,
        component: ComponentType,
        names: &'a L,
        output: &'a mut Vec<u8>,
    ) -> Option<Self> {
        if !DataComponentType::ALL
            .get(usize::from(component.0))?
            .is_persistent()
        {
            return None;
        }
        Self::at_root(table, RootId::Component(component), names, output)
    }

    #[must_use]
    pub fn at_root(
        table: ShapeTable<'a>,
        root: RootId,
        names: &'a L,
        output: &'a mut Vec<u8>,
    ) -> Option<Self> {
        let node = table.root_node(root)?;
        let node = match table.node(node)? {
            Shape::SavedNbt(item) => *item,
            _ => node,
        };
        Some(Self::of_node(table, root, names, node, output))
    }

    pub(crate) fn of_node(
        table: ShapeTable<'a>,
        root: RootId,
        names: &'a L,
        node: NodeId,
        output: &'a mut Vec<u8>,
    ) -> Self {
        let reader = SavedReader {
            table,
            root,
            names,
            entries: EntryMode::Name,
        };
        Self {
            seed: NodeSeed {
                reader,
                node,
                out: output,
            },
        }
    }
}

impl<L: NameLookup> SavedSeed<'_, L> {
    pub fn write<T: Serialize + ?Sized>(mut self, value: &T) -> Result<(), ShapeError> {
        self.seed.reader.entries = EntryMode::Id;
        let mut recorded = Vec::new();
        tape::record(value, &mut recorded)?;
        self.deserialize(TextTape(&recorded, TapeForm::Binary))
            .map_err(|_| ShapeError::Malformed)
    }
}

impl<'de, L: NameLookup> DeserializeSeed<'de> for SavedSeed<'_, L> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        if !deserializer.is_human_readable() {
            return self.read(deserializer);
        }
        let mut recorded = Vec::new();
        Capture {
            output: &mut recorded,
            then: self,
        }
        .deserialize(deserializer)
    }
}

impl<L: NameLookup> Replay for SavedSeed<'_, L> {
    fn replay<E: de::Error>(self, recorded: &[u8]) -> Result<(), E> {
        self.read(TextTape(recorded, TapeForm::Json))
            .map_err(E::custom)
    }
}

impl<L: NameLookup> SavedSeed<'_, L> {
    fn read<'de, D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        let NodeSeed { reader, node, out } = self.seed;
        let start = out.len();
        let read = reader.seed(node, &mut *out).deserialize(deserializer);
        if read.is_err() {
            out.truncate(start);
        }
        read
    }
}

fn fail<E: de::Error>(error: ShapeError) -> E {
    E::custom(error)
}

#[derive(Clone, Copy)]
enum EntryMode {
    Name,
    Id,
}

struct SavedReader<'t, L> {
    table: ShapeTable<'t>,
    root: RootId,
    names: &'t L,
    entries: EntryMode,
}

impl<L> Clone for SavedReader<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for SavedReader<'_, L> {}

#[derive(Clone, Copy)]
enum Scalar<'s> {
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(&'s str),
}

impl<'s> Scalar<'s> {
    fn boolean(self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(value),
            Self::Int(value) => Some(value != 0),
            Self::Float(value) => Some(value != 0.0),
            Self::Str(_) => None,
        }
    }

    fn int(self) -> Option<i32> {
        match self {
            Self::Int(value) => Some(value as i32),
            Self::Float(value) => Some(value as i32),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    fn long(self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(value),
            Self::Float(value) => Some(value as i64),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    fn float(self) -> Option<f32> {
        match self {
            Self::Int(value) => Some(value as f32),
            Self::Float(value) => Some(value as f32),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    fn double(self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(value as f64),
            Self::Float(value) => Some(value),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    fn text(self) -> Option<&'s str> {
        match self {
            Self::Str(text) => Some(text),
            Self::Bool(_) | Self::Int(_) | Self::Float(_) => None,
        }
    }
}

#[derive(Clone, Copy)]
enum Cases<'t> {
    Record(&'t [Field]),
    Choice {
        cases: &'t [NodeId],
        order: Option<&'t [u8]>,
    },
}

#[derive(Clone, Copy)]
struct Case<'t> {
    index: usize,
    prefix: usize,
    fields: &'t [Field],
}

enum Key {
    Field {
        slot: usize,
        field: usize,
        node: NodeId,
        read: Read,
    },
    Tag,
    Ignored,
    Buffer(String),
}

#[derive(Clone, Copy)]
struct Choosing {
    tag: Option<Tag>,
    chosen: Option<usize>,
}

impl Choosing {
    fn key(self) -> Option<&'static str> {
        match self.tag {
            Some(Tag::Word { key, .. } | Tag::Entry { key, .. }) => Some(key),
            Some(Tag::Bool) | None => None,
        }
    }

    fn buffers(self) -> bool {
        matches!(self.tag, Some(Tag::Entry { .. })) && self.chosen.is_none()
    }
}

const ENTRY_LENGTH: usize = 4;

struct Fields {
    scratch: usize,
    tag: Option<usize>,
}

#[derive(Clone, Copy)]
struct PatchEntry {
    marker: u8,
    component: ComponentType,
    start: usize,
    end: usize,
}

#[derive(Clone, Copy)]
enum StackKey {
    Id,
    Count,
    Components,
    Other,
}

#[derive(Clone, Copy)]
enum BoundKey {
    Min,
    Max,
    Other,
}

#[derive(Clone, Copy)]
enum SlotKey {
    Slot,
    Item,
    Other,
}

enum Keyed {
    Component(ComponentType, NodeId),
    Predicate(bool, u16),
}

impl<'t, L: NameLookup> SavedReader<'t, L> {
    fn of(self, component: ComponentType) -> Self {
        Self {
            root: RootId::Component(component),
            ..self
        }
    }

    fn bad(self) -> ShapeError {
        ShapeError::bad_shape(self.root)
    }

    fn shape(self, node: NodeId) -> Result<&'t Shape, ShapeError> {
        self.table.node(node).ok_or(self.bad())
    }

    fn splitter(self) -> ValueSplit<'t> {
        ValueSplit::new(self.table, self.root)
    }

    fn seed<'o>(self, node: NodeId, out: &'o mut Vec<u8>) -> NodeSeed<'t, 'o, L> {
        NodeSeed {
            reader: self,
            node,
            out,
        }
    }

    fn map_seed<'o>(self, read: MapRead, out: &'o mut Vec<u8>) -> MapSeed<'t, 'o, L> {
        MapSeed {
            reader: self,
            read,
            out,
        }
    }

    fn var_int(self, value: i32, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        VarInt(value).encode(&mut *out).map_err(|_| self.bad())
    }

    fn count(self, count: usize, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        self.var_int(i32::try_from(count).map_err(|_| self.bad())?, out)
    }

    fn prefix(self, start: usize, count: usize, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let end = out.len();
        self.count(count, out)?;
        let size = out.len().saturating_sub(end);
        out.get_mut(start..).ok_or(self.bad())?.rotate_right(size);
        Ok(())
    }

    fn cut(self, range: Range<usize>, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let removed = range.len();
        out.get_mut(range.start..)
            .filter(|tail| tail.len() >= removed)
            .ok_or(self.bad())?
            .rotate_left(removed);
        out.truncate(out.len().saturating_sub(removed));
        Ok(())
    }

    fn unwrap(self, node: NodeId, out: &mut Vec<u8>) -> Result<(NodeId, &'t Shape), ShapeError> {
        let mut node = node;
        for _ in 0..=self.table.node_count() {
            match self.shape(node)? {
                Shape::Optional(item) => {
                    out.push(1);
                    node = *item;
                }
                shape => return Ok((node, shape)),
            }
        }
        Err(self.bad())
    }

    fn peel(self, node: NodeId) -> Result<(usize, &'t Shape), ShapeError> {
        let mut node = node;
        for prefix in 0..=self.table.node_count() {
            match self.shape(node)? {
                Shape::Optional(item) => node = *item,
                shape => return Ok((prefix, shape)),
            }
        }
        Err(self.bad())
    }

    fn value_node(self, field: &Field) -> NodeId {
        match self.table.node(field.shape) {
            Some(Shape::Optional(item)) => *item,
            _ => field.shape,
        }
    }

    fn location(self, text: &str) -> Result<ResourceLocation<'_>, ShapeError> {
        ResourceLocation::read(text).map_err(|_| self.bad())
    }

    fn entry_id(self, table: NameTable, text: &str) -> Result<i32, ShapeError> {
        let name = self.location(text)?;
        self.names
            .id(table, name)
            .map(i32::from)
            .ok_or_else(|| ShapeError::unknown_entry(self.root, table).naming(name))
    }

    fn scalar(self, node: NodeId, scalar: Scalar<'_>, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let (_, shape) = self.unwrap(node, out)?;
        match shape {
            Shape::Bool => out.push(u8::from(scalar.boolean().ok_or_else(|| self.bad())?)),
            Shape::Byte(_) => {
                let byte = scalar.int().ok_or_else(|| self.bad())? as u8;
                self.var_int(i32::from(byte), out)?;
            }
            Shape::Int { min, max, .. } => {
                let int = scalar.int().ok_or_else(|| self.bad())?;
                if !(*min..=*max).contains(&int) {
                    return Err(self.bad());
                }
                self.var_int(int, out)?;
            }
            Shape::FixedInt(_) => out.extend(scalar.int().ok_or_else(|| self.bad())?.to_be_bytes()),
            Shape::Long => out.extend(scalar.long().ok_or_else(|| self.bad())?.to_be_bytes()),
            Shape::Float(range) => {
                let float = scalar.float().ok_or_else(|| self.bad())?;
                if !in_range(*range, float) {
                    return Err(self.bad());
                }
                out.extend(float.to_be_bytes());
            }
            Shape::Double => out.extend(scalar.double().ok_or_else(|| self.bad())?.to_be_bytes()),
            Shape::Bounds(number) => self.bounds(*number, Some(scalar), Some(scalar), out)?,
            Shape::String { max, chars } => {
                self.string(scalar.text().ok_or_else(|| self.bad())?, *max, *chars, out)?;
            }
            _ => return self.named(shape, scalar, out),
        }
        Ok(())
    }

    fn bounds(
        self,
        number: Number,
        min: Option<Scalar<'_>>,
        max: Option<Scalar<'_>>,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let min = self.bound(number, min, out)?;
        let max = self.bound(number, max, out)?;
        match (min, max) {
            (Some(min), Some(max)) if min > max => Err(self.bad()),
            _ => Ok(()),
        }
    }

    fn bound(
        self,
        number: Number,
        scalar: Option<Scalar<'_>>,
        out: &mut Vec<u8>,
    ) -> Result<Option<f64>, ShapeError> {
        let Some(scalar) = scalar else {
            out.push(0);
            return Ok(None);
        };
        out.push(1);
        match number {
            Number::Int => {
                let int = scalar.int().ok_or(self.bad())?;
                self.var_int(int, out)?;
                Ok(Some(f64::from(int)))
            }
            Number::Double => {
                let double = scalar.double().ok_or(self.bad())?;
                out.extend(double.to_be_bytes());
                Ok(Some(double))
            }
        }
    }

    fn bounds_map<'de, A: MapAccess<'de>>(
        self,
        number: Number,
        mut map: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let mut min = None;
        let mut max = None;
        while let Some(key) = map.next_key_seed(StrSeed(|name: &str| Ok(bound_key(name))))? {
            match key {
                BoundKey::Min => min = Some(map.next_value_seed(NumberSeed)?),
                BoundKey::Max => max = Some(map.next_value_seed(NumberSeed)?),
                BoundKey::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        self.bounds(number, min, max, out).map_err(fail)
    }

    fn named(
        self,
        shape: &'t Shape,
        scalar: Scalar<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        match shape {
            Shape::Name => {
                let name = self.location(scalar.text().ok_or_else(|| self.bad())?)?;
                self.count(name.len(), out)?;
                out.extend(name.namespace().as_bytes());
                out.push(b':');
                out.extend(name.path().as_bytes());
                Ok(())
            }
            Shape::Entry(table) => {
                let id = match (self.entries, scalar) {
                    (EntryMode::Name, scalar) => {
                        self.entry_id(*table, scalar.text().ok_or_else(|| self.bad())?)?
                    }
                    (EntryMode::Id, Scalar::Int(number)) => {
                        i32::from(u16::try_from(number).map_err(|_| self.bad())?)
                    }
                    (EntryMode::Id, _) => return Err(self.bad()),
                };
                self.var_int(id, out)
            }
            Shape::Word(words) => {
                let text = scalar.text().ok_or_else(|| self.bad())?;
                let word = words
                    .iter()
                    .find(|word| word.name == text)
                    .ok_or_else(|| self.bad())?;
                self.var_int(word.id, out)
            }
            Shape::EntryOrInline { registry, .. } => {
                let id = self.entry_id(*registry, scalar.text().ok_or_else(|| self.bad())?)?;
                self.var_int(id.saturating_add(1), out)
            }
            Shape::EntrySet(table) => {
                self.entry_set(*table, scalar.text().ok_or_else(|| self.bad())?, out)
            }
            Shape::List {
                item,
                min,
                max,
                single: Single::Bare,
            } => {
                self.check_count(1, *min, *max)?;
                self.var_int(1, out)?;
                self.scalar(*item, scalar, out)
            }
            Shape::Record {
                fields,
                bare: Some(bare),
            } => {
                let (scratch, node) = self.bare(fields, *bare, out)?;
                self.scalar(node, scalar, out)?;
                self.seal(scratch.saturating_add(2), out)?;
                self.finish_record(fields, scratch, out)
            }
            Shape::Choice {
                tag: Tag::Bool,
                order,
                cases,
            } => self.scalar_choice(*order, cases, scalar, out),
            Shape::Stack => self.item_only(scalar.text().ok_or_else(|| self.bad())?, out),
            _ => Err(self.bad()),
        }
    }

    fn string(
        self,
        text: &str,
        max: u32,
        chars: Option<CharRange>,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let length = text.encode_utf16().count();
        if !u32::try_from(length).is_ok_and(|length| length <= max) {
            return Err(self.bad());
        }
        if let Some(range) = chars
            && text
                .encode_utf16()
                .any(|unit| !(range.first..=range.last).contains(&u32::from(unit)))
        {
            return Err(self.bad());
        }
        self.count(text.len(), out)?;
        out.extend(text.as_bytes());
        Ok(())
    }

    fn entry_set(self, table: NameTable, text: &str, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let Some(tag) = text.strip_prefix(TAG_MARKER) else {
            self.var_int(2, out)?;
            return self.var_int(self.entry_id(table, text)?, out);
        };
        let name = self.location(tag)?;
        let id = self
            .names
            .tag_id(table, name)
            .ok_or_else(|| ShapeError::unknown_tag(self.root, table).naming(name))?;
        self.var_int(0, out)?;
        self.var_int(i32::from(id), out)
    }

    fn check_count(self, count: usize, min: u32, max: u32) -> Result<(), ShapeError> {
        let count = u32::try_from(count).map_err(|_| self.bad())?;
        if (min..=max).contains(&count) {
            Ok(())
        } else {
            Err(self.bad())
        }
    }

    fn bare(
        self,
        fields: &'t [Field],
        bare: u8,
        out: &mut Vec<u8>,
    ) -> Result<(usize, NodeId), ShapeError> {
        let field = fields.get(usize::from(bare)).ok_or(self.bad())?;
        let scratch = out.len();
        out.push(0);
        out.push(bare);
        out.extend_from_slice(&[0; ENTRY_LENGTH]);
        Ok((scratch, self.value_node(field)))
    }

    fn bare_text(self, fields: &[Field], bare: u8) -> bool {
        fields
            .get(usize::from(bare))
            .is_some_and(|field| matches!(self.peel(self.value_node(field)), Ok((_, Shape::Text))))
    }

    fn filterable_text(
        self,
        node: NodeId,
        fields: &'t [Field],
        bare: u8,
        tag: &NbtTag,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let start = out.len();
        if let NbtTag::Compound(_) = tag {
            let visitor = NodeVisitor {
                reader: self,
                node,
                out: &mut *out,
            };
            if TagDeserializer(tag).deserialize_any(visitor).is_ok() {
                return Ok(());
            }
            out.truncate(start);
        }
        let (scratch, text) = self.bare(fields, bare, out)?;
        self.seed(text, out)
            .deserialize(TagDeserializer(tag))
            .map_err(|_| self.bad())?;
        self.seal(scratch.saturating_add(2), out)?;
        self.finish_record(fields, scratch, out)
    }

    fn scalar_choice(
        self,
        order: Option<&'t [u8]>,
        cases: &'t [NodeId],
        scalar: Scalar<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let choice = Cases::Choice { cases, order };
        for slot in 0..slots(choice) {
            let Some(index) = case_index(choice, slot) else {
                continue;
            };
            let Some(case) = cases.get(index) else {
                continue;
            };
            let start = out.len();
            out.push(u8::try_from(index).map_err(|_| self.bad())?);
            if self.scalar(*case, scalar, out).is_ok() {
                return Ok(());
            }
            out.truncate(start);
        }
        Err(self.bad())
    }

    fn seq<'de, A: SeqAccess<'de>>(
        self,
        node: NodeId,
        mut seq: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let (_, shape) = self.unwrap(node, out).map_err(fail)?;
        match shape {
            Shape::List { item, min, max, .. } => {
                let start = out.len();
                let count = self.items(*item, &mut seq, out)?;
                self.check_count(count, *min, *max).map_err(fail)?;
                self.prefix(start, count, out).map_err(fail)
            }
            Shape::Repeat { item, count, .. } => {
                let read = self.items(*item, &mut seq, out)?;
                if u32::try_from(read) == Ok(*count) {
                    Ok(())
                } else {
                    Err(fail(self.bad()))
                }
            }
            Shape::Set { item } => self.set(*item, seq, out),
            Shape::Multimap { item, key, max } => {
                let start = out.len();
                let count = self.items(*item, &mut seq, out)?;
                self.check_count(count, 0, *max).map_err(fail)?;
                self.splitter()
                    .group_all(*item, *key, start, out)
                    .and_then(|()| self.prefix(start, count, out))
                    .map_err(fail)
            }
            Shape::Position => {
                for number in self.numbers::<3, A>(seq)? {
                    let int = number.int().ok_or_else(|| self.bad()).map_err(fail)?;
                    self.var_int(int, out).map_err(fail)?;
                }
                Ok(())
            }
            Shape::FixedInt(IntForm::Colour) => {
                let numbers = self.numbers::<3, A>(seq)?;
                let [Some(red), Some(green), Some(blue)] =
                    numbers.map(|number| number.float().map(channel))
                else {
                    return Err(fail(self.bad()));
                };
                let argb = 0xFF00_0000 | red << 16 | green << 8 | blue;
                out.extend(argb.to_be_bytes());
                Ok(())
            }
            _ => self.seq_other(shape, seq, out),
        }
    }

    fn seq_other<'de, A: SeqAccess<'de>>(
        self,
        shape: &'t Shape,
        mut seq: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        match shape {
            Shape::EntrySet(table) => {
                let start = out.len();
                let mut count: usize = 1;
                while let Some(id) =
                    seq.next_element_seed(StrSeed(|text: &str| self.entry_id(*table, text)))?
                {
                    self.var_int(id, out).map_err(fail)?;
                    count = count.saturating_add(1);
                }
                self.prefix(start, count, out).map_err(fail)
            }
            Shape::EntryOrInline {
                inline: Some(inline),
                saved: InlineForm::Both,
                ..
            } => {
                out.push(0);
                self.seq(*inline, seq, out)
            }
            Shape::Record {
                fields,
                bare: Some(bare),
            } => {
                let (scratch, node) = self.bare(fields, *bare, out).map_err(fail)?;
                self.seq(node, seq, out)?;
                self.seal(scratch.saturating_add(2), out).map_err(fail)?;
                self.finish_record(fields, scratch, out).map_err(fail)
            }
            Shape::Choice {
                tag: Tag::Bool,
                order,
                cases,
            } => {
                let (index, case) = self.list_case(*order, cases).map_err(fail)?;
                out.push(index);
                self.seq(case, seq, out)
            }
            Shape::Slots { max } => self.slots(*max, seq, out),
            _ => Err(fail(self.bad())),
        }
    }

    fn list_case(
        self,
        order: Option<&'t [u8]>,
        cases: &'t [NodeId],
    ) -> Result<(u8, NodeId), ShapeError> {
        let choice = Cases::Choice { cases, order };
        for slot in 0..slots(choice) {
            let Some(index) = case_index(choice, slot) else {
                continue;
            };
            let Some(case) = cases.get(index) else {
                continue;
            };
            let (_, shape) = self.peel(*case)?;
            if matches!(
                shape,
                Shape::List { .. }
                    | Shape::Repeat { .. }
                    | Shape::Set { .. }
                    | Shape::Multimap { .. }
            ) {
                let index = u8::try_from(index).map_err(|_| self.bad())?;
                return Ok((index, *case));
            }
        }
        Err(self.bad())
    }

    fn items<'de, A: SeqAccess<'de>>(
        self,
        item: NodeId,
        seq: &mut A,
        out: &mut Vec<u8>,
    ) -> Result<usize, A::Error> {
        let mut count: usize = 0;
        while seq.next_element_seed(self.seed(item, out))?.is_some() {
            count = count.saturating_add(1);
        }
        Ok(count)
    }

    fn numbers<'de, const N: usize, A: SeqAccess<'de>>(
        self,
        mut seq: A,
    ) -> Result<[Scalar<'static>; N], A::Error> {
        let mut numbers = [Scalar::Int(0); N];
        for number in &mut numbers {
            *number = seq
                .next_element_seed(NumberSeed)?
                .ok_or_else(|| fail(self.bad()))?;
        }
        if seq.next_element::<IgnoredAny>()?.is_some() {
            return Err(fail(self.bad()));
        }
        Ok(numbers)
    }

    fn set<'de, A: SeqAccess<'de>>(
        self,
        item: NodeId,
        mut seq: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let start = out.len();
        let mut kept: i32 = 0;
        loop {
            let element = out.len();
            if seq.next_element_seed(self.seed(item, out))?.is_none() {
                break;
            }
            let earlier = Earlier {
                start,
                end: element,
                count: kept,
            };
            if self.splitter().contains(item, earlier, out).map_err(fail)? {
                out.truncate(element);
            } else {
                kept = kept.saturating_add(1);
            }
        }
        let kept = usize::try_from(kept).map_err(|_| fail(self.bad()))?;
        self.prefix(start, kept, out).map_err(fail)
    }

    fn map<'de, A: MapAccess<'de>>(
        self,
        node: NodeId,
        mut map: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let (_, shape) = self.unwrap(node, out).map_err(fail)?;
        match shape {
            Shape::Unit => {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(())
            }
            Shape::Record { fields, .. } => {
                let read = self.fields(Cases::Record(fields), None, &mut map, out)?;
                self.finish_record(fields, read.scratch, out).map_err(fail)
            }
            Shape::Choice { tag, order, cases } => self.choice(*tag, *order, cases, map, out),
            Shape::Map { key, value } => {
                let start = out.len();
                let mut count: usize = 0;
                let entry_keys = matches!(self.shape(*key), Ok(Shape::Entry(_)));
                loop {
                    let entry = out.len();
                    if map.next_key_seed(self.seed(*key, out))?.is_none() {
                        break;
                    }
                    if entry_keys
                        && self
                            .repeats_key(*key, *value, start..entry, out)
                            .map_err(fail)?
                    {
                        return Err(fail(self.bad()));
                    }
                    map.next_value_seed(self.seed(*value, out))?;
                    count = count.saturating_add(1);
                }
                self.prefix(start, count, out).map_err(fail)
            }
            Shape::KeyedMap { roots, max } => self.keyed_map(*roots, *max, map, out),
            Shape::List {
                item,
                min,
                max,
                single: Single::Bare,
            } => {
                self.check_count(1, *min, *max).map_err(fail)?;
                self.var_int(1, out).map_err(fail)?;
                self.map(*item, map, out)
            }
            Shape::EntryOrInline {
                inline: Some(inline),
                saved: InlineForm::Both,
                ..
            } => {
                out.push(0);
                self.map(*inline, map, out)
            }
            Shape::Stack => self.stack(map, out),
            Shape::Bounds(number) => self.bounds_map(*number, map, out),
            Shape::Multimap { item, key, max } => self.multimap(*item, *key, *max, map, out),
            _ => Err(fail(self.bad())),
        }
    }

    fn repeats_key(
        self,
        key: NodeId,
        value: NodeId,
        earlier: Range<usize>,
        out: &[u8],
    ) -> Result<bool, ShapeError> {
        let new = out.get(earlier.end..).ok_or(self.bad())?;
        let mut rest = out.get(earlier).ok_or(self.bad())?;
        let splitter = self.splitter();
        while !rest.is_empty() {
            if splitter.split(key, &mut rest)? == new {
                return Ok(true);
            }
            splitter.split(value, &mut rest)?;
        }
        Ok(false)
    }

    fn multimap<'de, A: MapAccess<'de>>(
        self,
        item: NodeId,
        key: u8,
        max: u32,
        mut map: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let Shape::Record {
            fields,
            bare: Some(bare),
        } = self.shape(item).map_err(fail)?
        else {
            return Err(fail(self.bad()));
        };
        let field_name = |index: u8| {
            fields
                .get(usize::from(index))
                .map(|field| field.name)
                .ok_or_else(|| fail(self.bad()))
        };
        let (key_name, value_name) = (field_name(key)?, field_name(*bare)?);
        let start = out.len();
        let mut keys: usize = 0;
        let mut count: usize = 0;
        while let Some(name) = map.next_key::<String>()? {
            keys = keys.saturating_add(1);
            for value in map.next_value::<Vec<String>>()? {
                let mut element = NbtCompound::new();
                element.put(key_name, NbtTag::String(name.clone()));
                element.put(value_name, NbtTag::String(value));
                self.seed(item, out)
                    .deserialize(TagDeserializer(&NbtTag::Compound(element)))
                    .map_err(de::Error::custom)?;
                count = count.saturating_add(1);
            }
        }
        self.check_count(keys, 0, max)
            .and_then(|()| self.check_count(count, 0, max))
            .and_then(|()| self.splitter().group_all(item, key, start, out))
            .and_then(|()| self.prefix(start, count, out))
            .map_err(fail)
    }

    fn case(self, cases: Cases<'t>, slot: usize) -> Option<Case<'t>> {
        let nodes = match cases {
            Cases::Record(fields) => {
                return (slot == 0).then_some(Case {
                    index: 0,
                    prefix: 0,
                    fields,
                });
            }
            Cases::Choice { cases, .. } => cases,
        };
        let index = case_index(cases, slot)?;
        let (prefix, shape) = self.peel(*nodes.get(index)?).ok()?;
        let fields = match shape {
            Shape::Record { fields, .. } => *fields,
            Shape::Unit => &[],
            _ => return None,
        };
        Some(Case {
            index,
            prefix,
            fields,
        })
    }

    fn key(self, cases: Cases<'t>, choice: Choosing, name: &str) -> Key {
        if choice.key() == Some(name) {
            return Key::Tag;
        }
        let mut found: Option<(usize, usize, &Field)> = None;
        for slot in 0..slots(cases) {
            let Some(case) = self.case(cases, slot) else {
                continue;
            };
            if choice.chosen.is_some_and(|chosen| chosen != case.index) {
                continue;
            }
            let Some((index, field)) = case
                .fields
                .iter()
                .enumerate()
                .find(|(_, field)| field.name == name)
            else {
                continue;
            };
            match found {
                None if choice.buffers() => found = Some((slot, index, field)),
                None => return self.field_key(slot, index, field),
                Some((_, _, first)) if self.held_node(first) == self.held_node(field) => {}
                Some(_) => return Key::Buffer(name.into()),
            }
        }
        match found {
            Some((slot, index, field)) => self.field_key(slot, index, field),
            None => Key::Ignored,
        }
    }

    fn held_node(self, field: &Field) -> Option<NodeId> {
        (field.held == Held::Yes).then(|| self.value_node(field))
    }

    fn field_key(self, slot: usize, index: usize, field: &Field) -> Key {
        match self.held_node(field) {
            Some(node) => Key::Field {
                slot,
                field: index,
                node,
                read: field.read,
            },
            None => Key::Ignored,
        }
    }

    fn tag_index(self, tag: Option<Tag>, name: &str) -> Result<usize, ShapeError> {
        match tag {
            Some(Tag::Word { words, .. }) => words
                .iter()
                .position(|word| *word == name)
                .ok_or(self.bad()),
            Some(Tag::Entry { registry, .. }) => {
                usize::try_from(self.entry_id(registry, name)?).map_err(|_| self.bad())
            }
            Some(Tag::Bool) | None => Err(self.bad()),
        }
    }

    fn fields<'de, A: MapAccess<'de>>(
        self,
        cases: Cases<'t>,
        tag: Option<Tag>,
        map: &mut A,
        out: &mut Vec<u8>,
    ) -> Result<Fields, A::Error> {
        let mut read = Fields {
            scratch: out.len(),
            tag: None,
        };
        loop {
            let choice = Choosing {
                tag,
                chosen: read.tag,
            };
            let Some(key) =
                map.next_key_seed(StrSeed(|name: &str| Ok(self.key(cases, choice, name))))?
            else {
                break;
            };
            match key {
                Key::Field {
                    slot,
                    field,
                    node,
                    read,
                } => {
                    let slot = u8::try_from(slot).map_err(|_| fail(self.bad()))?;
                    let field = u8::try_from(field).map_err(|_| fail(self.bad()))?;
                    let before = out.len();
                    out.push(slot);
                    out.push(field);
                    let header = out.len();
                    out.extend_from_slice(&[0; ENTRY_LENGTH]);
                    match read {
                        Read::Strict => {
                            if map.next_value_seed(FieldSeed(self.seed(node, out)))? {
                                self.seal(header, out).map_err(fail)?;
                            } else {
                                out.truncate(before);
                            }
                        }
                        Read::Lenient => match map.next_value::<LenientValue>()? {
                            LenientValue::Tag(value)
                                if self
                                    .seed(node, out)
                                    .deserialize(TagDeserializer(&value))
                                    .is_ok() =>
                            {
                                self.seal(header, out).map_err(fail)?;
                            }
                            LenientValue::Absent
                            | LenientValue::NotANumber
                            | LenientValue::Tag(_) => out.truncate(before),
                        },
                    }
                }
                Key::Tag => {
                    let index =
                        map.next_value_seed(StrSeed(|name: &str| self.tag_index(tag, name)))?;
                    read.tag = Some(index);
                }
                Key::Ignored => {
                    map.next_value::<IgnoredAny>()?;
                }
                Key::Buffer(name) => {
                    let mut rest = Vec::from([(name, map.next_value::<NbtTag>()?)]);
                    while let Some(name) = map.next_key::<String>()? {
                        rest.push((name, map.next_value::<NbtTag>()?));
                    }
                    self.buffered(cases, tag, rest, &mut read, out)?;
                    break;
                }
            }
        }
        Ok(read)
    }

    fn buffered<E: de::Error>(
        self,
        cases: Cases<'t>,
        tag: Option<Tag>,
        rest: Vec<(String, NbtTag)>,
        read: &mut Fields,
        out: &mut Vec<u8>,
    ) -> Result<(), E> {
        let tag_key = Choosing { tag, chosen: None }.key();
        let name = rest
            .iter()
            .find_map(|(name, value)| match value {
                NbtTag::String(text) if tag_key == Some(name.as_str()) => Some(text.as_str()),
                _ => None,
            })
            .ok_or(fail(self.bad()))?;
        read.tag = Some(self.tag_index(tag, name).map_err(fail)?);
        let choice = Choosing {
            tag,
            chosen: read.tag,
        };
        for (name, value) in rest {
            match self.key(cases, choice, &name) {
                Key::Field {
                    slot,
                    field,
                    node,
                    read,
                } => {
                    let slot = u8::try_from(slot).map_err(|_| fail(self.bad()))?;
                    let field = u8::try_from(field).map_err(|_| fail(self.bad()))?;
                    let before = out.len();
                    out.push(slot);
                    out.push(field);
                    let header = out.len();
                    out.extend_from_slice(&[0; ENTRY_LENGTH]);
                    let result = self.seed(node, out).deserialize(TagDeserializer(value));
                    match (result, read) {
                        (Ok(()), _) => self.seal(header, out).map_err(fail)?,
                        (Err(_), Read::Lenient) => out.truncate(before),
                        (Err(error), Read::Strict) => return Err(E::custom(error)),
                    }
                }
                Key::Tag | Key::Ignored | Key::Buffer(_) => {}
            }
        }
        Ok(())
    }

    fn seal(self, header: usize, out: &mut [u8]) -> Result<(), ShapeError> {
        let start = header.saturating_add(ENTRY_LENGTH);
        let length = out.len().saturating_sub(start);
        let length = u32::try_from(length).map_err(|_| self.bad())?;
        let slot = out.get_mut(header..start).ok_or(self.bad())?;
        for (target, byte) in slot.iter_mut().zip(length.to_le_bytes()) {
            *target = byte;
        }
        Ok(())
    }

    fn entry(
        self,
        cases: Cases<'t>,
        at: usize,
        out: &[u8],
    ) -> Result<(Field, Range<usize>), ShapeError> {
        let slot = usize::from(*out.get(at).ok_or_else(|| self.bad())?);
        let index = usize::from(*out.get(at.saturating_add(1)).ok_or_else(|| self.bad())?);
        let case = self.case(cases, slot).ok_or_else(|| self.bad())?;
        let field = *case.fields.get(index).ok_or_else(|| self.bad())?;
        let header = at.saturating_add(2);
        let start = header.saturating_add(ENTRY_LENGTH);
        let length = out.get(header..start).ok_or_else(|| self.bad())?;
        let length = u32::from_le_bytes(length.try_into().map_err(|_| self.bad())?);
        let end = start.saturating_add(usize::try_from(length).map_err(|_| self.bad())?);
        out.get(start..end).ok_or_else(|| self.bad())?;
        Ok((field, start..end))
    }

    fn given(
        self,
        cases: Cases<'t>,
        scratch: Range<usize>,
        name: &str,
        out: &[u8],
    ) -> Result<Option<Range<usize>>, ShapeError> {
        let mut found = None;
        let mut at = scratch.start;
        while at < scratch.end {
            let (field, value) = self.entry(cases, at, out)?;
            at = value.end;
            if field.name == name {
                found = Some(value);
            }
        }
        Ok(found)
    }

    fn fits(
        self,
        case: Case<'t>,
        cases: Cases<'t>,
        scratch: Range<usize>,
        out: &[u8],
    ) -> Result<bool, ShapeError> {
        let mut at = scratch.start;
        while at < scratch.end {
            let (field, value) = self.entry(cases, at, out)?;
            at = value.end;
            if !case.fields.iter().any(|known| known.name == field.name) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn assemble(
        self,
        case: Case<'t>,
        cases: Cases<'t>,
        scratch: Range<usize>,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        out.extend(core::iter::repeat_n(1, case.prefix));
        let record = out.len();
        for (index, field) in case.fields.iter().enumerate() {
            let given = match field.held {
                Held::Yes => self.given(cases, scratch.clone(), field.name, out)?,
                Held::No => None,
            };
            let shape = self.shape(field.shape)?;
            if let Some(range) = given {
                if field.default == FieldDefault::Absent && matches!(shape, Shape::Optional(_)) {
                    out.push(1);
                }
                out.extend_from_within(range);
                continue;
            }
            match (field.default, shape) {
                (FieldDefault::Absent, Shape::Optional(_)) => out.push(0),
                (FieldDefault::Absent, _) => return Err(self.bad()),
                (FieldDefault::Constant(_) | FieldDefault::Field(_), _) => {
                    self.splitter().default(case.fields, index, record, out)?;
                }
            }
        }
        Ok(())
    }

    fn finish_record(
        self,
        fields: &'t [Field],
        scratch: usize,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let cases = Cases::Record(fields);
        let case = self.case(cases, 0).ok_or(self.bad())?;
        let scratch = scratch..out.len();
        self.assemble(case, cases, scratch.clone(), out)?;
        self.cut(scratch, out)
    }

    fn choice<'de, A: MapAccess<'de>>(
        self,
        tag: Tag,
        order: Option<&'t [u8]>,
        nodes: &'t [NodeId],
        mut map: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let cases = Cases::Choice {
            cases: nodes,
            order: match tag {
                Tag::Bool => order,
                Tag::Word { .. } | Tag::Entry { .. } => None,
            },
        };
        let read = self.fields(cases, Some(tag), &mut map, out)?;
        let scratch = read.scratch..out.len();
        let chosen = match tag {
            Tag::Bool => self.bool_case(cases, scratch.clone(), out),
            Tag::Word { .. } | Tag::Entry { .. } => {
                self.tagged_case(cases, read.tag, scratch.clone(), out)
            }
        };
        chosen.and_then(|()| self.cut(scratch, out)).map_err(fail)
    }

    fn bool_case(
        self,
        cases: Cases<'t>,
        scratch: Range<usize>,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        for slot in 0..slots(cases) {
            let Some(case) = self.case(cases, slot) else {
                continue;
            };
            if !self.fits(case, cases, scratch.clone(), out)? {
                continue;
            }
            let start = out.len();
            out.push(u8::try_from(case.index).map_err(|_| self.bad())?);
            if self.assemble(case, cases, scratch.clone(), out).is_ok() {
                return Ok(());
            }
            out.truncate(start);
        }
        Err(self.bad())
    }

    fn tagged_case(
        self,
        cases: Cases<'t>,
        tag: Option<usize>,
        scratch: Range<usize>,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let index = tag.ok_or(self.bad())?;
        let case = (0..slots(cases))
            .filter_map(|slot| self.case(cases, slot))
            .find(|case| case.index == index)
            .ok_or(self.bad())?;
        self.count(index, out)?;
        self.assemble(case, cases, scratch, out)
    }

    fn component_key(self, name: &str) -> Result<(ComponentType, NodeId), ShapeError> {
        let kind = DataComponentType::get(self.location(name)?)
            .filter(|kind| kind.is_persistent())
            .ok_or(self.bad())?;
        let component = ComponentType(kind.id().number());
        let root = self
            .table
            .component_root(component)
            .ok_or(ShapeError::UnknownComponentType(i32::from(component.0)))?;
        Ok((component, root))
    }

    fn keyed(self, roots: Roots, name: &str) -> Result<Keyed, ShapeError> {
        match roots {
            Roots::Component => {
                let (component, root) = self.component_key(name)?;
                Ok(Keyed::Component(component, root))
            }
            Roots::Predicate => {
                let location = self.location(name)?;
                if let Some(predicate) = DataComponentPredicateType::get(location) {
                    return Ok(Keyed::Predicate(true, predicate.id().number()));
                }
                let kind = DataComponentType::get(location).ok_or(self.bad())?;
                Ok(Keyed::Predicate(false, kind.id().number()))
            }
        }
    }

    fn keyed_map<'de, A: MapAccess<'de>>(
        self,
        roots: Roots,
        max: u32,
        mut map: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let start = out.len();
        let mut count: usize = 0;
        while let Some(keyed) = map.next_key_seed(StrSeed(|name: &str| self.keyed(roots, name)))? {
            match keyed {
                Keyed::Component(component, root) => {
                    self.var_int(i32::from(component.0), out).map_err(fail)?;
                    map.next_value_seed(self.of(component).seed(root, out))?;
                }
                Keyed::Predicate(predicate, id) => {
                    out.push(u8::from(predicate));
                    let id = i32::from(id);
                    self.var_int(id, out).map_err(fail)?;
                    if predicate {
                        let root = self.splitter().predicate_root(id).map_err(fail)?;
                        map.next_value_seed(self.seed(root, out))?;
                    } else {
                        let tag: NbtTag = map.next_value()?;
                        self.encode(&tag, out).map_err(fail)?;
                    }
                }
            }
            count = count.saturating_add(1);
        }
        self.check_count(count, 0, max).map_err(fail)?;
        self.prefix(start, count, out).map_err(fail)
    }

    fn encode(self, tag: &NbtTag, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        tag.encode(&mut *out).map_err(|_| self.bad())
    }

    fn nbt(self, form: NbtForm, tag: NbtTag, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        match (form, tag) {
            (NbtForm::Network, tag) => self.encode(&tag, out),
            (NbtForm::Snbt, NbtTag::String(text)) => {
                let tag = mcrs_minecraft_snbt::parse_tag(&text).map_err(|_| self.bad())?;
                self.encode(&tag, out)
            }
            (NbtForm::Snbt, tag @ NbtTag::Compound(_)) => self.encode(&tag, out),
            (NbtForm::Snbt, _) => Err(self.bad()),
            (NbtForm::Compound, tag @ NbtTag::Compound(_)) => self.encode(&tag, out),
            (NbtForm::Compound, NbtTag::String(text)) => {
                match mcrs_minecraft_snbt::parse_tag(&text) {
                    Ok(tag @ NbtTag::Compound(_)) => self.encode(&tag, out),
                    _ => Err(self.bad()),
                }
            }
            (NbtForm::Compound, _) => Err(self.bad()),
        }
    }

    fn typed_nbt(self, table: NameTable, tag: NbtTag, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let tag = match tag {
            NbtTag::String(text) => {
                mcrs_minecraft_snbt::parse_tag(&text).map_err(|_| self.bad())?
            }
            tag => tag,
        };
        let NbtTag::Compound(mut compound) = tag else {
            return Err(self.bad());
        };
        let at = compound
            .child_tags
            .iter()
            .position(|(key, _)| key == ID)
            .ok_or(self.bad())?;
        let (_, id) = compound.child_tags.remove(at);
        let NbtTag::String(id) = id else {
            return Err(self.bad());
        };
        self.var_int(self.entry_id(table, &id)?, out)?;
        self.encode(&NbtTag::Compound(compound), out)
    }

    fn item(self, text: &str) -> Result<i32, ShapeError> {
        let location = self.location(text)?;
        if location.namespace() == "minecraft" && location.path() == "air" {
            return Err(self.bad());
        }
        self.entry_id(NameTable::Item, text)
    }

    fn item_only(self, text: &str, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let item = self.item(text)?;
        self.finish_stack(Some(item), None, out.len(), out)
    }

    fn stack<'de, A: MapAccess<'de>>(self, mut map: A, out: &mut Vec<u8>) -> Result<(), A::Error> {
        let scratch = out.len();
        let mut item = None;
        let mut count = None;
        while let Some(key) = map.next_key_seed(StrSeed(|name: &str| Ok(stack_key(name))))? {
            match key {
                StackKey::Id => {
                    item = Some(map.next_value_seed(StrSeed(|text: &str| self.item(text)))?);
                }
                StackKey::Count => count = Some(map.next_value_seed(NumberSeed)?),
                StackKey::Components => {
                    map.next_value_seed(self.map_seed(MapRead::Components, out))?;
                }
                StackKey::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        self.finish_stack(item, count, scratch, out).map_err(fail)
    }

    fn patch_key(self, name: &str) -> Result<(u8, ComponentType, NodeId), ShapeError> {
        let (marker, name) = match name.strip_prefix(REMOVAL_MARKER) {
            Some(name) => (REMOVAL, name),
            None => (VALUE, name),
        };
        let (component, root) = self.component_key(name)?;
        Ok((marker, component, root))
    }

    fn patch_entry(self, at: usize, out: &[u8]) -> Result<PatchEntry, ShapeError> {
        let marker = *out.get(at).ok_or_else(|| self.bad())?;
        let start = at.saturating_add(1);
        let mut rest = out.get(start..).ok_or_else(|| self.bad())?;
        let raw = read_var_int(&mut rest, self.bad())?;
        let component = u16::try_from(raw)
            .map(ComponentType)
            .map_err(|_| self.bad())?;
        if marker == VALUE {
            let root = self
                .table
                .component_root(component)
                .ok_or_else(|| self.bad())?;
            self.of(component).splitter().split(root, &mut rest)?;
        }
        Ok(PatchEntry {
            marker,
            component,
            start,
            end: out.len().saturating_sub(rest.len()),
        })
    }

    fn components<'de, A: MapAccess<'de>>(
        self,
        mut map: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let start = out.len();
        while let Some((marker, component, root)) =
            map.next_key_seed(StrSeed(|name: &str| self.patch_key(name)))?
        {
            self.replace(start, marker, component, out).map_err(fail)?;
            out.push(marker);
            self.var_int(i32::from(component.0), out).map_err(fail)?;
            if marker == VALUE {
                map.next_value_seed(self.of(component).seed(root, out))?;
            } else {
                map.next_value_seed(self.map_seed(MapRead::Removal, out))?;
            }
        }
        Ok(())
    }

    fn replace(
        self,
        start: usize,
        marker: u8,
        component: ComponentType,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let mut at = start;
        while at < out.len() {
            let entry = self.patch_entry(at, out)?;
            if entry.component != component {
                at = entry.end;
                continue;
            }
            if entry.marker == marker {
                return Err(self.bad());
            }
            return self.cut(at..entry.end, out);
        }
        Ok(())
    }

    fn finish_stack(
        self,
        item: Option<i32>,
        count: Option<Scalar<'static>>,
        scratch: usize,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let item = item.ok_or_else(|| self.bad())?;
        let count = match count {
            Some(count) => count.int().ok_or_else(|| self.bad())?,
            None => 1,
        };
        if !(1..=MAX_COUNT).contains(&count) {
            return Err(self.bad());
        }
        let entries = scratch..out.len();
        let mut counts = [0_usize; 2];
        let mut at = entries.start;
        while at < entries.end {
            let entry = self.patch_entry(at, out)?;
            let kind = counts
                .get_mut(usize::from(entry.marker))
                .ok_or_else(|| self.bad())?;
            *kind = kind.saturating_add(1);
            at = entry.end;
        }
        self.var_int(item, out)?;
        self.var_int(count, out)?;
        for kind in counts {
            self.count(kind, out)?;
        }
        for marker in [VALUE, REMOVAL] {
            let mut at = entries.start;
            while at < entries.end {
                let entry = self.patch_entry(at, out)?;
                if entry.marker == marker {
                    out.extend_from_within(entry.start..entry.end);
                }
                at = entry.end;
            }
        }
        self.cut(entries, out)
    }

    fn slots<'de, A: SeqAccess<'de>>(
        self,
        max: u32,
        mut seq: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let scratch = out.len();
        let mut count: usize = 0;
        while seq
            .next_element_seed(self.map_seed(MapRead::Slot, out))?
            .is_some()
        {
            count = count.saturating_add(1);
        }
        self.check_count(count, 0, max).map_err(fail)?;
        self.finish_slots(max, scratch, out).map_err(fail)
    }

    fn slot_entry(self, at: usize, out: &[u8]) -> Result<(i32, Range<usize>), ShapeError> {
        let start = at.saturating_add(SLOT_SIZE);
        let slot = out.get(at..start).ok_or_else(|| self.bad())?;
        let slot = i32::from_be_bytes(slot.try_into().map_err(|_| self.bad())?);
        let mut rest = out.get(start..).ok_or_else(|| self.bad())?;
        let stack = self.splitter().split_stack(&mut rest)?;
        Ok((slot, start..start.saturating_add(stack.len())))
    }

    fn finish_slots(self, max: u32, scratch: usize, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let entries = scratch..out.len();
        let mut kept: usize = 0;
        let mut at = entries.start;
        while at < entries.end {
            let (slot, stack) = self.slot_entry(at, out)?;
            let slot = u32::try_from(slot)
                .ok()
                .filter(|slot| *slot < max)
                .and_then(|slot| usize::try_from(slot).ok())
                .ok_or_else(|| self.bad())?;
            kept = kept.max(slot.saturating_add(1));
            at = stack.end;
        }
        self.count(kept, out)?;
        for slot in 0..kept {
            match self.find_slot(entries.clone(), slot, out)? {
                Some(stack) => {
                    out.push(1);
                    out.extend_from_within(stack);
                }
                None => out.push(0),
            }
        }
        self.cut(entries, out)
    }

    fn find_slot(
        self,
        entries: Range<usize>,
        slot: usize,
        out: &[u8],
    ) -> Result<Option<Range<usize>>, ShapeError> {
        let mut last = None;
        let mut at = entries.start;
        while at < entries.end {
            let (found, stack) = self.slot_entry(at, out)?;
            at = stack.end;
            if usize::try_from(found).is_ok_and(|found| found == slot) {
                last = Some(stack);
            }
        }
        Ok(last)
    }

    fn slot<'de, A: MapAccess<'de>>(self, mut map: A, out: &mut Vec<u8>) -> Result<(), A::Error> {
        let entry = out.len();
        out.extend([0; SLOT_SIZE]);
        let mut slot = None;
        let mut item = false;
        while let Some(key) = map.next_key_seed(StrSeed(|name: &str| Ok(slot_key(name))))? {
            match key {
                SlotKey::Slot => slot = Some(map.next_value_seed(NumberSeed)?),
                SlotKey::Item if !item => {
                    map.next_value_seed(self.map_seed(MapRead::Stack, out))?;
                    item = true;
                }
                SlotKey::Item | SlotKey::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        let slot = slot
            .and_then(Scalar::int)
            .filter(|_| item)
            .ok_or_else(|| fail(self.bad()))?;
        out.get_mut(entry..entry.saturating_add(SLOT_SIZE))
            .ok_or_else(|| fail(self.bad()))?
            .copy_from_slice(&slot.to_be_bytes());
        Ok(())
    }
}

pub(crate) fn in_range(range: FloatRange, value: f32) -> bool {
    match range {
        FloatRange::Any => true,
        FloatRange::Closed { min, max } => {
            value.total_cmp(&min).is_ge() && value.total_cmp(&max).is_le()
        }
        FloatRange::AboveMin { min, max } => {
            value.total_cmp(&min).is_gt() && value.total_cmp(&max).is_le()
        }
    }
}

fn channel(value: f32) -> u32 {
    let scaled = value * 255.0;
    let truncated = scaled as i32;
    let floor = if (truncated as f32) > scaled {
        truncated.saturating_sub(1)
    } else {
        truncated
    };
    (floor & 0xFF).cast_unsigned()
}

fn slots(cases: Cases<'_>) -> usize {
    match cases {
        Cases::Record(_) => 1,
        Cases::Choice {
            order: Some(order), ..
        } => order.len(),
        Cases::Choice { cases, order: None } => cases.len(),
    }
}

fn case_index(cases: Cases<'_>, slot: usize) -> Option<usize> {
    match cases {
        Cases::Record(_) => (slot == 0).then_some(0),
        Cases::Choice {
            order: Some(order), ..
        } => order.get(slot).copied().map(usize::from),
        Cases::Choice { order: None, .. } => Some(slot),
    }
}

fn stack_key(name: &str) -> StackKey {
    match name {
        ID => StackKey::Id,
        COUNT => StackKey::Count,
        COMPONENTS => StackKey::Components,
        _ => StackKey::Other,
    }
}

fn bound_key(name: &str) -> BoundKey {
    match name {
        MIN => BoundKey::Min,
        MAX => BoundKey::Max,
        _ => BoundKey::Other,
    }
}

fn slot_key(name: &str) -> SlotKey {
    match name {
        SLOT => SlotKey::Slot,
        ITEM => SlotKey::Item,
        _ => SlotKey::Other,
    }
}

struct NodeSeed<'t, 'o, L> {
    reader: SavedReader<'t, L>,
    node: NodeId,
    out: &'o mut Vec<u8>,
}

impl<'de, L: NameLookup> DeserializeSeed<'de> for NodeSeed<'_, '_, L> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        let Self { reader, node, out } = self;
        let (node, shape) = reader.unwrap(node, out).map_err(fail)?;
        match shape {
            Shape::Text => {
                let text = <Text>::deserialize(deserializer)?;
                tape::record(&text, out).map_err(|_| fail(reader.bad()))
            }
            Shape::Nbt(form) => {
                let tag = <NbtTag as Deserialize>::deserialize(deserializer)?;
                reader.nbt(*form, tag, out).map_err(fail)
            }
            Shape::TypedNbt(table) => {
                let tag = <NbtTag as Deserialize>::deserialize(deserializer)?;
                reader.typed_nbt(*table, tag, out).map_err(fail)
            }
            Shape::SavedNbt(item) => reader.seed(*item, out).deserialize(deserializer),
            Shape::Bool if deserializer.is_human_readable() => {
                deserializer.deserialize_bool(NodeVisitor { reader, node, out })
            }
            Shape::Record {
                fields,
                bare: Some(bare),
            } if reader.bare_text(fields, *bare) => {
                let tag = <NbtTag as Deserialize>::deserialize(deserializer)?;
                reader
                    .filterable_text(node, fields, *bare, &tag, out)
                    .map_err(fail)
            }
            _ => deserializer.deserialize_any(NodeVisitor { reader, node, out }),
        }
    }
}

struct FieldSeed<'t, 'o, L>(NodeSeed<'t, 'o, L>);

impl<'de, L: NameLookup> DeserializeSeed<'de> for FieldSeed<'_, '_, L> {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<bool, D::Error> {
        deserializer.deserialize_option(self)
    }
}

impl<'de, L: NameLookup> Visitor<'de> for FieldSeed<'_, '_, L> {
    type Value = bool;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a saved value of the shape or null")
    }

    fn visit_none<E: de::Error>(self) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_unit<E: de::Error>(self) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<bool, D::Error> {
        self.0.deserialize(deserializer).map(|()| true)
    }
}

struct NodeVisitor<'t, 'o, L> {
    reader: SavedReader<'t, L>,
    node: NodeId,
    out: &'o mut Vec<u8>,
}

impl<L: NameLookup> NodeVisitor<'_, '_, L> {
    fn scalar<E: de::Error>(self, scalar: Scalar<'_>) -> Result<(), E> {
        self.reader
            .scalar(self.node, scalar, self.out)
            .map_err(fail)
    }
}

impl<'de, L: NameLookup> Visitor<'de> for NodeVisitor<'_, '_, L> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a saved value of the shape")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<(), E> {
        self.scalar(Scalar::Bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<(), E> {
        self.scalar(Scalar::Int(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<(), E> {
        self.scalar(Scalar::Int(value.cast_signed()))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<(), E> {
        self.scalar(Scalar::Float(value))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<(), E> {
        self.scalar(Scalar::Str(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<(), A::Error> {
        self.reader.seq(self.node, seq, self.out)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<(), A::Error> {
        self.reader.map(self.node, map, self.out)
    }
}

#[derive(Clone, Copy)]
enum MapRead {
    Stack,
    Components,
    Removal,
    Slot,
}

struct MapSeed<'t, 'o, L> {
    reader: SavedReader<'t, L>,
    read: MapRead,
    out: &'o mut Vec<u8>,
}

impl<'de, L: NameLookup> DeserializeSeed<'de> for MapSeed<'_, '_, L> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de, L: NameLookup> Visitor<'de> for MapSeed<'_, '_, L> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a map")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        match self.read {
            MapRead::Stack => self.reader.stack(map, self.out),
            MapRead::Components => self.reader.components(map, self.out),
            MapRead::Slot => self.reader.slot(map, self.out),
            MapRead::Removal => {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(())
            }
        }
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<(), E> {
        match self.read {
            MapRead::Stack => self.reader.item_only(text, self.out).map_err(fail),
            MapRead::Components | MapRead::Slot | MapRead::Removal => {
                Err(E::invalid_type(de::Unexpected::Str(text), &self))
            }
        }
    }
}

struct StrSeed<F>(F);

impl<'de, R, F: FnOnce(&str) -> Result<R, ShapeError>> DeserializeSeed<'de> for StrSeed<F> {
    type Value = R;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<R, D::Error> {
        deserializer.deserialize_str(self)
    }
}

impl<R, F: FnOnce(&str) -> Result<R, ShapeError>> Visitor<'_> for StrSeed<F> {
    type Value = R;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a string")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<R, E> {
        (self.0)(value).map_err(fail)
    }
}

struct NumberSeed;

impl<'de> DeserializeSeed<'de> for NumberSeed {
    type Value = Scalar<'static>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl Visitor<'_> for NumberSeed {
    type Value = Scalar<'static>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a number")
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        Ok(Scalar::Int(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        Ok(Scalar::Int(value.cast_signed()))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        Ok(Scalar::Float(value))
    }
}

enum LenientValue {
    Absent,
    NotANumber,
    Tag(NbtTag),
}

impl<'de> Deserialize<'de> for LenientValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(LenientVisitor)
    }
}

struct LenientVisitor;

impl<'de> Visitor<'de> for LenientVisitor {
    type Value = LenientValue;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a saved value")
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(LenientValue::Absent)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(LenientValue::Absent)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
        Ok(LenientValue::NotANumber)
    }

    fn visit_i8<E: de::Error>(self, value: i8) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::Byte(value)))
    }

    fn visit_i16<E: de::Error>(self, value: i16) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::Short(value)))
    }

    fn visit_i32<E: de::Error>(self, value: i32) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::Int(value)))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(
            i32::try_from(value).map_or(NbtTag::Long(value), NbtTag::Int),
        ))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        Ok(
            i64::try_from(value).map_or(LenientValue::NotANumber, |value| {
                LenientValue::Tag(i32::try_from(value).map_or(NbtTag::Long(value), NbtTag::Int))
            }),
        )
    }

    fn visit_f32<E: de::Error>(self, value: f32) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::Float(value)))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::Double(value)))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::String(value.into())))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
        <NbtTag as Deserialize>::deserialize(de::value::SeqAccessDeserializer::new(seq))
            .map(LenientValue::Tag)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        <NbtTag as Deserialize>::deserialize(de::value::MapAccessDeserializer::new(map))
            .map(LenientValue::Tag)
    }

    fn visit_enum<A: de::EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
        <NbtTag as Deserialize>::deserialize(de::value::EnumAccessDeserializer::new(data))
            .map(LenientValue::Tag)
    }
}
