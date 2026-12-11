use alloc::vec::Vec;
use core::ops::Range;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::ErrorKind;
use mcrs_minecraft_wire::VarInt;
use serde::Deserialize;

use crate::shape::Equality;
use crate::shape::Field;
use crate::shape::FieldDefault;
use crate::shape::NodeId;
use crate::shape::Number;
use crate::shape::RootId;
use crate::shape::Roots;
use crate::shape::Shape;
use crate::shape::Tag;
use crate::shape::Word;
use crate::shape_error::ShapeError;
use crate::shape_table::ShapeTable;
use crate::tape;
use crate::tape::TapeForm;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextEquality {
    Decoded,
    Saved,
}

#[derive(Clone, Copy, Debug)]
pub struct ValueRef<'a> {
    table: &'a ShapeTable<'a>,
    root: RootId,
    place: Place,
    bytes: &'a [u8],
    text: TextEquality,
}

impl<'a> ValueRef<'a> {
    #[must_use]
    pub fn new(
        table: &'a ShapeTable<'a>,
        component: ComponentType,
        bytes: &'a [u8],
    ) -> Option<Self> {
        Self::at_root(table, RootId::Component(component), bytes)
    }

    #[must_use]
    pub fn at_root(table: &'a ShapeTable<'a>, root: RootId, bytes: &'a [u8]) -> Option<Self> {
        let node = table.root_node(root)?;
        let value = Self {
            table,
            root,
            place: Place::Node(node),
            bytes,
            text: TextEquality::Decoded,
        };
        Some(value.at(value.place, bytes))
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

    fn place(&self) -> Place {
        self.place
    }

    fn node_shape(&self, node: NodeId) -> Result<&'a Shape, ShapeError> {
        self.table.node(node).ok_or(self.bad())
    }

    fn bad(&self) -> ShapeError {
        ShapeError::bad_shape(self.root)
    }

