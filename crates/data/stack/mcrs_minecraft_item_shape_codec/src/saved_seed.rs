use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::ops::Range;

use mcrs_minecraft_data_value::DataKind;
use mcrs_minecraft_data_value::DataValue;
use mcrs_minecraft_data_value::DataValueRef;
use mcrs_minecraft_data_value::ReadError;
use mcrs_minecraft_data_value::free_nbt;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_nbt::{Compound, CompoundRef, Tag};
use mcrs_minecraft_nbt_serde::from_compound;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::{ClickEvent, DialogRef, HoverEvent, ItemHover, Text};
use mcrs_minecraft_wire::Encode;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};

use mcrs_minecraft_item_shape::Bare;
use mcrs_minecraft_item_shape::CharRange;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::FieldDefault;
use mcrs_minecraft_item_shape::Held;
use mcrs_minecraft_item_shape::InlineForm;
use mcrs_minecraft_item_shape::IntForm;
use mcrs_minecraft_item_shape::NameIds;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NbtForm;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Number;
use mcrs_minecraft_item_shape::Read;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::Roots;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::Single;
use mcrs_minecraft_item_shape::TextTape;
use mcrs_minecraft_item_shape::ValueSplit;
use mcrs_minecraft_item_shape::shapes::ENTITY_COMPONENTS_ROOT;
use mcrs_minecraft_item_shape::shapes::SHAPES;

use crate::Dialog;
use crate::dialog::DialogPart;
use crate::interned_names::InternedNames;
use crate::number_seed::NumberSeed;
use crate::page_bound;
use crate::page_bound::count_fits;
use crate::page_bound::string_fits;
use crate::saved::Saved;
use crate::scalar::NumberSource;
use crate::scalar::Scalar;
use crate::stack_key::BoundKey;
use crate::stack_key::ID;
use crate::stack_key::MAX_COUNT;
use crate::stack_key::REMOVAL_MARKER;
use crate::stack_key::SlotKey;
use crate::stack_key::StackKey;
use crate::stack_key::TAG_MARKER;
use crate::wire_writer::{SMALL_NBT, check_network, check_written};
use crate::written::Earlier;
use crate::written::REMOVAL;
use crate::written::SLOT_SIZE;
use crate::written::VALUE;
use crate::written::Written;

pub struct SavedSeed<'a, L> {
    seed: NodeSeed<'a, 'a, L>,
}

impl<'a, L: NameIds> SavedSeed<'a, L> {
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
        let mut seed = Self::of_node(table, root, names, node, output);
        seed.seed.reader.quota = Quota::Checked;
        Some(seed)
    }

    pub(crate) fn of_node(
        table: ShapeTable<'a>,
        root: RootId,
        names: &'a L,
        node: NodeId,
        output: &'a mut Vec<u8>,
    ) -> Self {
        let reader = SavedReader::new(table, root, names);
        Self {
            seed: NodeSeed {
                reader,
                node,
                out: output,
            },
        }
    }
}

impl<L: NameIds> SavedSeed<'_, L> {
    pub fn write<T: Serialize + ?Sized>(mut self, value: &T) -> Result<(), ShapeError> {
        self.seed.reader.entries = EntryMode::Id;
        self.seed.reader.quota = Quota::Skipped;
        let mut recorded = Vec::new();
        TextTape::record(value, &mut recorded)?;
        self.deserialize(TextTape::binary(&recorded))
            .map_err(|_| ShapeError::Malformed)
    }
}

impl<'de, L: NameIds> DeserializeSeed<'de> for SavedSeed<'_, L> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        if !deserializer.is_human_readable() {
            return self.read(deserializer);
        }
        let mut recorded = Vec::new();
        TextTape::capture(deserializer, &mut recorded, |tape| self.read(tape))
    }
}

impl<L: NameIds> SavedSeed<'_, L> {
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

pub(crate) fn check_events<L: NameIds>(
    table: ShapeTable<'_>,
    root: RootId,
    names: &L,
    text: &Text,
) -> Result<(), ShapeError> {
    SavedReader::new(table, root, names).events(text)
}

