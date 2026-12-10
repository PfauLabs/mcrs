use alloc::vec::Vec;
use core::ops::Range;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::ErrorKind;
use mcrs_minecraft_wire::VarInt;

use crate::name_lookup::NameLookup;
use crate::name_table::NameTable;
use crate::shape::Field;
use crate::shape::FieldDefault;
use crate::shape::NodeId;
use crate::shape::Root;
use crate::shape::Roots;
use crate::shape::Shape;
use crate::shape::Tag;
use crate::shape_error::ShapeError;
use crate::tape;
use crate::tape::Tape;

pub(crate) enum WireSink<'o> {
    Bytes(&'o mut Vec<u8>),
    Skip,
}

impl WireSink<'_> {
    fn put(&mut self, bytes: &[u8]) {
        if let Self::Bytes(output) = self {
            output.extend_from_slice(bytes);
        }
    }

    fn put_var_int(&mut self, value: i32) -> Result<(), ShapeError> {
        match self {
            Self::Bytes(output) => VarInt(value)
                .encode(&mut **output)
                .map_err(|_| ShapeError::Malformed),
            Self::Skip => Ok(()),
        }
    }
}

const HORIZONTAL_MIN: i32 = -33_554_432;
const HORIZONTAL_MAX: i32 = 33_554_431;
const VERTICAL_MIN: i32 = -2048;
const VERTICAL_MAX: i32 = 2047;

pub(crate) struct WireWriter<'t, L> {
    nodes: &'t [Shape],
    components: &'t [Root],
    component: ComponentType,
    names: &'t L,
}

impl<L> Clone for WireWriter<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for WireWriter<'_, L> {}

impl<'t, L: NameLookup> WireWriter<'t, L> {
    pub(crate) fn new(
        nodes: &'t [Shape],
        components: &'t [Root],
        component: ComponentType,
        names: &'t L,
    ) -> Self {
        Self {
            nodes,
            components,
            component,
            names,
        }
    }

    fn of(self, component: ComponentType) -> Self {
        Self { component, ..self }
    }

    fn bad(self) -> ShapeError {
        ShapeError::BadShape(self.component)
    }

    pub(crate) fn value(
        self,
        node: NodeId,
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        let shape = self.nodes.get(usize::from(node.0)).ok_or(self.bad())?;
        match shape {
            Shape::Optional(item) => self.optional(*item, input, sink),
            Shape::EntryOrInline { inline, .. } => self.entry_or_inline(*inline, input, sink),
            Shape::Choice { tag, cases, .. } => self.choice(*tag, cases, input, sink),
            Shape::Stack => self.stack(input, sink),
            Shape::List { item, .. } | Shape::Set { item } | Shape::Multimap { item, .. } => {
                let count = self.var_int(input, sink)?;
                self.repeat(*item, count, input, sink)
            }
            Shape::Repeat { item, count, .. } => {
                let count = i32::try_from(*count).map_err(|_| self.bad())?;
                self.repeat(*item, count, input, sink)
            }
            Shape::Record { fields, .. } => self.record(fields, input, sink),
            Shape::Map { key, value } => self.map(*key, *value, input, sink),
            Shape::KeyedMap { roots, .. } => self.keyed_map(*roots, input, sink),
            Shape::Slots { .. } => self.slots(input, sink),
            Shape::Unit
            | Shape::Bool
            | Shape::Byte(_)
            | Shape::Int { .. }
            | Shape::FixedInt(_)
            | Shape::Long
            | Shape::Float(_)
            | Shape::Double
            | Shape::String { .. }
            | Shape::Name
            | Shape::Entry(_)
            | Shape::Word(_)
            | Shape::Text
            | Shape::Nbt(_)
            | Shape::Position
            | Shape::Bounds(_)
            | Shape::EntrySet(_)
            | Shape::TypedNbt(_)
            | Shape::SavedNbt(_) => self.leaf(shape, input, sink),
        }
    }

    fn leaf(
        self,
        shape: &Shape,
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        match shape {
            Shape::Unit => Ok(()),
            Shape::Bool => self.boolean(input, sink).map(drop),
            Shape::Byte(_) | Shape::Int { .. } | Shape::Entry(_) | Shape::Word(_) => {
                self.var_int(input, sink).map(drop)
            }
            Shape::FixedInt(_) | Shape::Float(_) => self.bytes(input, 4, sink),
            Shape::Long | Shape::Double => self.bytes(input, 8, sink),
            Shape::String { .. } | Shape::Name => self.string(input, sink),
            Shape::Text => self.text(input, sink),
            Shape::Nbt(_) | Shape::SavedNbt(_) => self.nbt(input, sink),
            Shape::TypedNbt(_) => {
                self.var_int(input, sink)?;
                self.nbt(input, sink)
            }
            Shape::EntrySet(table) => self.entry_set(*table, input, sink),
            Shape::Position => self.position(input, sink),
            Shape::Bounds(_)
            | Shape::Optional(_)
            | Shape::List { .. }
            | Shape::Repeat { .. }
            | Shape::Record { .. }
            | Shape::Set { .. }
            | Shape::Map { .. }
            | Shape::Multimap { .. }
            | Shape::KeyedMap { .. }
            | Shape::EntryOrInline { .. }
            | Shape::Choice { .. }
            | Shape::Stack
            | Shape::Slots { .. } => Err(self.bad()),
        }
    }

