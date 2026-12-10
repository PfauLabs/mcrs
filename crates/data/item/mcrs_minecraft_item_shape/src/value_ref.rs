use alloc::vec::Vec;
use core::ops::Range;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::ErrorKind;
use mcrs_minecraft_wire::VarInt;

use crate::shape::Equality;
use crate::shape::Field;
use crate::shape::FieldDefault;
use crate::shape::NodeId;
use crate::shape::Number;
use crate::shape::Roots;
use crate::shape::Shape;
use crate::shape::Tag;
use crate::shape::Word;
use crate::shape_error::ShapeError;
use crate::shape_table::ShapeTable;
use crate::tape;
use crate::tape::TextTape;

static STACK: Shape = Shape::Stack;

const NBT_END: u8 = 0;
const NBT_BYTE: u8 = 1;
const NBT_SHORT: u8 = 2;
const NBT_INT: u8 = 3;
const NBT_LONG: u8 = 4;
const NBT_FLOAT: u8 = 5;
const NBT_DOUBLE: u8 = 6;
const NBT_BYTE_ARRAY: u8 = 7;
const NBT_STRING: u8 = 8;
const NBT_LIST: u8 = 9;
const NBT_COMPOUND: u8 = 10;
const NBT_INT_ARRAY: u8 = 11;
const NBT_LONG_ARRAY: u8 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Node(NodeId),
    Slot,
    Stack,
    Nbt,
}

#[derive(Clone, Copy, Debug)]
pub struct ValueRef<'a> {
    table: &'a ShapeTable<'a>,
    component: ComponentType,
    place: Place,
    bytes: &'a [u8],
}

impl<'a> ValueRef<'a> {
    #[must_use]
    pub fn new(
        table: &'a ShapeTable<'a>,
        component: ComponentType,
        bytes: &'a [u8],
    ) -> Option<Self> {
        let node = table.component_root(component)?;
        let root = Self {
            table,
            component,
            place: Place::Node(node),
            bytes,
        };
        Some(root.at(root.place, bytes))
    }