pub fn check_dialog<'a, L: NameIds>(
    dialog: impl Into<CompoundRef<'a>>,
    names: &L,
) -> Result<(), ShapeError> {
    SavedReader::new(SHAPES, ENTITY_COMPONENTS_ROOT, names).dialog(dialog.into())
}

pub const MAX_NESTED_EVENTS: u8 = 16;

fn fail<E: de::Error>(error: ShapeError) -> E {
    E::custom(error)
}

#[derive(Clone, Copy)]
enum EntryMode {
    Name,
    Id,
}

#[derive(Clone, Copy)]
enum Quota {
    Checked,
    Skipped,
}

struct SavedReader<'t, L> {
    table: ShapeTable<'t>,
    root: RootId,
    names: &'t L,
    entries: EntryMode,
    quota: Quota,
    nested_events: u8,
}

impl<L> Clone for SavedReader<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for SavedReader<'_, L> {}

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
    tag: Option<mcrs_minecraft_item_shape::Tag>,
    chosen: Option<usize>,
}

impl Choosing {
    fn key(self) -> Option<&'static str> {
        match self.tag {
            Some(
                mcrs_minecraft_item_shape::Tag::Word { key, .. }
                | mcrs_minecraft_item_shape::Tag::Entry { key, .. },
            ) => Some(key),
            Some(mcrs_minecraft_item_shape::Tag::Bool) | None => None,
        }
    }

    fn buffers(self) -> bool {
        matches!(self.tag, Some(mcrs_minecraft_item_shape::Tag::Entry { .. }))
            && self.chosen.is_none()
    }
}

const ENTRY_LENGTH: usize = 4;

struct Fields {
    scratch: usize,
    tag: Option<usize>,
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

enum Keyed {
    Component(ComponentType, NodeId),
    Predicate(bool, u16),
    PredicateOnly(u16),
}

impl<'t, L: NameIds> SavedReader<'t, L> {
    fn new(table: ShapeTable<'t>, root: RootId, names: &'t L) -> Self {
        Self {
            table,
            root,
            names,
            entries: EntryMode::Name,
            quota: Quota::Skipped,
            nested_events: 0,
        }
    }

    fn of(self, component: ComponentType) -> Self {
        Self {
            root: RootId::Component(component),
            ..self
        }
    }

    fn nested(self) -> Result<Self, ShapeError> {
        let nested_events = self
            .nested_events
            .checked_add(1)
            .filter(|depth| *depth <= MAX_NESTED_EVENTS)
            .ok_or(ShapeError::TooManyNestedEvents {
                max: MAX_NESTED_EVENTS,
            })?;
        Ok(Self {
            nested_events,
            ..self
        })
    }

    fn bad(self) -> ShapeError {
        ShapeError::bad_shape(self.root)
    }

    fn shape(self, node: NodeId) -> Result<&'t Shape, ShapeError> {
        self.table.node(node).ok_or_else(|| self.bad())
    }

