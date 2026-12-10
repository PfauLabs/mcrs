use alloc::vec::Vec;
use core::ops::Range;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::ErrorKind;
use mcrs_minecraft_wire::VarInt;

use crate::shape::Field;
use crate::shape::FieldDefault;
use crate::shape::NodeId;
use crate::shape::Number;
use crate::shape::Root;
use crate::shape::Roots;
use crate::shape::Shape;
use crate::shape::Tag;
use crate::shape_error::ShapeError;
use crate::tape;

#[derive(Clone, Copy)]
pub(crate) struct Earlier {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) count: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct ValueSplit<'t> {
    nodes: &'t [Shape],
    components: &'t [Root],
    predicates: &'t [NodeId],
    component: ComponentType,
}

impl<'t> ValueSplit<'t> {
    pub(crate) fn new(
        nodes: &'t [Shape],
        components: &'t [Root],
        predicates: &'t [NodeId],
        component: ComponentType,
    ) -> Self {
        Self {
            nodes,
            components,
            predicates,
            component,
        }
    }

    fn of(self, component: ComponentType) -> Self {
        Self { component, ..self }
    }

    fn bad(self) -> ShapeError {
        ShapeError::BadShape(self.component)
    }

    pub(crate) fn predicate_root(self, id: i32) -> Result<NodeId, ShapeError> {
        usize::try_from(id)
            .ok()
            .and_then(|id| self.predicates.get(id))
            .copied()
            .ok_or(self.bad())
    }

    pub(crate) fn split<'a>(
        self,
        node: NodeId,
        input: &mut &'a [u8],
    ) -> Result<&'a [u8], ShapeError> {
        let start = *input;
        self.value(node, input)?;
        let used = start.len().saturating_sub(input.len());
        start.get(..used).ok_or(self.bad())
    }

    pub(crate) fn split_stack<'a>(self, input: &mut &'a [u8]) -> Result<&'a [u8], ShapeError> {
        let start = *input;
        self.stack(input)?;
        let used = start.len().saturating_sub(input.len());
        start.get(..used).ok_or(self.bad())
    }

    pub(crate) fn defaulted_item(self, field: &Field) -> Option<NodeId> {
        match (field.default, self.nodes.get(usize::from(field.shape.0))) {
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
        let Some(Shape::Record { fields, .. }) = self.nodes.get(usize::from(item.0)) else {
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
        let shape = self.nodes.get(usize::from(node.0)).ok_or(self.bad())?;
        match shape {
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
            .components
            .get(usize::from(component.0))
            .ok_or(ShapeError::UnknownComponentType(raw))?;
        self.of(component).value(root.node, input)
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