    pub fn view(&self) -> Result<ValueView<'a>, ShapeError> {
        let mut input = self.bytes;
        match self.place {
            Place::Node(node) => self.node(node, &mut input),
            Place::Slot => {
                if self.boolean(&mut input)? {
                    Ok(ValueView::Optional(Some(self.at(Place::Stack, input))))
                } else {
                    Ok(ValueView::Optional(None))
                }
            }
            Place::Stack => self.stack(&mut input).map(ValueView::Stack),
            Place::Nbt => Ok(ValueView::Nbt(self.bytes)),
        }
    }

    pub(crate) fn shape(&self) -> Option<&'a Shape> {
        match self.place {
            Place::Node(node) => self.table.node(node),
            Place::Stack => Some(&STACK),
            Place::Slot | Place::Nbt => None,
        }
    }

    pub(crate) fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    fn bad(&self) -> ShapeError {
        ShapeError::BadShape(self.component)
    }

    fn splitter(&self) -> ValueSplit<'a> {
        ValueSplit::new(*self.table, self.component)
    }

    fn at(&self, place: Place, bytes: &'a [u8]) -> Self {
        let place = match place {
            Place::Node(node) => match self.table.node(node) {
                Some(Shape::SavedNbt(item)) => Place::Node(*item),
                _ => place,
            },
            Place::Slot | Place::Stack | Place::Nbt => place,
        };
        Self {
            place,
            bytes,
            ..*self
        }
    }

    fn child(&self, place: Place, input: &mut &'a [u8]) -> Result<Self, ShapeError> {
        let bytes = self.splitter().split_place(place, input)?;
        Ok(self.at(place, bytes))
    }

    fn field_place(&self, field: &Field) -> Place {
        Place::Node(self.splitter().value_node(field))
    }

    fn var_int(&self, input: &mut &[u8]) -> Result<i32, ShapeError> {
        read_var_int(input, self.bad())
    }

    fn entry(
        &self,
        kind: EntryKind,
        input: &mut &'a [u8],
    ) -> Result<(EntryKey<'a>, Self), ShapeError> {
        match kind {
            EntryKind::Map { key, value } => {
                let key = self.child(Place::Node(key), input)?;
                let value = self.child(Place::Node(value), input)?;
                Ok((EntryKey::Value(key), value))
            }
            EntryKind::Components => {
                let raw = self.var_int(input)?;
                let component = u16::try_from(raw)
                    .ok()
                    .map(ComponentType)
                    .ok_or(ShapeError::UnknownComponentType(raw))?;
                let root = self
                    .table
                    .component_root(component)
                    .ok_or(ShapeError::UnknownComponentType(raw))?;
                let nested = Self { component, ..*self };
                let value = nested.child(Place::Node(root), input)?;
                Ok((EntryKey::Component(component), value))
            }
            EntryKind::Predicates => {
                let predicate = self.boolean(input)?;
                let id = u16::try_from(self.var_int(input)?).map_err(|_| self.bad())?;
                if predicate {
                    let root = self.table.predicate_root(id).ok_or(self.bad())?;
                    let value = self.child(Place::Node(root), input)?;
                    return Ok((EntryKey::Predicate(id), value));
                }
                let value = self.child(Place::Nbt, input)?;
                Ok((EntryKey::Component(ComponentType(id)), value))
            }
        }
    }

    fn boolean(&self, input: &mut &[u8]) -> Result<bool, ShapeError> {
        let (byte, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        match byte {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(self.bad()),
        }
    }

    fn count(&self, input: &mut &[u8]) -> Result<u32, ShapeError> {
        u32::try_from(self.var_int(input)?).map_err(|_| self.bad())
    }

    fn fixed<const N: usize>(&self, input: &mut &[u8]) -> Result<[u8; N], ShapeError> {
        let (bytes, rest) = input
            .split_first_chunk::<N>()
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        Ok(*bytes)
    }

    fn string(&self, input: &mut &'a [u8]) -> Result<&'a str, ShapeError> {
        let length = usize::try_from(self.var_int(input)?).map_err(|_| self.bad())?;
        let (bytes, rest) = input
            .split_at_checked(length)
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        core::str::from_utf8(bytes).map_err(|_| self.bad())
    }

    fn bound<T>(
        &self,
        input: &mut &[u8],
        read: impl Fn(&mut &[u8]) -> Result<T, ShapeError>,
    ) -> Result<Option<T>, ShapeError> {
        if self.boolean(input)? {
            read(input).map(Some)
        } else {
            Ok(None)
        }
    }

    fn bounds(&self, number: Number, input: &mut &[u8]) -> Result<Bounds, ShapeError> {
        match number {
            Number::Int => {
                let int = |input: &mut &[u8]| self.var_int(input);
                let min = self.bound(input, int)?;
                let max = self.bound(input, int)?;
                Ok(Bounds::Int { min, max })
            }
            Number::Double => {
                let double = |input: &mut &[u8]| self.fixed(input).map(f64::from_be_bytes);
                let min = self.bound(input, double)?;
                let max = self.bound(input, double)?;
                Ok(Bounds::Double { min, max })
            }
        }
    }

    fn node(&self, node: NodeId, input: &mut &'a [u8]) -> Result<ValueView<'a>, ShapeError> {
        let shape = self.table.node(node).ok_or(self.bad())?;
        let leaf = match shape {
            Shape::Unit => Leaf::Unit,
            Shape::Bool => Leaf::Bool(self.boolean(input)?),
            Shape::Byte(_) => {
                Leaf::Byte(u8::try_from(self.var_int(input)?).map_err(|_| self.bad())?)
            }
            Shape::Int { .. } => Leaf::Int(self.var_int(input)?),
            Shape::FixedInt(_) => Leaf::Int(i32::from_be_bytes(self.fixed(input)?)),
            Shape::Long => Leaf::Long(i64::from_be_bytes(self.fixed(input)?)),
            Shape::Float(_) => Leaf::Float(f32::from_be_bytes(self.fixed(input)?)),
            Shape::Double => Leaf::Double(f64::from_be_bytes(self.fixed(input)?)),
            Shape::String { .. } => Leaf::String(self.string(input)?),
            Shape::Name => Leaf::Name(self.string(input)?),
            Shape::Word(words) => {
                let id = self.var_int(input)?;
                Leaf::Word(*words.iter().find(|word| word.id == id).ok_or(self.bad())?)
            }
            Shape::Text => Leaf::Text(TextTape(tape::split(input).ok_or(self.bad())?)),
            Shape::Position => Leaf::Position {
                x: self.var_int(input)?,
                y: self.var_int(input)?,
                z: self.var_int(input)?,
            },
            Shape::Bounds(number) => Leaf::Bounds(self.bounds(*number, input)?),
            _ => return self.compound(node, shape, input),
        };
        Ok(ValueView::Leaf(leaf))
    }

    fn compound(
        &self,
        node: NodeId,
        shape: &'a Shape,
        input: &mut &'a [u8],
    ) -> Result<ValueView<'a>, ShapeError> {
        let here = self.at(Place::Node(node), self.bytes);
        let view = match shape {
            Shape::Entry(_) => ValueView::Entry(EntryRef::Id(self.var_int(input)?)),
            Shape::EntryOrInline { inline, .. } => match (self.var_int(input)?, inline) {
                (0, Some(inline)) => {
                    ValueView::Entry(EntryRef::Inline(self.at(Place::Node(*inline), input)))
                }
                (id, _) if id > 0 => ValueView::Entry(EntryRef::Id(id.saturating_sub(1))),
                _ => return Err(self.bad()),
            },
            Shape::EntrySet(_) => match self.count(input)? {
                0 => ValueView::EntrySet(EntrySet::Tag(self.var_int(input)?)),
                size => ValueView::EntrySet(EntrySet::Ids(Ids::new(
                    here,
                    size.saturating_sub(1),
                    input,
                ))),
            },
            Shape::Nbt(_) => ValueView::Nbt(input),
            Shape::TypedNbt(_) => ValueView::TypedNbt {
                entry: self.var_int(input)?,
                nbt: input,
            },
            Shape::SavedNbt(item) => return self.node(*item, input),
            Shape::Optional(item) => {
                if self.boolean(input)? {
                    ValueView::Optional(Some(self.at(Place::Node(*item), input)))
                } else {
                    ValueView::Optional(None)
                }
            }
            Shape::List { item, .. } | Shape::Set { item } | Shape::Multimap { item, .. } => {
                let count = self.count(input)?;
                ValueView::Elements(Elements::items(here, Place::Node(*item), count, input))
            }
            Shape::Repeat { item, count, .. } => {
                ValueView::Elements(Elements::items(here, Place::Node(*item), *count, input))
            }
            Shape::Slots { .. } => {
                let count = self.count(input)?;
                ValueView::Elements(Elements::items(here, Place::Slot, count, input))
            }
            Shape::Record { fields, .. } => ValueView::Record(Record::new(here, fields)),
            Shape::Map { key, value } => {
                let kind = EntryKind::Map {
                    key: *key,
                    value: *value,
                };
                let count = self.count(input)?;
                ValueView::Entries(Entries::new(here, kind, count, input))
            }
            Shape::KeyedMap { roots, .. } => {
                let kind = match roots {
                    Roots::Component => EntryKind::Components,
                    Roots::Predicate => EntryKind::Predicates,
                };
                let count = self.count(input)?;
                ValueView::Entries(Entries::new(here, kind, count, input))
            }
            Shape::Choice { tag, cases, .. } => {
                let index = match tag {
                    Tag::Bool => u32::from(self.boolean(input)?),
                    Tag::Entry { .. } | Tag::Word { .. } => self.count(input)?,
                };
                let case = usize::try_from(index)
                    .ok()
                    .and_then(|index| cases.get(index))
                    .ok_or(self.bad())?;
                ValueView::Case {
                    index,
                    value: self.at(Place::Node(*case), input),
                }
            }
            Shape::Stack => ValueView::Stack(self.stack(input)?),
            _ => return Err(self.bad()),
        };
        Ok(view)
    }

    fn stack(&self, input: &mut &'a [u8]) -> Result<StackRef<'a>, ShapeError> {
        let item = self.var_int(input)?;
        let count = self.var_int(input)?;
        let values = self.count(input)?;
        let removals = self.count(input)?;
        let here = self.at(Place::Stack, self.bytes);
        let removal_ids = Entries::new(here, EntryKind::Components, values, input).rest()?;
        Ok(StackRef {
            parent: here,
            item,
            count,
            values,
            removals,
            rest: input,
            removal_ids,
        })
    }

    fn equality(&self) -> Equality {
        match self.place {
            Place::Node(_) | Place::Stack => self
                .table
                .root(self.component)
                .map_or(Equality::Walk, |root| root.equality),
            Place::Slot | Place::Nbt => Equality::Walk,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leaf<'a> {
    Unit,
    Bool(bool),
    Byte(u8),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(&'a str),
    Name(&'a str),
    Word(Word),
    Position { x: i32, y: i32, z: i32 },
    Bounds(Bounds),
    Text(TextTape<'a>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bounds {
    Int { min: Option<i32>, max: Option<i32> },
    Double { min: Option<f64>, max: Option<f64> },
}

#[derive(Clone, Copy, Debug)]
pub enum ValueView<'a> {
    Leaf(Leaf<'a>),
    Optional(Option<ValueRef<'a>>),
    Elements(Elements<'a>),
    Entries(Entries<'a>),
    Record(Record<'a>),
    Entry(EntryRef<'a>),
    EntrySet(EntrySet<'a>),
    Case { index: u32, value: ValueRef<'a> },
    Stack(StackRef<'a>),
    Nbt(&'a [u8]),
    TypedNbt { entry: i32, nbt: &'a [u8] },
}

#[derive(Clone, Copy, Debug)]
pub enum EntryRef<'a> {
    Id(i32),
    Inline(ValueRef<'a>),
}

#[derive(Clone, Copy, Debug)]
pub enum EntrySet<'a> {
    Tag(i32),
    Ids(Ids<'a>),
}

#[derive(Clone, Copy, Debug)]
pub enum EntryKey<'a> {
    Value(ValueRef<'a>),
    Component(ComponentType),
    Predicate(u16),
}

#[derive(Clone, Copy, Debug)]
enum Element<'a> {
    Same(Place),
    Fields(&'a [Field]),
}

#[derive(Clone, Copy, Debug)]
pub struct Elements<'a> {
    parent: ValueRef<'a>,
    element: Element<'a>,
    remaining: u32,
    rest: &'a [u8],
}

impl<'a> Elements<'a> {
    fn items(parent: ValueRef<'a>, item: Place, count: u32, rest: &'a [u8]) -> Self {
        Self {
            parent,
            element: Element::Same(item),
            remaining: count,
            rest,
        }
    }

    fn fields(parent: ValueRef<'a>, fields: &'a [Field]) -> Self {
        Self {
            parent,
            element: Element::Fields(fields),
            remaining: u32::try_from(fields.len()).unwrap_or(u32::MAX),
            rest: parent.bytes(),
        }
    }
}

impl<'a> Iterator for Elements<'a> {
    type Item = Result<ValueRef<'a>, ShapeError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.remaining = self.remaining.checked_sub(1)?;
        let place = match self.element {
            Element::Same(place) => place,
            Element::Fields(fields) => {
                let (field, rest) = fields.split_first()?;
                self.element = Element::Fields(rest);
                self.parent.field_place(field)
            }
        };
        let item = self.parent.child(place, &mut self.rest);
        if item.is_err() {
            self.remaining = 0;
        }
        Some(item)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = usize::try_from(self.remaining).unwrap_or(usize::MAX);
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for Elements<'_> {}

#[derive(Clone, Copy, Debug)]
enum EntryKind {
    Map { key: NodeId, value: NodeId },
    Components,
    Predicates,
}

#[derive(Clone, Copy, Debug)]
pub struct Entries<'a> {
    parent: ValueRef<'a>,
    kind: EntryKind,
    remaining: u32,
    rest: &'a [u8],
}

impl<'a> Entries<'a> {
    fn new(parent: ValueRef<'a>, kind: EntryKind, count: u32, rest: &'a [u8]) -> Self {
        Self {
            parent,
            kind,
            remaining: count,
            rest,
        }
    }

    fn rest(mut self) -> Result<&'a [u8], ShapeError> {
        for entry in self.by_ref() {
            entry?;
        }
        Ok(self.rest)
    }
}

impl<'a> Iterator for Entries<'a> {
    type Item = Result<(EntryKey<'a>, ValueRef<'a>), ShapeError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.remaining = self.remaining.checked_sub(1)?;
        let entry = self.parent.entry(self.kind, &mut self.rest);
        if entry.is_err() {
            self.remaining = 0;
        }
        Some(entry)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = usize::try_from(self.remaining).unwrap_or(usize::MAX);
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for Entries<'_> {}

#[derive(Clone, Copy, Debug)]
pub struct Ids<'a> {
    parent: ValueRef<'a>,
    remaining: u32,
    rest: &'a [u8],
}

impl<'a> Ids<'a> {
    fn new(parent: ValueRef<'a>, remaining: u32, rest: &'a [u8]) -> Self {
        Self {
            parent,
            remaining,
            rest,
        }
    }
}

impl Iterator for Ids<'_> {
    type Item = Result<i32, ShapeError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.remaining = self.remaining.checked_sub(1)?;
        let id = self.parent.var_int(&mut self.rest);
        if id.is_err() {
            self.remaining = 0;
        }
        Some(id)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = usize::try_from(self.remaining).unwrap_or(usize::MAX);
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for Ids<'_> {}

#[derive(Clone, Copy, Debug)]
pub struct Record<'a> {
    value: ValueRef<'a>,
    fields: &'a [Field],
}

impl<'a> Record<'a> {
    fn new(value: ValueRef<'a>, fields: &'a [Field]) -> Self {
        Self { value, fields }
    }

    #[must_use]
    pub fn fields(&self) -> Fields<'a> {
        Fields {
            record: *self,
            values: self.values(),
            index: 0,
        }
    }

    fn values(&self) -> Elements<'a> {
        Elements::fields(self.value, self.fields)
    }

    pub fn field(&self, index: u8) -> Result<ValueRef<'a>, ShapeError> {
        self.values()
            .nth(usize::from(index))
            .ok_or(self.value.bad())?
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Fields<'a> {
    record: Record<'a>,
    values: Elements<'a>,
    index: u8,
}

impl<'a> Fields<'a> {
    fn default(&self, field: &Field) -> Result<&'a [u8], ShapeError> {
        match field.default {
            FieldDefault::Absent => Ok(&[0]),
            FieldDefault::Constant(bytes) => Ok(bytes),
            FieldDefault::Field(other) if other < self.index => {
                Ok(self.record.field(other)?.bytes())
            }
            FieldDefault::Field(_) => Err(self.record.value.bad()),
        }
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<FieldRef<'a>, ShapeError>;

    fn next(&mut self) -> Option<Self::Item> {
        let value = self.values.next()?;
        let field = self.record.fields.get(usize::from(self.index))?;
        let item = value.and_then(|value| {
            Ok(FieldRef {
                index: self.index,
                value,
                default: self.default(field)?,
            })
        });
        self.index = self.index.wrapping_add(1);
        Some(item)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.values.size_hint()
    }
}

impl ExactSizeIterator for Fields<'_> {}

#[derive(Clone, Copy, Debug)]
pub struct FieldRef<'a> {
    index: u8,
    value: ValueRef<'a>,
    default: &'a [u8],
}

impl<'a> FieldRef<'a> {
    #[must_use]
    pub fn index(&self) -> u8 {
        self.index
    }

    #[must_use]
    pub fn value(&self) -> ValueRef<'a> {
        self.value
    }

    #[must_use]
    pub fn is_default(&self) -> bool {
        self.value.bytes() == self.default
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StackRef<'a> {
    parent: ValueRef<'a>,
    item: i32,
    count: i32,
    values: u32,
    removals: u32,
    rest: &'a [u8],
    removal_ids: &'a [u8],
}

impl<'a> StackRef<'a> {
    #[must_use]
    pub fn item(&self) -> i32 {
        self.item
    }

    #[must_use]
    pub fn count(&self) -> i32 {
        self.count
    }

    #[must_use]
    pub fn values(&self) -> Entries<'a> {
        Entries::new(self.parent, EntryKind::Components, self.values, self.rest)
    }

    #[must_use]
    pub fn removals(&self) -> Ids<'a> {
        Ids::new(self.parent, self.removals, self.removal_ids)
    }
}

impl PartialEq for ValueRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        if self.component != other.component || self.place != other.place {
            return false;
        }
        match self.equality() {
            Equality::Bytes => self.bytes == other.bytes,
            Equality::Walk => same(*self, *other).unwrap_or(false),
        }
    }
}

fn same(left: ValueRef<'_>, right: ValueRef<'_>) -> Result<bool, ShapeError> {
    if left.place != right.place {
        return Ok(false);
    }
    let same = match (left.view()?, right.view()?) {
        (ValueView::Leaf(left), ValueView::Leaf(right)) => same_leaf(left, right),
        (ValueView::Optional(left), ValueView::Optional(right)) => match (left, right) {
            (Some(left), Some(right)) => same(left, right)?,
            (None, None) => true,
            _ => false,
        },
        (ValueView::Elements(items), ValueView::Elements(others)) => match left.shape() {
            Some(Shape::Set { .. }) => same_set(items, others)?,
            Some(Shape::Multimap { key, .. }) => same_groups(items, others, *key)?,
            _ => same_list(items, others)?,
        },
        (ValueView::Entries(entries), ValueView::Entries(others)) => same_entries(entries, others)?,
        (ValueView::Record(record), ValueView::Record(other)) => {
            same_list(record.values(), other.values())?
        }
        (ValueView::Entry(left), ValueView::Entry(right)) => match (left, right) {
            (EntryRef::Id(left), EntryRef::Id(right)) => left == right,
            (EntryRef::Inline(left), EntryRef::Inline(right)) => same(left, right)?,
            _ => false,
        },
        (ValueView::EntrySet(left), ValueView::EntrySet(right)) => match (left, right) {
            (EntrySet::Tag(left), EntrySet::Tag(right)) => left == right,
            (EntrySet::Ids(left), EntrySet::Ids(right)) => same_ids(left, right)?,
            _ => false,
        },
        (
            ValueView::Case { index, value },
            ValueView::Case {
                index: other_index,
                value: other,
            },
        ) => index == other_index && same(value, other)?,
        (ValueView::Stack(left), ValueView::Stack(right)) => same_stack(&left, &right)?,
        (ValueView::Nbt(left), ValueView::Nbt(right)) => {
            same_nbt(left, right).ok_or(ShapeError::Malformed)?
        }
        (
            ValueView::TypedNbt { entry, nbt },
            ValueView::TypedNbt {
                entry: other_entry,
                nbt: other,
            },
        ) => entry == other_entry && same_nbt(nbt, other).ok_or(ShapeError::Malformed)?,
        _ => false,
    };
    Ok(same)
}

fn same_leaf(left: Leaf<'_>, right: Leaf<'_>) -> bool {
    match (left, right) {
        (Leaf::Float(left), Leaf::Float(right)) => same_float(left, right),
        (Leaf::Double(left), Leaf::Double(right)) => same_double(left, right),
        (
            Leaf::Bounds(Bounds::Double { min, max }),
            Leaf::Bounds(Bounds::Double {
                min: other_min,
                max: other_max,
            }),
        ) => same_bound(min, other_min) && same_bound(max, other_max),
        (left, right) => left == right,
    }
}

fn same_bound(left: Option<f64>, right: Option<f64>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => same_double(left, right),
        (None, None) => true,
        _ => false,
    }
}

fn same_float(left: f32, right: f32) -> bool {
    (left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits()
}

fn same_double(left: f64, right: f64) -> bool {
    (left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits()
}

fn same_list(left: Elements<'_>, right: Elements<'_>) -> Result<bool, ShapeError> {
    if left.len() != right.len() {
        return Ok(false);
    }
    for (left, right) in left.zip(right) {
        if !same(left?, right?)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn same_ids(left: Ids<'_>, right: Ids<'_>) -> Result<bool, ShapeError> {
    if left.len() != right.len() {
        return Ok(false);
    }
    for (left, right) in left.zip(right) {
        if left? != right? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn contains(items: Elements<'_>, item: ValueRef<'_>) -> Result<bool, ShapeError> {
    for other in items {
        if same(item, other?)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn same_set(left: Elements<'_>, right: Elements<'_>) -> Result<bool, ShapeError> {
    if left.len() != right.len() {
        return Ok(false);
    }
    for item in left {
        if !contains(right, item?)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn group_key(item: ValueRef<'_>, key: u8) -> Result<ValueRef<'_>, ShapeError> {
    match item.view()? {
        ValueView::Record(record) => record.field(key),
        _ => Err(item.bad()),
    }
}

fn same_groups(left: Elements<'_>, right: Elements<'_>, key: u8) -> Result<bool, ShapeError> {
    if left.len() != right.len() {
        return Ok(false);
    }
    let mut rest = left;
    let mut previous = None;
    while let Some(item) = rest.next() {
        let item = item?;
        let group = group_key(item, key)?;
        if let Some(previous) = previous
            && same(previous, group)?
        {
            continue;
        }
        previous = Some(group);
        if !same_group(item, rest, right, key)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn same_group(
    first: ValueRef<'_>,
    rest: Elements<'_>,
    right: Elements<'_>,
    key: u8,
) -> Result<bool, ShapeError> {
    let group = group_key(first, key)?;
    let mut others = right;
    let mut start = None;
    for other in others.by_ref() {
        let other = other?;
        if same(group, group_key(other, key)?)? {
            start = Some(other);
            break;
        }
    }
    let Some(other) = start else {
        return Ok(false);
    };
    if !same(first, other)? {
        return Ok(false);
    }
    let mut left = rest;
    loop {
        let item = next_in_group(&mut left, group, key)?;
        let other = next_in_group(&mut others, group, key)?;
        match (item, other) {
            (Some(item), Some(other)) if same(item, other)? => {}
            (None, None) => return Ok(true),
            _ => return Ok(false),
        }
    }
}

fn next_in_group<'a>(
    items: &mut Elements<'a>,
    group: ValueRef<'_>,
    key: u8,
) -> Result<Option<ValueRef<'a>>, ShapeError> {
    let mut ahead = *items;
    let Some(item) = ahead.next() else {
        return Ok(None);
    };
    let item = item?;
    if !same(group, group_key(item, key)?)? {
        return Ok(None);
    }
    *items = ahead;
    Ok(Some(item))
}

fn same_entries(left: Entries<'_>, right: Entries<'_>) -> Result<bool, ShapeError> {
    if left.len() != right.len() {
        return Ok(false);
    }
    for entry in left {
        let (key, value) = entry?;
        let mut found = false;
        for other in right {
            let (other_key, other_value) = other?;
            if same_key(key, other_key)? {
                found = same(value, other_value)?;
                break;
            }
        }
        if !found {
            return Ok(false);
        }
    }
    Ok(true)
}

fn same_key(left: EntryKey<'_>, right: EntryKey<'_>) -> Result<bool, ShapeError> {
    match (left, right) {
        (EntryKey::Value(left), EntryKey::Value(right)) => same(left, right),
        (EntryKey::Component(left), EntryKey::Component(right)) => Ok(left == right),
        (EntryKey::Predicate(left), EntryKey::Predicate(right)) => Ok(left == right),
        _ => Ok(false),
    }
}

fn same_stack(left: &StackRef<'_>, right: &StackRef<'_>) -> Result<bool, ShapeError> {
    if left.item() != right.item() || left.count() != right.count() {
        return Ok(false);
    }
    if !same_entries(left.values(), right.values())? {
        return Ok(false);
    }
    let removals = left.removals();
    if removals.len() != right.removals().len() {
        return Ok(false);
    }
    for removal in removals {
        let removal = removal?;
        let mut found = false;
        for other in right.removals() {
            found |= other? == removal;
        }
        if !found {
            return Ok(false);
        }
    }
    Ok(true)
}

fn same_nbt(left: &[u8], right: &[u8]) -> Option<bool> {
    let (&kind, mut left) = left.split_first()?;
    let (&other, mut right) = right.split_first()?;
    if kind != other {
        return Some(false);
    }
    same_payload(kind, &mut left, &mut right)
}

fn take<'a>(input: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (head, rest) = input.split_at_checked(count)?;
    *input = rest;
    Some(head)
}

fn take_array<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    let (head, rest) = input.split_first_chunk::<N>()?;
    *input = rest;
    Some(*head)
}

fn length(input: &mut &[u8]) -> Option<usize> {
    usize::try_from(i32::from_be_bytes(take_array(input)?)).ok()
}

fn name<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let size = u16::from_be_bytes(take_array(input)?);
    take(input, usize::from(size))
}

fn width(kind: u8) -> Option<usize> {
    match kind {
        NBT_BYTE => Some(1),
        NBT_SHORT => Some(2),
        NBT_INT | NBT_FLOAT => Some(4),
        NBT_LONG | NBT_DOUBLE => Some(8),
        _ => None,
    }
}

fn skip_payload(kind: u8, input: &mut &[u8]) -> Option<()> {
    if let Some(width) = width(kind) {
        return take(input, width).map(drop);
    }
    match kind {
        NBT_BYTE_ARRAY => {
            let count = length(input)?;
            take(input, count).map(drop)
        }
        NBT_INT_ARRAY => {
            let count = length(input)?;
            take(input, count.checked_mul(4)?).map(drop)
        }
        NBT_LONG_ARRAY => {
            let count = length(input)?;
            take(input, count.checked_mul(8)?).map(drop)
        }
        NBT_STRING => name(input).map(drop),
        NBT_LIST => {
            let [item] = take_array(input)?;
            for _ in 0..length(input)? {
                skip_payload(item, input)?;
            }
            Some(())
        }
        NBT_COMPOUND => loop {
            let [entry] = take_array(input)?;
            if entry == NBT_END {
                return Some(());
            }
            name(input)?;
            skip_payload(entry, input)?;
        },
        _ => None,
    }
}

fn same_payload(kind: u8, left: &mut &[u8], right: &mut &[u8]) -> Option<bool> {
    match kind {
        NBT_FLOAT => {
            let left = f32::from_be_bytes(take_array(left)?);
            Some(same_float(left, f32::from_be_bytes(take_array(right)?)))
        }
        NBT_DOUBLE => {
            let left = f64::from_be_bytes(take_array(left)?);
            Some(same_double(left, f64::from_be_bytes(take_array(right)?)))
        }
        NBT_LIST => {
            let [item] = take_array(left)?;
            let [other] = take_array(right)?;
            let count = length(left)?;
            if count != length(right)? || (count > 0 && item != other) {
                return Some(false);
            }
            let mut same = true;
            for _ in 0..count {
                same &= same_payload(item, left, right)?;
            }
            Some(same)
        }
        NBT_COMPOUND => same_compound(left, right),
        _ => {
            let start = *left;
            skip_payload(kind, left)?;
            let other = *right;
            skip_payload(kind, right)?;
            let used = start.len().checked_sub(left.len())?;
            let other_used = other.len().checked_sub(right.len())?;
            Some(start.get(..used)? == other.get(..other_used)?)
        }
    }
}

fn same_compound(left: &mut &[u8], right: &mut &[u8]) -> Option<bool> {
    let entries = *left;
    let others = *right;
    let count = compound_size(left)?;
    if count != compound_size(right)? {
        return Some(false);
    }
    let mut rest = entries;
    for _ in 0..count {
        let [kind] = take_array(&mut rest)?;
        let key = name(&mut rest)?;
        let value = rest;
        skip_payload(kind, &mut rest)?;
        if !compound_has(others, kind, key, value)? {
            return Some(false);
        }
    }
    Some(true)
}

fn compound_size(input: &mut &[u8]) -> Option<usize> {
    let mut count: usize = 0;
    loop {
        let [kind] = take_array(input)?;
        if kind == NBT_END {
            return Some(count);
        }
        name(input)?;
        skip_payload(kind, input)?;
        count = count.checked_add(1)?;
    }
}

fn compound_has(mut entries: &[u8], kind: u8, key: &[u8], value: &[u8]) -> Option<bool> {
    loop {
        let [other] = take_array(&mut entries)?;
        if other == NBT_END {
            return Some(false);
        }
        let other_key = name(&mut entries)?;
        if other_key == key {
            let mut value = value;
            return Some(other == kind && same_payload(kind, &mut value, &mut entries)?);
        }
        skip_payload(other, &mut entries)?;
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Earlier {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) count: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct ValueSplit<'t> {
    table: ShapeTable<'t>,
    component: ComponentType,
}

impl<'t> ValueSplit<'t> {
    pub(crate) fn new(table: ShapeTable<'t>, component: ComponentType) -> Self {
        Self { table, component }
    }

    fn of(self, component: ComponentType) -> Self {
        Self { component, ..self }
    }

    fn bad(self) -> ShapeError {
        ShapeError::BadShape(self.component)
    }

    fn shape(self, node: NodeId) -> Result<&'t Shape, ShapeError> {
        self.table.node(node).ok_or(self.bad())
    }

    pub(crate) fn predicate_root(self, id: i32) -> Result<NodeId, ShapeError> {
        u16::try_from(id)
            .ok()
            .and_then(|id| self.table.predicate_root(id))
            .ok_or(self.bad())
    }

    pub(crate) fn split<'a>(
        self,
        node: NodeId,
        input: &mut &'a [u8],
    ) -> Result<&'a [u8], ShapeError> {
        self.split_place(Place::Node(node), input)
    }

    pub(crate) fn split_stack<'a>(self, input: &mut &'a [u8]) -> Result<&'a [u8], ShapeError> {
        self.split_place(Place::Stack, input)
    }

    fn split_place<'a>(self, place: Place, input: &mut &'a [u8]) -> Result<&'a [u8], ShapeError> {
        let start = *input;
        match place {
            Place::Node(node) => self.value(node, input)?,
            Place::Slot => {
                if self.boolean(input)? {
                    self.stack(input)?;
                }
            }
            Place::Stack => self.stack(input)?,
            Place::Nbt => self.nbt(input)?,
        }
        let used = start.len().saturating_sub(input.len());
        start.get(..used).ok_or(self.bad())
    }

    pub(crate) fn defaulted_item(self, field: &Field) -> Option<NodeId> {
        match (field.default, self.table.node(field.shape)) {
            (FieldDefault::Constant(_) | FieldDefault::Field(_), Some(Shape::Optional(item))) => {
                Some(*item)
            }
            _ => None,
        }
    }

    pub(crate) fn value_node(self, field: &Field) -> NodeId {
        self.defaulted_item(field).unwrap_or(field.shape)
    }

    pub(crate) fn field_range(
        self,
        fields: &[Field],
        index: usize,
        record: &[u8],
    ) -> Result<Range<usize>, ShapeError> {
        let mut rest = record;
        for field in fields.get(..index).ok_or(self.bad())? {
            self.split(self.value_node(field), &mut rest)?;
        }
        let field = fields.get(index).ok_or(self.bad())?;
        let start = record.len().saturating_sub(rest.len());
        let value = self.split(self.value_node(field), &mut rest)?;
        Ok(start..start.saturating_add(value.len()))
    }

    pub(crate) fn default(
        self,
        fields: &[Field],
        index: usize,
        record: usize,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        match fields.get(index).map(|field| field.default) {
            Some(FieldDefault::Constant(bytes)) => {
                output.extend_from_slice(bytes);
                Ok(())
            }
            Some(FieldDefault::Field(other)) if usize::from(other) < index => {
                let bytes = output.get(record..).ok_or(self.bad())?;
                let range = self.field_range(fields, usize::from(other), bytes)?;
                let range = record.saturating_add(range.start)..record.saturating_add(range.end);
                if output.get(range.clone()).is_none() {
                    return Err(self.bad());
                }
                output.extend_from_within(range);
                Ok(())
            }
            _ => Err(self.bad()),
        }
    }

    pub(crate) fn contains(
        self,
        item: NodeId,
        earlier: Earlier,
        output: &[u8],
    ) -> Result<bool, ShapeError> {
        let mut rest = output.get(earlier.start..earlier.end).ok_or(self.bad())?;
        let new = output.get(earlier.end..).ok_or(self.bad())?;
        for _ in 0..earlier.count {
            if self.split(item, &mut rest)? == new {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn group_all(
        self,
        item: NodeId,
        key: u8,
        items: usize,
        output: &mut [u8],
    ) -> Result<(), ShapeError> {
        let Shape::Record { fields, .. } = self.shape(item)? else {
            return Err(self.bad());
        };
        let mut grouped = items;
        while grouped < output.len() {
            let end = self.group(item, fields, usize::from(key), grouped, output)?;
            if end <= grouped {
                return Err(self.bad());
            }
            grouped = end;
        }
        Ok(())
    }

    fn group(
        self,
        item: NodeId,
        fields: &[Field],
        key: usize,
        first: usize,
        output: &mut [u8],
    ) -> Result<usize, ShapeError> {
        let mut end = self.record_end(item, first, output)?;
        let mut cursor = end;
        while cursor < output.len() {
            let next = self.record_end(item, cursor, output)?;
            if next <= cursor {
                return Err(self.bad());
            }
            let first_key = self.key_at(fields, key, first, output)?;
            if first_key == self.key_at(fields, key, cursor, output)? {
                output
                    .get_mut(end..next)
                    .ok_or(self.bad())?
                    .rotate_right(next.saturating_sub(cursor));
                end = end.saturating_add(next.saturating_sub(cursor));
            }
            cursor = next;
        }
        Ok(end)
    }

    fn record_end(self, item: NodeId, start: usize, output: &[u8]) -> Result<usize, ShapeError> {
        let mut rest = output.get(start..).ok_or(self.bad())?;
        let record = self.split(item, &mut rest)?;
        Ok(start.saturating_add(record.len()))
    }

    fn key_at<'o>(
        self,
        fields: &[Field],
        key: usize,
        start: usize,
        output: &'o [u8],
    ) -> Result<&'o [u8], ShapeError> {
        let record = output.get(start..).ok_or(self.bad())?;
        let range = self.field_range(fields, key, record)?;
        record.get(range).ok_or(self.bad())
    }

    fn value(self, node: NodeId, input: &mut &[u8]) -> Result<(), ShapeError> {
        match self.shape(node)? {
            Shape::Unit => Ok(()),
            Shape::Bool => self.boolean(input).map(drop),
            Shape::Byte(_) | Shape::Int { .. } | Shape::Entry(_) | Shape::Word(_) => {
                self.var_int(input).map(drop)
            }
            Shape::FixedInt(_) | Shape::Float(_) => self.bytes(input, 4),
            Shape::Long | Shape::Double => self.bytes(input, 8),
            Shape::String { .. } | Shape::Name => {
                let length = usize::try_from(self.var_int(input)?).map_err(|_| self.bad())?;
                self.bytes(input, length)
            }
            Shape::Text => tape::split(input).map(drop).ok_or(self.bad()),
            Shape::Nbt(_) => self.nbt(input),
            Shape::TypedNbt(_) => {
                self.var_int(input)?;
                self.nbt(input)
            }
            Shape::SavedNbt(item) => self.value(*item, input),
            Shape::Position => self.repeat_var_int(3, input),
            Shape::Bounds(number) => {
                self.bound(*number, input)?;
                self.bound(*number, input)
            }
            Shape::EntrySet(_) => match self.var_int(input)? {
                0 => self.var_int(input).map(drop),
                size if size > 0 => self.repeat_var_int(size.saturating_sub(1), input),
                _ => Err(self.bad()),
            },
            Shape::Optional(item) => {
                if self.boolean(input)? {
                    self.value(*item, input)?;
                }
                Ok(())
            }
            Shape::EntryOrInline { inline, .. } => match (self.var_int(input)?, inline) {
                (0, Some(inline)) => self.value(*inline, input),
                (id, _) if id > 0 => Ok(()),
                _ => Err(self.bad()),
            },
            Shape::Choice { tag, cases, .. } => {
                let index = match tag {
                    Tag::Bool => usize::from(self.boolean(input)?),
                    Tag::Entry { .. } | Tag::Word { .. } => {
                        usize::try_from(self.var_int(input)?).map_err(|_| self.bad())?
                    }
                };
                self.value(*cases.get(index).ok_or(self.bad())?, input)
            }
            Shape::Stack => self.stack(input),
            Shape::List { item, .. } | Shape::Set { item } | Shape::Multimap { item, .. } => {
                let count = self.var_int(input)?;
                self.repeat(*item, count, input)
            }
            Shape::Repeat { item, count, .. } => {
                let count = i32::try_from(*count).map_err(|_| self.bad())?;
                self.repeat(*item, count, input)
            }
            Shape::Record { fields, .. } => {
                for field in *fields {
                    self.value(self.value_node(field), input)?;
                }
                Ok(())
            }
            Shape::Map { key, value } => {
                for _ in 0..self.var_int(input)? {
                    self.value(*key, input)?;
                    self.value(*value, input)?;
                }
                Ok(())
            }
            Shape::KeyedMap { roots, .. } => self.keyed_map(*roots, input),
            Shape::Slots { .. } => {
                for _ in 0..self.var_int(input)? {
                    if self.boolean(input)? {
                        self.stack(input)?;
                    }
                }
                Ok(())
            }
        }
    }

    fn keyed_map(self, roots: Roots, input: &mut &[u8]) -> Result<(), ShapeError> {
        for _ in 0..self.var_int(input)? {
            match roots {
                Roots::Component => self.component_value(input)?,
                Roots::Predicate => {
                    let predicate = self.boolean(input)?;
                    let id = self.var_int(input)?;
                    if predicate {
                        self.value(self.predicate_root(id)?, input)?;
                    } else {
                        self.nbt(input)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn stack(self, input: &mut &[u8]) -> Result<(), ShapeError> {
        self.var_int(input)?;
        self.var_int(input)?;
        let values = self.var_int(input)?;
        let removals = self.var_int(input)?;
        for _ in 0..values {
            self.component_value(input)?;
        }
        self.repeat_var_int(removals, input)
    }

    fn component_value(self, input: &mut &[u8]) -> Result<(), ShapeError> {
        let raw = self.var_int(input)?;
        let component = u16::try_from(raw)
            .ok()
            .map(ComponentType)
            .ok_or(ShapeError::UnknownComponentType(raw))?;
        let root = self
            .table
            .component_root(component)
            .ok_or(ShapeError::UnknownComponentType(raw))?;
        self.of(component).value(root, input)
    }

    fn repeat(self, item: NodeId, count: i32, input: &mut &[u8]) -> Result<(), ShapeError> {
        for _ in 0..count {
            self.value(item, input)?;
        }
        Ok(())
    }

    fn repeat_var_int(self, count: i32, input: &mut &[u8]) -> Result<(), ShapeError> {
        for _ in 0..count {
            self.var_int(input)?;
        }
        Ok(())
    }

    fn bound(self, number: Number, input: &mut &[u8]) -> Result<(), ShapeError> {
        if !self.boolean(input)? {
            return Ok(());
        }
        match number {
            Number::Int => self.var_int(input).map(drop),
            Number::Double => self.bytes(input, 8),
        }
    }

    fn var_int(self, input: &mut &[u8]) -> Result<i32, ShapeError> {
        read_var_int(input, self.bad())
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

    fn bytes(self, input: &mut &[u8], count: usize) -> Result<(), ShapeError> {
        let (_, rest) = input
            .split_at_checked(count)
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        Ok(())
    }

    fn nbt(self, input: &mut &[u8]) -> Result<(), ShapeError> {
        split_nbt(input, self.bad()).map(drop)
    }
}

pub(crate) fn split_nbt<'a>(input: &mut &'a [u8], bad: ShapeError) -> Result<&'a [u8], ShapeError> {
    mcrs_minecraft_nbt::split_wire(input).map_err(|error| match error.kind() {
        ErrorKind::UnexpectedEnd => ShapeError::UnexpectedEnd,
        _ => bad,
    })
}

pub(crate) fn read_var_int(input: &mut &[u8], bad: ShapeError) -> Result<i32, ShapeError> {
    VarInt::decode(input)
        .map(|VarInt(value)| value)
        .map_err(|error| match error.kind() {
            ErrorKind::UnexpectedEnd => ShapeError::UnexpectedEnd,
            _ => bad,
        })
}