    fn splitter(&self) -> ValueSplit<'a> {
        ValueSplit::new(*self.table, self.root)
    }

    fn saved_text(self) -> Self {
        Self {
            text: TextEquality::Saved,
            ..self
        }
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

    fn component_child(
        &self,
        raw: i32,
        input: &mut &'a [u8],
    ) -> Result<(ComponentType, Self), ShapeError> {
        let component = u16::try_from(raw)
            .ok()
            .map(ComponentType)
            .ok_or(ShapeError::UnknownComponentType(raw))?;
        let root = self
            .table
            .component_root(component)
            .ok_or(ShapeError::UnknownComponentType(raw))?;
        let nested = Self {
            root: RootId::Component(component),
            ..*self
        };
        let value = nested.child(Place::Node(root), input)?;
        Ok((component, value))
    }

    fn predicate_child(&self, id: u16, input: &mut &'a [u8]) -> Result<Self, ShapeError> {
        let root = self.table.predicate_root(id).ok_or(self.bad())?;
        self.child(Place::Node(root), input)
    }

    fn field_place(&self, field: &Field) -> Place {
        Place::Node(self.splitter().value_node(field))
    }

    fn var_int(&self, input: &mut &[u8]) -> Result<i32, ShapeError> {
        read_var_int(input, self.bad())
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

    fn equality(&self) -> Equality {
        match self.place {
            Place::Node(_) | Place::Stack => match self.root {
                RootId::Component(component) => self
                    .table
                    .root(component)
                    .map_or(Equality::Walk, |root| root.equality),
                RootId::Predicate(_) | RootId::Named(_) => Equality::Walk,
            },
            Place::Slot | Place::Nbt => Equality::Walk,
        }
    }

    fn same_bytes(&self, other: &Self) -> Option<bool> {
        if self.root != other.root || self.place != other.place {
            return Some(false);
        }
        match self.equality() {
            Equality::Bytes => Some(self.bytes == other.bytes),
            Equality::Walk => None,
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

impl Leaf<'_> {
    fn float_key(value: f32) -> u32 {
        if value.is_nan() {
            f32::NAN.to_bits()
        } else {
            value.to_bits()
        }
    }

    fn double_key(value: f64) -> u64 {
        if value.is_nan() {
            f64::NAN.to_bits()
        } else {
            value.to_bits()
        }
    }

    fn same(self, other: Leaf<'_>, text: TextEquality) -> bool {
        match (self, other) {
            (Leaf::Float(left), Leaf::Float(right)) => {
                Self::float_key(left) == Self::float_key(right)
            }
            (Leaf::Double(left), Leaf::Double(right)) => {
                Self::double_key(left) == Self::double_key(right)
            }
            (
                Leaf::Bounds(Bounds::Double { min, max }),
                Leaf::Bounds(Bounds::Double {
                    min: other_min,
                    max: other_max,
                }),
            ) => {
                min.map(Self::double_key) == other_min.map(Self::double_key)
                    && max.map(Self::double_key) == other_max.map(Self::double_key)
            }
            (Leaf::Text(left), Leaf::Text(right)) => {
                left == right
                    || text == TextEquality::Decoded
                        && matches!(
                            (<Text>::deserialize(left), <Text>::deserialize(right)),
                            (Ok(left), Ok(right)) if left == right
                        )
            }
            (left, right) => left == right,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bounds {
    Int { min: Option<i32>, max: Option<i32> },
    Double { min: Option<f64>, max: Option<f64> },
}

impl Bounds {
    fn read(cursor: &ValueRef<'_>, number: Number, input: &mut &[u8]) -> Result<Self, ShapeError> {
        match number {
            Number::Int => {
                let int = |input: &mut &[u8]| cursor.var_int(input);
                let min = Self::bound(cursor, input, int)?;
                let max = Self::bound(cursor, input, int)?;
                Ok(Self::Int { min, max })
            }
            Number::Double => {
                let double = |input: &mut &[u8]| cursor.fixed(input).map(f64::from_be_bytes);
                let min = Self::bound(cursor, input, double)?;
                let max = Self::bound(cursor, input, double)?;
                Ok(Self::Double { min, max })
            }
        }
    }

    fn bound<T>(
        cursor: &ValueRef<'_>,
        input: &mut &[u8],
        read: impl Fn(&mut &[u8]) -> Result<T, ShapeError>,
    ) -> Result<Option<T>, ShapeError> {
        if cursor.boolean(input)? {
            read(input).map(Some)
        } else {
            Ok(None)
        }
    }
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

impl<'a> ValueView<'a> {
    pub fn of(value: ValueRef<'a>) -> Result<Self, ShapeError> {
        let mut input = value.bytes();
        match value.place() {
            Place::Node(node) => Self::node(&value, node, &mut input),
            Place::Slot => {
                if value.boolean(&mut input)? {
                    Ok(Self::Optional(Some(value.at(Place::Stack, input))))
                } else {
                    Ok(Self::Optional(None))
                }
            }
            Place::Stack => StackRef::read(&value, &mut input).map(Self::Stack),
            Place::Nbt => Ok(Self::Nbt(value.bytes())),
        }
    }

    pub fn optional(value: ValueRef<'a>) -> Result<Option<ValueRef<'a>>, ShapeError> {
        match Self::of(value)? {
            Self::Optional(inner) => Ok(inner),
            _ => Err(ShapeError::Malformed),
        }
    }

    pub fn int_bounds(value: ValueRef<'a>) -> Result<(Option<i32>, Option<i32>), ShapeError> {
        match Self::of(value)? {
            Self::Leaf(Leaf::Bounds(Bounds::Int { min, max })) => Ok((min, max)),
            _ => Err(ShapeError::Malformed),
        }
    }

    #[must_use]
    pub fn same(left: ValueRef<'_>, right: ValueRef<'_>) -> bool {
        match left.same_bytes(&right) {
            Some(same) => same,
            None => Self::walk(left, right).unwrap_or(false),
        }
    }

    #[must_use]
    pub fn same_saved(left: ValueRef<'_>, right: ValueRef<'_>) -> bool {
        Self::same(left.saved_text(), right.saved_text())
    }

    fn walk(left: ValueRef<'_>, right: ValueRef<'_>) -> Result<bool, ShapeError> {
        if left.place() != right.place() {
            return Ok(false);
        }
        let text = left.text;
        let same = match (ValueView::of(left)?, ValueView::of(right)?) {
            (ValueView::Leaf(left), ValueView::Leaf(right)) => left.same(right, text),
            (ValueView::Optional(left), ValueView::Optional(right)) => match (left, right) {
                (Some(left), Some(right)) => Self::walk(left, right)?,
                (None, None) => true,
                _ => false,
            },
            (ValueView::Elements(left), ValueView::Elements(right)) => left.same(right)?,
            (ValueView::Entries(left), ValueView::Entries(right)) => left.same(right)?,
            (ValueView::Record(left), ValueView::Record(right)) => {
                left.values().same(right.values())?
            }
            (ValueView::Entry(left), ValueView::Entry(right)) => match (left, right) {
                (EntryRef::Id(left), EntryRef::Id(right)) => left == right,
                (EntryRef::Inline(left), EntryRef::Inline(right)) => Self::walk(left, right)?,
                _ => false,
            },
            (ValueView::EntrySet(left), ValueView::EntrySet(right)) => match (left, right) {
                (EntrySet::Tag(left), EntrySet::Tag(right)) => left == right,
                (EntrySet::Ids(left), EntrySet::Ids(right)) => left.same(right)?,
                _ => false,
            },
            (
                ValueView::Case { index, value },
                ValueView::Case {
                    index: other_index,
                    value: other,
                },
            ) => index == other_index && Self::walk(value, other)?,
            (ValueView::Stack(left), ValueView::Stack(right)) => left.same(&right)?,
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

    fn node(value: &ValueRef<'a>, node: NodeId, input: &mut &'a [u8]) -> Result<Self, ShapeError> {
        let shape = value.node_shape(node)?;
        let leaf = match shape {
            Shape::Unit => Leaf::Unit,
            Shape::Bool => Leaf::Bool(value.boolean(input)?),
            Shape::Byte(_) => {
                Leaf::Byte(u8::try_from(value.var_int(input)?).map_err(|_| value.bad())?)
            }
            Shape::Int { .. } => Leaf::Int(value.var_int(input)?),
            Shape::FixedInt(_) => Leaf::Int(i32::from_be_bytes(value.fixed(input)?)),
            Shape::Long => Leaf::Long(i64::from_be_bytes(value.fixed(input)?)),
            Shape::Float(_) => Leaf::Float(f32::from_be_bytes(value.fixed(input)?)),
            Shape::Double => Leaf::Double(f64::from_be_bytes(value.fixed(input)?)),
            Shape::String { .. } => Leaf::String(value.string(input)?),
            Shape::Name => Leaf::Name(value.string(input)?),
            Shape::Word(words) => {
                let id = value.var_int(input)?;
                Leaf::Word(*words.iter().find(|word| word.id == id).ok_or(value.bad())?)
            }
            Shape::Text => Leaf::Text(TextTape(
                tape::split(input).ok_or(value.bad())?,
                TapeForm::Binary,
            )),
            Shape::Position => Leaf::Position {
                x: value.var_int(input)?,
                y: value.var_int(input)?,
                z: value.var_int(input)?,
            },
            Shape::Bounds(number) => Leaf::Bounds(Bounds::read(value, *number, input)?),
            _ => return Self::compound(value, node, shape, input),
        };
        Ok(Self::Leaf(leaf))
    }

    fn compound(
        value: &ValueRef<'a>,
        node: NodeId,
        shape: &'a Shape,
        input: &mut &'a [u8],
    ) -> Result<Self, ShapeError> {
        let here = value.at(Place::Node(node), value.bytes());
        let view = match shape {
            Shape::Entry(_) => Self::Entry(EntryRef::Id(value.var_int(input)?)),
            Shape::EntryOrInline { inline, .. } => match (value.var_int(input)?, inline) {
                (0, Some(inline)) => {
                    Self::Entry(EntryRef::Inline(value.at(Place::Node(*inline), input)))
                }
                (id, _) if id > 0 => Self::Entry(EntryRef::Id(id.saturating_sub(1))),
                _ => return Err(value.bad()),
            },
            Shape::EntrySet(_) => match value.count(input)? {
                0 => Self::EntrySet(EntrySet::Tag(value.var_int(input)?)),
                size => {
                    Self::EntrySet(EntrySet::Ids(Ids::new(here, size.saturating_sub(1), input)))
                }
            },
            Shape::Nbt(_) => Self::Nbt(input),
            Shape::TypedNbt(_) => Self::TypedNbt {
                entry: value.var_int(input)?,
                nbt: input,
            },
            Shape::SavedNbt(item) => return Self::node(value, *item, input),
            Shape::Optional(item) => {
                if value.boolean(input)? {
                    Self::Optional(Some(value.at(Place::Node(*item), input)))
                } else {
                    Self::Optional(None)
                }
            }
            Shape::List { item, .. } | Shape::Set { item } | Shape::Multimap { item, .. } => {
                let count = value.count(input)?;
                Self::Elements(Elements::items(here, Place::Node(*item), count, input))
            }
            Shape::Repeat { item, count, .. } => {
                Self::Elements(Elements::items(here, Place::Node(*item), *count, input))
            }
            Shape::Slots { .. } => {
                let count = value.count(input)?;
                Self::Elements(Elements::items(here, Place::Slot, count, input))
            }
            Shape::Record { fields, .. } => Self::Record(Record::new(here, fields)),
            Shape::Map { key, value: item } => {
                let kind = EntryKind::Map {
                    key: *key,
                    value: *item,
                };
                let count = value.count(input)?;
                Self::Entries(Entries::new(here, kind, count, input))
            }
            Shape::KeyedMap { roots, .. } => {
                let kind = match roots {
                    Roots::Component => EntryKind::Components,
                    Roots::Predicate => EntryKind::Predicates,
                };
                let count = value.count(input)?;
                Self::Entries(Entries::new(here, kind, count, input))
            }
            Shape::Choice { tag, cases, .. } => {
                let index = match tag {
                    Tag::Bool => u32::from(value.boolean(input)?),
                    Tag::Entry { .. } | Tag::Word { .. } => value.count(input)?,
                };
                let case = usize::try_from(index)
                    .ok()
                    .and_then(|index| cases.get(index))
                    .ok_or(value.bad())?;
                Self::Case {
                    index,
                    value: value.at(Place::Node(*case), input),
                }
            }
            Shape::Stack => Self::Stack(StackRef::read(value, input)?),
            _ => return Err(value.bad()),
        };
        Ok(view)
    }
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

    fn same(self, other: Elements<'_>) -> Result<bool, ShapeError> {
        match self.parent.shape() {
            Some(Shape::Set { .. }) => self.same_set(other),
            Some(Shape::Multimap { key, .. }) => self.same_groups(other, *key),
            _ => self.same_list(other),
        }
    }

    fn same_list(self, other: Elements<'_>) -> Result<bool, ShapeError> {
        if self.len() != other.len() {
            return Ok(false);
        }
        for (left, right) in self.zip(other) {
            if !ValueView::walk(left?, right?)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn contains(self, item: ValueRef<'_>) -> Result<bool, ShapeError> {
        for other in self {
            if ValueView::walk(item, other?)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn same_set(self, other: Elements<'_>) -> Result<bool, ShapeError> {
        if self.len() != other.len() {
            return Ok(false);
        }
        for item in self {
            if !other.contains(item?)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn group_key(item: ValueRef<'_>, key: u8) -> Result<ValueRef<'_>, ShapeError> {
        match ValueView::of(item)? {
            ValueView::Record(record) => record.field(key),
            _ => Err(item.bad()),
        }
    }

    fn same_groups(self, other: Elements<'_>, key: u8) -> Result<bool, ShapeError> {
        if self.len() != other.len() {
            return Ok(false);
        }
        let mut rest = self;
        let mut previous = None;
        while let Some(item) = rest.next() {
            let item = item?;
            let group = Self::group_key(item, key)?;
            if let Some(previous) = previous
                && ValueView::walk(previous, group)?
            {
                continue;
            }
            previous = Some(group);
            if !rest.same_group(item, other, key)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn same_group(
        self,
        first: ValueRef<'_>,
        other: Elements<'_>,
        key: u8,
    ) -> Result<bool, ShapeError> {
        let group = Self::group_key(first, key)?;
        let mut others = other;
        let mut start = None;
        for candidate in others.by_ref() {
            let candidate = candidate?;
            if ValueView::walk(group, Self::group_key(candidate, key)?)? {
                start = Some(candidate);
                break;
            }
        }
        let Some(start) = start else {
            return Ok(false);
        };
        if !ValueView::walk(first, start)? {
            return Ok(false);
        }
        let mut left = self;
        loop {
            let item = left.next_in_group(group, key)?;
            let candidate = others.next_in_group(group, key)?;
            match (item, candidate) {
                (Some(item), Some(candidate)) if ValueView::walk(item, candidate)? => {}
                (None, None) => return Ok(true),
                _ => return Ok(false),
            }
        }
    }

    fn next_in_group(
        &mut self,
        group: ValueRef<'_>,
        key: u8,
    ) -> Result<Option<ValueRef<'a>>, ShapeError> {
        let mut ahead = *self;
        let Some(item) = ahead.next() else {
            return Ok(None);
        };
        let item = item?;
        if !ValueView::walk(group, Self::group_key(item, key)?)? {
            return Ok(None);
        }
        *self = ahead;
        Ok(Some(item))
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

    fn entry(&mut self) -> Result<(EntryKey<'a>, ValueRef<'a>), ShapeError> {
        let parent = self.parent;
        match self.kind {
            EntryKind::Map { key, value } => {
                let key = parent.child(Place::Node(key), &mut self.rest)?;
                let value = parent.child(Place::Node(value), &mut self.rest)?;
                Ok((EntryKey::Value(key), value))
            }
            EntryKind::Components => {
                let raw = parent.var_int(&mut self.rest)?;
                let (component, value) = parent.component_child(raw, &mut self.rest)?;
                Ok((EntryKey::Component(component), value))
            }
            EntryKind::Predicates => {
                let predicate = parent.boolean(&mut self.rest)?;
                let id =
                    u16::try_from(parent.var_int(&mut self.rest)?).map_err(|_| parent.bad())?;
                if predicate {
                    let value = parent.predicate_child(id, &mut self.rest)?;
                    return Ok((EntryKey::Predicate(id), value));
                }
                let value = parent.child(Place::Nbt, &mut self.rest)?;
                Ok((EntryKey::Component(ComponentType(id)), value))
            }
        }
    }

    fn same(self, other: Entries<'_>) -> Result<bool, ShapeError> {
        if self.distinct()? != other.distinct()? {
            return Ok(false);
        }
        for (index, entry) in self.enumerate() {
            let (key, value) = entry?;
            if self.shadowed(index, key)? {
                continue;
            }
            let Some(other_value) = other.last_of(key)? else {
                return Ok(false);
            };
            if !ValueView::walk(value, other_value)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn distinct(self) -> Result<usize, ShapeError> {
        let mut count: usize = 0;
        for (index, entry) in self.enumerate() {
            let (key, _) = entry?;
            if !self.shadowed(index, key)? {
                count = count.saturating_add(1);
            }
        }
        Ok(count)
    }

    fn shadowed(self, index: usize, key: EntryKey<'_>) -> Result<bool, ShapeError> {
        for candidate in self.skip(index.saturating_add(1)) {
            let (later, _) = candidate?;
            if Self::same_key(key, later)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn last_of(self, key: EntryKey<'_>) -> Result<Option<ValueRef<'a>>, ShapeError> {
        let mut found = None;
        for candidate in self {
            let (other_key, value) = candidate?;
            if Self::same_key(key, other_key)? {
                found = Some(value);
            }
        }
        Ok(found)
    }

    fn same_key(left: EntryKey<'_>, right: EntryKey<'_>) -> Result<bool, ShapeError> {
        Ok(match (left, right) {
            (EntryKey::Value(left), EntryKey::Value(right)) => ValueView::walk(left, right)?,
            (EntryKey::Component(left), EntryKey::Component(right)) => left == right,
            (EntryKey::Predicate(left), EntryKey::Predicate(right)) => left == right,
            _ => false,
        })
    }
}

impl<'a> Iterator for Entries<'a> {
    type Item = Result<(EntryKey<'a>, ValueRef<'a>), ShapeError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.remaining = self.remaining.checked_sub(1)?;
        let entry = self.entry();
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

    fn same(self, other: Ids<'_>) -> Result<bool, ShapeError> {
        if self.len() != other.len() {
            return Ok(false);
        }
        for (left, right) in self.zip(other) {
            if left? != right? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn same_set(self, other: Ids<'_>) -> Result<bool, ShapeError> {
        if self.len() != other.len() {
            return Ok(false);
        }
        for removal in self {
            let removal = removal?;
            let mut found = false;
            for candidate in other {
                found |= candidate? == removal;
            }
            if !found {
                return Ok(false);
            }
        }
        Ok(true)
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

    fn default(&self, index: u8) -> Result<&'a [u8], ShapeError> {
        let field = self
            .fields
            .get(usize::from(index))
            .ok_or(self.value.bad())?;
        match field.default {
            FieldDefault::Absent => Ok(&[0]),
            FieldDefault::Constant(bytes) => Ok(bytes),
            FieldDefault::Field(other) if other < index => Ok(self.field(other)?.bytes()),
            FieldDefault::Field(_) => Err(self.value.bad()),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Fields<'a> {
    record: Record<'a>,
    values: Elements<'a>,
    index: u8,
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<FieldRef<'a>, ShapeError>;

    fn next(&mut self) -> Option<Self::Item> {
        let value = self.values.next()?;
        let item = value.and_then(|value| {
            Ok(FieldRef {
                index: self.index,
                value,
                default: self.record.default(self.index)?,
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
    fn read(cursor: &ValueRef<'a>, input: &mut &'a [u8]) -> Result<Self, ShapeError> {
        let item = cursor.var_int(input)?;
        let count = cursor.var_int(input)?;
        let values = cursor.count(input)?;
        let removals = cursor.count(input)?;
        let here = cursor.at(Place::Stack, cursor.bytes());
        let removal_ids = Entries::new(here, EntryKind::Components, values, input).rest()?;
        Ok(Self {
            parent: here,
            item,
            count,
            values,
            removals,
            rest: input,
            removal_ids,
        })
    }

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

    fn same(&self, other: &StackRef<'_>) -> Result<bool, ShapeError> {
        if self.item != other.item || self.count != other.count {
            return Ok(false);
        }
        if !self.values().same(other.values())? {
            return Ok(false);
        }
        self.removals().same_set(other.removals())
    }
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
            let right = f32::from_be_bytes(take_array(right)?);
            Some(Leaf::float_key(left) == Leaf::float_key(right))
        }
        NBT_DOUBLE => {
            let left = f64::from_be_bytes(take_array(left)?);
            let right = f64::from_be_bytes(take_array(right)?);
            Some(Leaf::double_key(left) == Leaf::double_key(right))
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
    root: RootId,
}

impl<'t> ValueSplit<'t> {
    pub(crate) fn new(table: ShapeTable<'t>, root: RootId) -> Self {
        Self { table, root }
    }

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

pub(crate) fn split_compound<'a>(
    input: &mut &'a [u8],
    bad: ShapeError,
) -> Result<&'a [u8], ShapeError> {
    match input.first() {
        Some(&COMPOUND_TAG) => split_nbt(input, bad),
        Some(_) => Err(bad),
        None => Err(ShapeError::UnexpectedEnd),
    }
}

const COMPOUND_TAG: u8 = 10;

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