    fn optional(
        self,
        item: NodeId,
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        if self.boolean(input, sink)? {
            self.value(item, input, sink)?;
        }
        Ok(())
    }

    fn entry_or_inline(
        self,
        inline: Option<NodeId>,
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        match (self.var_int(input, sink)?, inline) {
            (0, Some(inline)) => self.value(inline, input, sink),
            (id, _) if id > 0 => Ok(()),
            _ => Err(self.bad()),
        }
    }

    fn choice(
        self,
        tag: Tag,
        cases: &[NodeId],
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        let index = match tag {
            Tag::Bool => usize::from(self.boolean(input, sink)?),
            Tag::Entry { .. } | Tag::Word { .. } => {
                usize::try_from(self.var_int(input, sink)?).map_err(|_| self.bad())?
            }
        };
        let case = cases.get(index).ok_or(self.bad())?;
        self.value(*case, input, sink)
    }

    fn repeat(
        self,
        item: NodeId,
        count: i32,
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        for _ in 0..count {
            self.value(item, input, sink)?;
        }
        Ok(())
    }

    fn record(
        self,
        fields: &[Field],
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        let record = *input;
        for (index, field) in fields.iter().enumerate() {
            match self.defaulted_item(field) {
                Some(item) => self.defaulted(fields, index, item, record, input, sink)?,
                None => self.value(field.shape, input, sink)?,
            }
        }
        Ok(())
    }

    fn defaulted(
        self,
        fields: &[Field],
        index: usize,
        item: NodeId,
        record: &[u8],
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        let value = self.split(item, input)?;
        let default = match fields.get(index).map(|field| field.default) {
            Some(FieldDefault::Constant(bytes)) => bytes,
            Some(FieldDefault::Field(other)) if usize::from(other) < index => {
                let range = self.field_range(fields, usize::from(other), record)?;
                record.get(range).ok_or(self.bad())?
            }
            _ => return Err(self.bad()),
        };
        if value == default {
            sink.put(&[0]);
            return Ok(());
        }
        sink.put(&[1]);
        self.value(item, &mut &value[..], sink)
    }