    fn splitter(self) -> ValueSplit<'t> {
        ValueSplit::new(self.table, self.root)
    }

    fn written(self) -> Written<'t> {
        Written::new(self.table, self.root)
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
        self.written().var_int(value, out)
    }

    fn count(self, count: usize, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        self.written().count(count, out)
    }

    fn prefix(self, start: usize, count: usize, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let end = out.len();
        self.count(count, out)?;
        let size = out.len().saturating_sub(end);
        let value = out.get_mut(start..).ok_or_else(|| self.bad())?;
        value.rotate_right(size);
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
            Shape::FixedInt(form) => {
                let int = match form {
                    IntForm::Plain => scalar.int(),
                    IntForm::Colour | IntForm::IntColour => scalar.colour(),
                };
                out.extend(int.ok_or_else(|| self.bad())?.to_be_bytes());
            }
            Shape::Long => out.extend(scalar.long().ok_or_else(|| self.bad())?.to_be_bytes()),
            Shape::Float(range) => {
                let float = scalar.float().ok_or_else(|| self.bad())?;
                if !range.contains(float) {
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
                let int = scalar.int().ok_or_else(|| self.bad())?;
                self.var_int(int, out)?;
                Ok(Some(f64::from(int)))
            }
            Number::Double => {
                let double = scalar.double().ok_or_else(|| self.bad())?;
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
        while let Some(key) =
            map.next_key_seed(StrSeed(|name: &str| Ok(BoundKey::from_name(name))))?
        {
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
            Shape::Name | Shape::TagName => {
                let text = scalar.text().ok_or_else(|| self.bad())?;
                let text = match shape {
                    Shape::TagName => text.strip_prefix(TAG_MARKER).ok_or_else(|| self.bad())?,
                    _ => text,
                };
                let name = self.location(text)?;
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
                tag: mcrs_minecraft_item_shape::Tag::Bool,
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
        if !string_fits(text, max, chars) {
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
        if count_fits(count, min, max) {
            Ok(())
        } else {
            Err(self.bad())
        }
    }

    fn bare(
        self,
        fields: &'t [Field],
        bare: Bare,
        out: &mut Vec<u8>,
    ) -> Result<(usize, NodeId), ShapeError> {
        let node = self.table.bare_node(fields, bare);
        let node = node.ok_or_else(|| self.bad())?;
        let scratch = out.len();
        out.push(0);
        out.push(bare.field());
        out.extend_from_slice(&[0; ENTRY_LENGTH]);
        if matches!(bare, Bare::Element(_)) {
            self.var_int(1, out)?;
        }
        Ok((scratch, node))
    }

    fn filterable_text(
        self,
        node: NodeId,
        fields: &'t [Field],
        bare: Bare,
        value: DataValueRef<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let start = out.len();
        if value.kind() == DataKind::Map {
            let deserializer = value.into_deserializer();
            let visitor = NodeVisitor {
                reader: self,
                node,
                numbers: NumberSource::of(deserializer.is_human_readable()),
                out: &mut *out,
            };
            if deserializer.deserialize_any(visitor).is_ok() {
                return Ok(());
            }
            out.truncate(start);
        }
        let (scratch, text) = self.bare(fields, bare, out)?;
        self.seed(text, out)
            .deserialize(value.into_deserializer())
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
                self.written()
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
                tag: mcrs_minecraft_item_shape::Tag::Bool,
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
            if self.written().contains(item, earlier, out).map_err(fail)? {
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
        let new = out.get(earlier.end..).ok_or_else(|| self.bad())?;
        let mut rest = out.get(earlier).ok_or_else(|| self.bad())?;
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
        let (key_name, value_name) = (field_name(key)?, field_name(bare.field())?);
        let start = out.len();
        let mut keys: usize = 0;
        let mut count: usize = 0;
        while let Some(name) = map.next_key::<String>()? {
            keys = keys.saturating_add(1);
            for value in map.next_value::<Vec<String>>()? {
                let mut element = Compound::new();
                element.insert(key_name, Tag::from(name.clone()));
                element.insert(value_name, Tag::from(value));
                self.seed(item, out)
                    .deserialize(TagDeserializer(element.view()))
                    .map_err(de::Error::custom)?;
                count = count.saturating_add(1);
            }
        }
        self.check_count(keys, 0, max)
            .and_then(|()| self.check_count(count, 0, max))
            .and_then(|()| self.written().group_all(item, key, start, out))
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

    fn tag_index(
        self,
        tag: Option<mcrs_minecraft_item_shape::Tag>,
        name: &str,
    ) -> Result<usize, ShapeError> {
        match tag {
            Some(mcrs_minecraft_item_shape::Tag::Word { words, .. }) => words
                .iter()
                .position(|word| *word == name)
                .ok_or_else(|| self.bad()),
            Some(mcrs_minecraft_item_shape::Tag::Entry { registry, .. }) => {
                usize::try_from(self.entry_id(registry, name)?).map_err(|_| self.bad())
            }
            Some(mcrs_minecraft_item_shape::Tag::Bool) | None => Err(self.bad()),
        }
    }

    fn fields<'de, A: MapAccess<'de>>(
        self,
        cases: Cases<'t>,
        tag: Option<mcrs_minecraft_item_shape::Tag>,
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
                        Read::Lenient => match map.next_value::<Option<DataValue>>()? {
                            Some(value)
                                if value.as_ref().kind() != DataKind::Bool
                                    && self.held(node, &value, out).is_ok() =>
                            {
                                self.seal(header, out).map_err(fail)?;
                            }
                            _ => out.truncate(before),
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
                    let mut rest = Vec::new();
                    let mut next = Some(name);
                    while let Some(name) = next {
                        rest.extend(
                            map.next_value::<Option<DataValue>>()?
                                .map(|value| (name, value)),
                        );
                        next = map.next_key()?;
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
        tag: Option<mcrs_minecraft_item_shape::Tag>,
        rest: Vec<(String, DataValue)>,
        read: &mut Fields,
        out: &mut Vec<u8>,
    ) -> Result<(), E> {
        let tag_key = Choosing { tag, chosen: None }.key();
        let name = rest
            .iter()
            .find(|(name, _)| tag_key == Some(name.as_str()))
            .and_then(|(_, value)| value.as_ref().as_str())
            .ok_or(fail(self.bad()))?;
        read.tag = Some(self.tag_index(tag, &name).map_err(fail)?);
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
                    let result = self.held(node, &value, out);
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

    fn held(self, node: NodeId, value: &DataValue, out: &mut Vec<u8>) -> Result<(), ReadError> {
        SavedSeed {
            seed: self.seed(node, out),
        }
        .deserialize(value.as_ref().into_deserializer())
    }

    fn seal(self, header: usize, out: &mut [u8]) -> Result<(), ShapeError> {
        let start = header.saturating_add(ENTRY_LENGTH);
        let length = out.len().saturating_sub(start);
        let length = u32::try_from(length).map_err(|_| self.bad())?;
        let slot = out.get_mut(header..start).ok_or_else(|| self.bad())?;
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
                if matches!(field.default, FieldDefault::Absent | FieldDefault::Unstated)
                    && matches!(shape, Shape::Optional(_))
                {
                    out.push(1);
                }
                out.extend_from_within(range);
                continue;
            }
            match (field.default, shape) {
                (FieldDefault::Absent | FieldDefault::Unstated, Shape::Optional(_)) => out.push(0),
                (FieldDefault::Absent, _) => return Err(self.bad()),
                (FieldDefault::Unstated, _) => {
                    return Err(ShapeError::NoValue {
                        root: self.root,
                        field: field.name,
                    });
                }
                (FieldDefault::Constant(_) | FieldDefault::Field(_), _) => {
                    self.written().default(case.fields, index, record, out)?;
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
        let case = self.case(cases, 0).ok_or_else(|| self.bad())?;
        let scratch = scratch..out.len();
        self.assemble(case, cases, scratch.clone(), out)?;
        self.written().cut(scratch, out)
    }

    fn choice<'de, A: MapAccess<'de>>(
        self,
        tag: mcrs_minecraft_item_shape::Tag,
        order: Option<&'t [u8]>,
        nodes: &'t [NodeId],
        mut map: A,
        out: &mut Vec<u8>,
    ) -> Result<(), A::Error> {
        let cases = Cases::Choice {
            cases: nodes,
            order: match tag {
                mcrs_minecraft_item_shape::Tag::Bool => order,
                mcrs_minecraft_item_shape::Tag::Word { .. }
                | mcrs_minecraft_item_shape::Tag::Entry { .. } => None,
            },
        };
        let read = self.fields(cases, Some(tag), &mut map, out)?;
        let scratch = read.scratch..out.len();
        let chosen = match tag {
            mcrs_minecraft_item_shape::Tag::Bool => self.bool_case(cases, scratch.clone(), out),
            mcrs_minecraft_item_shape::Tag::Word { .. }
            | mcrs_minecraft_item_shape::Tag::Entry { .. } => {
                self.tagged_case(cases, read.tag, scratch.clone(), out)
            }
        };
        chosen
            .and_then(|()| self.written().cut(scratch, out))
            .map_err(fail)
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
        let index = tag.ok_or_else(|| self.bad())?;
        let case = (0..slots(cases))
            .filter_map(|slot| self.case(cases, slot))
            .find(|case| case.index == index)
            .ok_or_else(|| self.bad())?;
        self.count(index, out)?;
        self.assemble(case, cases, scratch, out)
    }

    fn component_key(self, name: &str) -> Result<(ComponentType, NodeId), ShapeError> {
        let kind = DataComponentType::get(self.location(name)?)
            .filter(|kind| kind.is_persistent())
            .ok_or_else(|| self.bad())?;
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
                let kind = DataComponentType::get(location).ok_or_else(|| self.bad())?;
                Ok(Keyed::Predicate(false, kind.id().number()))
            }
            Roots::PredicateOnly => {
                let kind = DataComponentPredicateType::get(self.location(name)?);
                let kind = kind.ok_or_else(|| self.bad())?;
                Ok(Keyed::PredicateOnly(kind.id().number()))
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
                        map.next_value_seed(NetworkSeed(self.seed(root, out)))?;
                    } else {
                        let FreeTag(tag) = map.next_value()?;
                        self.encode(&tag, out).map_err(fail)?;
                    }
                }
                Keyed::PredicateOnly(id) => {
                    let id = i32::from(id);
                    self.var_int(id, out).map_err(fail)?;
                    let root = self.splitter().predicate_root(id).map_err(fail)?;
                    map.next_value_seed(NetworkSeed(self.seed(root, out)))?;
                }
            }
            count = count.saturating_add(1);
        }
        self.check_count(count, 0, max).map_err(fail)?;
        self.prefix(start, count, out).map_err(fail)
    }

    fn encode(self, tag: &Tag, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let start = out.len();
        tag.encode(&mut *out).map_err(|_| self.bad())?;
        if !self.has_quota() {
            return Ok(());
        }
        check_written(out, start)
    }

    fn has_quota(self) -> bool {
        matches!(self.quota, Quota::Checked) && matches!(self.root, RootId::Component(_))
    }

    fn nbt(self, form: NbtForm, tag: Tag, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        match (form, tag) {
            (NbtForm::Network, tag) => self.encode(&tag, out),
            (NbtForm::Snbt, Tag::String(text)) => {
                let tag = mcrs_minecraft_snbt::parse_tag(&text).map_err(|_| self.bad())?;
                self.encode(&tag, out)
            }
            (NbtForm::Snbt, tag @ Tag::Compound(_)) => self.encode(&tag, out),
            (NbtForm::Snbt, _) => Err(self.bad()),
            (NbtForm::Compound, tag @ Tag::Compound(_)) => self.encode(&tag, out),
            (NbtForm::Compound, Tag::String(text)) => match mcrs_minecraft_snbt::parse_tag(&text) {
                Ok(tag @ Tag::Compound(_)) => self.encode(&tag, out),
                _ => Err(self.bad()),
            },
            (NbtForm::Compound, _) => Err(self.bad()),
        }
    }

    fn typed_nbt(self, table: NameTable, tag: Tag, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let tag = match tag {
            Tag::String(text) => mcrs_minecraft_snbt::parse_tag(&text).map_err(|_| self.bad())?,
            tag => tag,
        };
        let Tag::Compound(mut compound) = tag else {
            return Err(self.bad());
        };
        let id = compound.remove(ID).ok_or_else(|| self.bad())?;
        let Tag::String(id) = id else {
            return Err(self.bad());
        };
        self.var_int(self.entry_id(table, &id)?, out)?;
        self.encode(&Tag::Compound(compound), out)
    }

    fn item(self, text: &str) -> Result<i32, ShapeError> {
        let location = self.location(text)?;
        if location.namespace() == "minecraft" && location.path() == "air" {
            return Err(self.bad());
        }
        self.entry_id(NameTable::Item, text)
    }

    fn hover_stack(self, item: &ItemHover) -> Result<(), ShapeError> {
        self.item(item.id.as_str())?;
        if !(1..=MAX_COUNT).contains(&item.count) {
            return Err(self.bad());
        }
        let mut out = Vec::new();
        self.map_seed(MapRead::Components, &mut out)
            .deserialize(TagDeserializer(item.components.view()))
            .map_err(|_| self.bad())
    }

    fn events(self, text: &Text) -> Result<(), ShapeError> {
        text.try_for_each_style(&mut |style| {
            if let Some(click) = &style.click_event {
                self.click(click)?;
            }
            match &style.hover_event {
                Some(HoverEvent::ShowItem(item)) => self.nested()?.hover_stack(item),
                Some(HoverEvent::ShowEntity { id, .. }) => {
                    self.entry_id(NameTable::EntityType, id.as_str()).map(drop)
                }
                Some(HoverEvent::ShowText { .. }) | None => Ok(()),
            }
        })
    }

    fn click(self, click: &ClickEvent) -> Result<(), ShapeError> {
        match click {
            ClickEvent::ShowDialog { dialog } => self.dialog_ref(dialog),
            _ => Ok(()),
        }
    }

    fn dialog_ref(self, dialog: &DialogRef) -> Result<(), ShapeError> {
        match dialog {
            DialogRef::Reference(id) => self.entry_id(NameTable::Dialog, id.as_str()).map(drop),
            DialogRef::Inline(inline) => self.nested()?.dialog(inline.view()),
        }
    }

    fn dialog(self, inline: CompoundRef<'_>) -> Result<(), ShapeError> {
        let mut dialog: Dialog = from_compound(inline).map_err(|_| self.bad())?;
        dialog.try_for_each_part(&mut |part| match part {
            DialogPart::Text(text) => self.events(text),
            DialogPart::Item(item) => self.hover_stack(item),
            DialogPart::Click(click) => self.click(click),
            DialogPart::Dialog(dialog) => self.dialog_ref(dialog),
            DialogPart::Tag(tag) => {
                let name = self.location(tag.as_str())?;
                self.names
                    .tag_id(NameTable::Dialog, name)
                    .map(drop)
                    .ok_or_else(|| {
                        ShapeError::unknown_tag(self.root, NameTable::Dialog).naming(name)
                    })
            }
        })
    }

    fn item_only(self, text: &str, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let item = self.item(text)?;
        self.written()
            .finish_stack(Some(item), None, out.len(), out)
    }

    fn stack<'de, A: MapAccess<'de>>(self, mut map: A, out: &mut Vec<u8>) -> Result<(), A::Error> {
        let scratch = out.len();
        let mut item = None;
        let mut count = None;
        while let Some(key) =
            map.next_key_seed(StrSeed(|name: &str| Ok(StackKey::from_name(name))))?
        {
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
        self.written()
            .finish_stack(item, count, scratch, out)
            .map_err(fail)
    }

    fn patch_key(self, name: &str) -> Result<(u8, ComponentType, NodeId), ShapeError> {
        let (marker, name) = match name.strip_prefix(REMOVAL_MARKER) {
            Some(name) => (REMOVAL, name),
            None => (VALUE, name),
        };
        let (component, root) = self.component_key(name)?;
        Ok((marker, component, root))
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
            self.written()
                .replace(start, marker, component, out)
                .map_err(fail)?;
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
        self.written().finish_slots(max, scratch, out).map_err(fail)
    }

    fn slot<'de, A: MapAccess<'de>>(self, mut map: A, out: &mut Vec<u8>) -> Result<(), A::Error> {
        let entry = out.len();
        out.extend([0; SLOT_SIZE]);
        let mut slot = None;
        let mut item = false;
        while let Some(key) =
            map.next_key_seed(StrSeed(|name: &str| Ok(SlotKey::from_name(name))))?
        {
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

#[derive(Deserialize)]
#[serde(transparent)]
struct FreeTag(#[serde(deserialize_with = "free_nbt")] Tag);

struct NetworkSeed<'t, 'o, L>(NodeSeed<'t, 'o, L>);

impl<'de, L: NameIds> DeserializeSeed<'de> for NetworkSeed<'_, '_, L> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        let Self(mut seed) = self;
        let NodeSeed { reader, node, .. } = seed;
        if !reader.has_quota() {
            return seed.deserialize(deserializer);
        }
        seed.reader.quota = Quota::Skipped;
        let value = DataValue::deserialize(deserializer)?;
        seed.deserialize(value.as_ref().into_deserializer())
            .map_err(|error: ReadError| de::Error::custom(error))?;
        let names = InternedNames::of::<&str>([], [value.as_ref()]);
        let mut held = Vec::new();
        SavedSeed::of_node(reader.table, reader.root, &names, node, &mut held)
            .deserialize(value.as_ref().into_deserializer())
            .map_err(|error: ReadError| de::Error::custom(error))?;
        let saved = Saved::of_node(reader.table, reader.root, &names, node, &held);
        check_network(reader.root, &saved, &mut Vec::new()).map_err(fail)
    }
}

struct NodeSeed<'t, 'o, L> {
    reader: SavedReader<'t, L>,
    node: NodeId,
    out: &'o mut Vec<u8>,
}

impl<'de, L: NameIds> DeserializeSeed<'de> for NodeSeed<'_, '_, L> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        let Self { reader, node, out } = self;
        let (node, shape) = reader.unwrap(node, out).map_err(fail)?;
        match shape {
            Shape::Text => {
                let text = <Text>::deserialize(deserializer)?;
                if page_bound::has_pages(reader.root) && !page_bound::within_page_bound(&text) {
                    return Err(fail(reader.bad()));
                }
                if let EntryMode::Name = reader.entries {
                    reader.events(&text).map_err(fail)?;
                }
                let start = out.len();
                TextTape::record(&text, out).map_err(|_| fail(reader.bad()))?;
                if !reader.has_quota() || out.len().saturating_sub(start) <= SMALL_NBT {
                    return Ok(());
                }
                check_network(reader.root, &text, out).map_err(fail)
            }
            Shape::Nbt(form) => {
                let tag = free_nbt(deserializer)?;
                reader.nbt(*form, tag, out).map_err(fail)
            }
            Shape::TypedNbt(table) => {
                let tag = free_nbt(deserializer)?;
                reader.typed_nbt(*table, tag, out).map_err(fail)
            }
            Shape::SavedNbt(item) => NetworkSeed(reader.seed(*item, out)).deserialize(deserializer),
            Shape::Bool if deserializer.is_human_readable() => {
                deserializer.deserialize_bool(NodeVisitor {
                    reader,
                    node,
                    numbers: NumberSource::Json,
                    out,
                })
            }
            Shape::Record {
                fields,
                bare: Some(bare),
            } if reader.table.bare_is_compound(fields, *bare) => {
                let value = DataValue::deserialize(deserializer)?;
                reader
                    .filterable_text(node, fields, *bare, value.as_ref(), out)
                    .map_err(fail)
            }
            _ => {
                let numbers = NumberSource::of(deserializer.is_human_readable());
                deserializer.deserialize_any(NodeVisitor {
                    reader,
                    node,
                    numbers,
                    out,
                })
            }
        }
    }
}

struct FieldSeed<'t, 'o, L>(NodeSeed<'t, 'o, L>);

impl<'de, L: NameIds> DeserializeSeed<'de> for FieldSeed<'_, '_, L> {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<bool, D::Error> {
        deserializer.deserialize_option(self)
    }
}

impl<'de, L: NameIds> Visitor<'de> for FieldSeed<'_, '_, L> {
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
    numbers: NumberSource,
    out: &'o mut Vec<u8>,
}

impl<L: NameIds> NodeVisitor<'_, '_, L> {
    fn scalar<E: de::Error>(self, scalar: Scalar<'_>) -> Result<(), E> {
        self.reader
            .scalar(self.node, scalar, self.out)
            .map_err(fail)
    }
}

impl<'de, L: NameIds> Visitor<'de> for NodeVisitor<'_, '_, L> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a saved value of the shape")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<(), E> {
        self.scalar(Scalar::Bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<(), E> {
        let scalar = self.numbers.signed(value);
        self.scalar(scalar)
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<(), E> {
        let scalar = self.numbers.unsigned(value);
        self.scalar(scalar)
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<(), E> {
        let scalar = self.numbers.fractional(value);
        self.scalar(scalar)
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

impl<'de, L: NameIds> DeserializeSeed<'de> for MapSeed<'_, '_, L> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de, L: NameIds> Visitor<'de> for MapSeed<'_, '_, L> {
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