    pub(crate) fn defaulted_item(self, field: &Field) -> Option<NodeId> {
        match (field.default, self.nodes.get(usize::from(field.shape.0))) {
            (FieldDefault::Constant(_) | FieldDefault::Field(_), Some(Shape::Optional(item))) => {
                Some(*item)
            }
            _ => None,
        }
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

    fn value_node(self, field: &Field) -> NodeId {
        self.defaulted_item(field).unwrap_or(field.shape)
    }

    pub(crate) fn split<'a>(
        self,
        node: NodeId,
        input: &mut &'a [u8],
    ) -> Result<&'a [u8], ShapeError> {
        let start = *input;
        self.value(node, input, &mut WireSink::Skip)?;
        let used = start.len().saturating_sub(input.len());
        start.get(..used).ok_or(self.bad())
    }

    pub(crate) fn split_stack<'a>(self, input: &mut &'a [u8]) -> Result<&'a [u8], ShapeError> {
        let start = *input;
        self.stack(input, &mut WireSink::Skip)?;
        let used = start.len().saturating_sub(input.len());
        start.get(..used).ok_or(self.bad())
    }

    fn map(
        self,
        key: NodeId,
        value: NodeId,
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        for _ in 0..self.var_int(input, sink)? {
            self.value(key, input, sink)?;
            self.value(value, input, sink)?;
        }
        Ok(())
    }

    fn keyed_map(
        self,
        roots: Roots,
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        for _ in 0..self.var_int(input, sink)? {
            match roots {
                Roots::Component => self.component_value(input, sink)?,
                Roots::Predicate => {
                    self.boolean(input, sink)?;
                    self.var_int(input, sink)?;
                    self.nbt(input, sink)?;
                }
            }
        }
        Ok(())
    }

    fn slots(self, input: &mut &[u8], sink: &mut WireSink<'_>) -> Result<(), ShapeError> {
        for _ in 0..self.var_int(input, sink)? {
            if self.boolean(input, sink)? {
                self.stack(input, sink)?;
            }
        }
        Ok(())
    }

    fn stack(self, input: &mut &[u8], sink: &mut WireSink<'_>) -> Result<(), ShapeError> {
        self.var_int(input, sink)?;
        self.var_int(input, sink)?;
        let values = self.var_int(input, sink)?;
        let removals = self.var_int(input, sink)?;
        for _ in 0..values {
            self.component_value(input, sink)?;
        }
        for _ in 0..removals {
            self.var_int(input, sink)?;
        }
        Ok(())
    }

    fn component_value(self, input: &mut &[u8], sink: &mut WireSink<'_>) -> Result<(), ShapeError> {
        let raw = self.var_int(input, sink)?;
        let component = u16::try_from(raw)
            .ok()
            .map(ComponentType)
            .ok_or(ShapeError::UnknownComponentType(raw))?;
        let root = self
            .components
            .get(usize::from(component.0))
            .ok_or(ShapeError::UnknownComponentType(raw))?;
        self.of(component).value(root.node, input, sink)
    }

    fn entry_set(
        self,
        table: NameTable,
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        match self.var_int(input, sink)? {
            0 => self.tag(table, input, sink),
            size if size > 0 => {
                for _ in 1..size {
                    self.var_int(input, sink)?;
                }
                Ok(())
            }
            _ => Err(self.bad()),
        }
    }

    fn tag(
        self,
        table: NameTable,
        input: &mut &[u8],
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        let id = read_var_int(input, self.bad())?;
        let WireSink::Bytes(output) = sink else {
            return Ok(());
        };
        let unknown = ShapeError::UnknownTag {
            component: self.component,
            table,
        };
        let name = u16::try_from(id)
            .ok()
            .and_then(|id| self.names.tag_name(table, id))
            .ok_or(unknown)?;
        let length = name
            .namespace()
            .len()
            .saturating_add(1)
            .saturating_add(name.path().len());
        let length = i32::try_from(length).map_err(|_| self.bad())?;
        VarInt(length)
            .encode(&mut **output)
            .map_err(|_| self.bad())?;
        output.extend_from_slice(name.namespace().as_bytes());
        output.push(b':');
        output.extend_from_slice(name.path().as_bytes());
        Ok(())
    }

    fn var_int(self, input: &mut &[u8], sink: &mut WireSink<'_>) -> Result<i32, ShapeError> {
        let value = read_var_int(input, self.bad())?;
        sink.put_var_int(value)?;
        Ok(value)
    }

    fn boolean(self, input: &mut &[u8], sink: &mut WireSink<'_>) -> Result<bool, ShapeError> {
        let (byte, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        sink.put(&[*byte]);
        match byte {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(self.bad()),
        }
    }

    fn position(self, input: &mut &[u8], sink: &mut WireSink<'_>) -> Result<(), ShapeError> {
        let x = read_var_int(input, self.bad())?;
        let y = read_var_int(input, self.bad())?;
        let z = read_var_int(input, self.bad())?;
        if !(HORIZONTAL_MIN..=HORIZONTAL_MAX).contains(&x)
            || !(HORIZONTAL_MIN..=HORIZONTAL_MAX).contains(&z)
            || !(VERTICAL_MIN..=VERTICAL_MAX).contains(&y)
        {
            return Err(self.bad());
        }
        let packed = ((i64::from(x) & 0x03ff_ffff) << 38)
            | ((i64::from(z) & 0x03ff_ffff) << 12)
            | (i64::from(y) & 0x0fff);
        sink.put(&packed.to_be_bytes());
        Ok(())
    }

    fn bytes(
        self,
        input: &mut &[u8],
        count: usize,
        sink: &mut WireSink<'_>,
    ) -> Result<(), ShapeError> {
        let (bytes, rest) = input
            .split_at_checked(count)
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        sink.put(bytes);
        Ok(())
    }

    fn string(self, input: &mut &[u8], sink: &mut WireSink<'_>) -> Result<(), ShapeError> {
        let length = self.var_int(input, sink)?;
        let length = usize::try_from(length).map_err(|_| self.bad())?;
        self.bytes(input, length, sink)
    }

    fn text(self, input: &mut &[u8], sink: &mut WireSink<'_>) -> Result<(), ShapeError> {
        let value = tape::split(input).ok_or(self.bad())?;
        if let WireSink::Bytes(output) = sink {
            mcrs_minecraft_nbt_serde::encode_wire_bytes(&Tape(value), output)
                .map_err(|_| self.bad())?;
        }
        Ok(())
    }

    fn nbt(self, input: &mut &[u8], sink: &mut WireSink<'_>) -> Result<(), ShapeError> {
        let tag = mcrs_minecraft_nbt::split_wire(input).map_err(|error| match error.kind() {
            ErrorKind::UnexpectedEnd => ShapeError::UnexpectedEnd,
            _ => self.bad(),
        })?;
        sink.put(tag);
        Ok(())
    }
}

pub(crate) fn read_var_int(input: &mut &[u8], bad: ShapeError) -> Result<i32, ShapeError> {
    VarInt::decode(input)
        .map(|VarInt(value)| value)
        .map_err(|error| match error.kind() {
            ErrorKind::UnexpectedEnd => ShapeError::UnexpectedEnd,
            _ => bad,
        })
}
