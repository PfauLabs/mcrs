use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::ErrorKind;
use mcrs_minecraft_wire::VarInt;

use crate::name_lookup::NameLookup;
use crate::name_table::NameTable;
use crate::shape::Field;
use crate::shape::FieldDefault;
use crate::shape::Held;
use crate::shape::NodeId;
use crate::shape::OutOfRange;
use crate::shape::Root;
use crate::shape::Roots;
use crate::shape::Shape;
use crate::shape::Tag;
use crate::shape_error::ShapeError;
use crate::tape;
use crate::wire_writer::WireWriter;
use crate::wire_writer::read_var_int;

const BYTE_MAX: i32 = 255;

#[derive(Clone, Copy)]
pub(crate) struct Earlier {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) count: i32,
}

pub(crate) struct ValueReader<'t, L> {
    nodes: &'t [Shape],
    components: &'t [Root],
    component: ComponentType,
    names: &'t L,
}

impl<L> Clone for ValueReader<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for ValueReader<'_, L> {}

impl<'t, L: NameLookup> ValueReader<'t, L> {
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

    fn writer(self) -> WireWriter<'t, L> {
        WireWriter::new(self.nodes, self.components, self.component, self.names)
    }

    pub(crate) fn value(
        self,
        node: NodeId,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let shape = self.nodes.get(usize::from(node.0)).ok_or(self.bad())?;
        match shape {
            Shape::Optional(item) => self.optional(*item, input, output),
            Shape::EntryOrInline {
                registry, inline, ..
            } => self.entry_or_inline(*registry, *inline, input, output),
            Shape::Choice { tag, cases, .. } => self.choice(*tag, cases, input, output),
            Shape::Stack => self.stack(input, output),
            Shape::List { item, .. } => {
                let count = self.var_int(input, output)?;
                self.repeat(*item, count, input, output)
            }
            Shape::Repeat { item, count, .. } => {
                let count = i32::try_from(*count).map_err(|_| self.bad())?;
                self.repeat(*item, count, input, output)
            }
            Shape::Record { fields, .. } => self.record(fields, input, output),
            Shape::Set { item } => self.set(*item, input, output),
            Shape::Multimap { item, key, .. } => self.multimap(*item, *key, input, output),
            Shape::Map { key, value } => self.map(*key, *value, input, output),
            Shape::KeyedMap { roots, .. } => self.keyed_map(*roots, input, output),
            Shape::Slots { .. } => self.slots(input, output),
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
            | Shape::SavedNbt(_) => self.leaf(shape, input, output),
        }
    }

    fn leaf(
        self,
        shape: &Shape,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        match shape {
            Shape::Unit => Ok(()),
            Shape::Bool => self.boolean(input, output).map(drop),
            Shape::Byte(form) => self.byte(*form, input, output),
            Shape::Int { .. } | Shape::Word(_) => self.var_int(input, output).map(drop),
            Shape::Entry(table) => self.entry(*table, input, output),
            Shape::FixedInt(_) | Shape::Float(_) => self.bytes(input, 4, output),
            Shape::Long | Shape::Double => self.bytes(input, 8, output),
            Shape::String { .. } | Shape::Name => self.string(input, output).map(drop),
            Shape::Text => self.text(input, output),
            Shape::Nbt(_) | Shape::SavedNbt(_) => self.nbt(input, output),
            Shape::TypedNbt(table) => {
                self.entry(*table, input, output)?;
                self.nbt(input, output)
            }
            Shape::EntrySet(table) => self.entry_set(*table, input, output),
            Shape::Position => self.position(input, output),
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

    fn byte(
        self,
        form: OutOfRange,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let byte = read_var_int(input, self.bad())?;
        let byte = match form {
            OutOfRange::Error if !(0..=BYTE_MAX).contains(&byte) => return Err(self.bad()),
            OutOfRange::Error => byte,
            OutOfRange::Clamp => byte.clamp(0, BYTE_MAX),
        };
        self.put_var_int(byte, output)
    }

    fn entry(
        self,
        table: NameTable,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let id = self.var_int(input, output)?;
        self.known(table, id)
    }

    fn known(self, table: NameTable, id: i32) -> Result<(), ShapeError> {
        let named = u16::try_from(id)
            .ok()
            .and_then(|id| self.names.name(table, id))
            .is_some();
        if named {
            return Ok(());
        }
        Err(ShapeError::UnknownEntry {
            component: self.component,
            table,
        })
    }

    fn optional(
        self,
        item: NodeId,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        if self.boolean(input, output)? {
            self.value(item, input, output)?;
        }
        Ok(())
    }

    fn entry_or_inline(
        self,
        table: NameTable,
        inline: Option<NodeId>,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        match (self.var_int(input, output)?, inline) {
            (0, Some(inline)) => self.value(inline, input, output),
            (id, _) if id > 0 => self.known(table, id.saturating_sub(1)),
            _ => Err(self.bad()),
        }
    }

    fn choice(
        self,
        tag: Tag,
        cases: &[NodeId],
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let index = match tag {
            Tag::Bool => usize::from(self.boolean(input, output)?),
            Tag::Entry { registry, .. } => {
                let id = self.var_int(input, output)?;
                self.known(registry, id)?;
                usize::try_from(id).map_err(|_| self.bad())?
            }
            Tag::Word { .. } => {
                usize::try_from(self.var_int(input, output)?).map_err(|_| self.bad())?
            }
        };
        let case = cases.get(index).ok_or(self.bad())?;
        self.value(*case, input, output)
    }

    fn repeat(
        self,
        item: NodeId,
        count: i32,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        for _ in 0..count {
            self.value(item, input, output)?;
        }
        Ok(())
    }

    fn record(
        self,
        fields: &[Field],
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let record = output.len();
        for (index, field) in fields.iter().enumerate() {
            self.field(fields, index, field, record, input, output)?;
        }
        Ok(())
    }

    fn field(
        self,
        fields: &[Field],
        index: usize,
        field: &Field,
        record: usize,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let start = output.len();
        match self.writer().defaulted_item(field) {
            Some(item) => {
                if self.present(input)? {
                    self.value(item, input, output)?;
                } else {
                    self.default(fields, index, record, output)?;
                }
            }
            None => self.value(field.shape, input, output)?,
        }
        if field.held == Held::Yes {
            return Ok(());
        }
        output.truncate(start);
        match (field.default, self.nodes.get(usize::from(field.shape.0))) {
            (FieldDefault::Absent, Some(Shape::Optional(_))) => {
                output.push(0);
                Ok(())
            }
            (FieldDefault::Absent, _) => Err(self.bad()),
            _ => self.default(fields, index, record, output),
        }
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
                let range = self
                    .writer()
                    .field_range(fields, usize::from(other), bytes)?;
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

    fn set(self, item: NodeId, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let count_at = output.len();
        let count = self.var_int(input, output)?;
        let items = output.len();
        let mut kept = 0;
        for _ in 0..count {
            let element = output.len();
            self.value(item, input, output)?;
            let earlier = Earlier {
                start: items,
                end: element,
                count: kept,
            };
            if self.contains(item, earlier, output)? {
                output.truncate(element);
            } else {
                kept = kept.saturating_add(1);
            }
        }
        self.recount(count_at, items, kept, output)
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
            if self.writer().split(item, &mut rest)? == new {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn multimap(
        self,
        item: NodeId,
        key: u8,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let count = self.var_int(input, output)?;
        let items = output.len();
        self.repeat(item, count, input, output)?;
        self.group_all(item, key, items, output)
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
        let record = self.writer().split(item, &mut rest)?;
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
        let range = self.writer().field_range(fields, key, record)?;
        record.get(range).ok_or(self.bad())
    }

    fn map(
        self,
        key: NodeId,
        value: NodeId,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        for _ in 0..self.var_int(input, output)? {
            self.value(key, input, output)?;
            self.value(value, input, output)?;
        }
        Ok(())
    }

    fn keyed_map(
        self,
        roots: Roots,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        for _ in 0..self.var_int(input, output)? {
            match roots {
                Roots::Component => self.component_value(input, output)?,
                Roots::Predicate => {
                    self.boolean(input, output)?;
                    self.var_int(input, output)?;
                    self.nbt(input, output)?;
                }
            }
        }
        Ok(())
    }

    fn slots(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let count_at = output.len();
        let count = self.var_int(input, output)?;
        let slots = output.len();
        let mut kept = 0;
        let mut end = slots;
        for slot in 1..=count {
            if self.boolean(input, output)? {
                self.stack(input, output)?;
                kept = slot;
                end = output.len();
            }
        }
        output.truncate(end);
        self.recount(count_at, slots, kept, output)
    }

    fn recount(
        self,
        count_at: usize,
        items: usize,
        count: i32,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let end = output.len();
        self.put_var_int(count, output)?;
        let size = output.len().saturating_sub(end);
        output
            .get_mut(count_at..)
            .ok_or(self.bad())?
            .rotate_right(size);
        let old = count_at.saturating_add(size)..items.saturating_add(size);
        let removed = old.len();
        output
            .get_mut(old.start..)
            .filter(|tail| tail.len() >= removed)
            .ok_or(self.bad())?
            .rotate_left(removed);
        output.truncate(output.len().saturating_sub(removed));
        Ok(())
    }

    fn stack(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        self.entry(NameTable::Item, input, output)?;
        self.var_int(input, output)?;
        let values = self.var_int(input, output)?;
        let removals = self.var_int(input, output)?;
        for _ in 0..values {
            self.component_value(input, output)?;
        }
        for _ in 0..removals {
            self.var_int(input, output)?;
        }
        Ok(())
    }

    fn component_value(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let raw = self.var_int(input, output)?;
        let component = u16::try_from(raw)
            .ok()
            .map(ComponentType)
            .ok_or(ShapeError::UnknownComponentType(raw))?;
        let root = self
            .components
            .get(usize::from(component.0))
            .ok_or(ShapeError::UnknownComponentType(raw))?;
        self.of(component).value(root.node, input, output)
    }

    fn entry_set(
        self,
        table: NameTable,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        match self.var_int(input, output)? {
            0 => self.tag(table, input, output),
            size if size > 0 => {
                for _ in 1..size {
                    self.entry(table, input, output)?;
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
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let length = usize::try_from(read_var_int(input, self.bad())?).map_err(|_| self.bad())?;
        let (text, rest) = input
            .split_at_checked(length)
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        let unknown = ShapeError::UnknownTag {
            component: self.component,
            table,
        };
        let name = core::str::from_utf8(text).map_err(|_| self.bad())?;
        let name = ResourceLocation::read(name).map_err(|_| self.bad())?;
        let id = self.names.tag_id(table, name).ok_or(unknown)?;
        self.put_var_int(i32::from(id), output)
    }

    fn var_int(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<i32, ShapeError> {
        let value = read_var_int(input, self.bad())?;
        self.put_var_int(value, output)?;
        Ok(value)
    }

    fn put_var_int(self, value: i32, output: &mut Vec<u8>) -> Result<(), ShapeError> {
        VarInt(value).encode(&mut *output).map_err(|_| self.bad())
    }

    fn boolean(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<bool, ShapeError> {
        let present = self.present(input)?;
        output.push(u8::from(present));
        Ok(present)
    }

    fn present(self, input: &mut &[u8]) -> Result<bool, ShapeError> {
        let (byte, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        match byte {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(self.bad()),
        }
    }

    fn position(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let (bytes, rest) = input
            .split_first_chunk::<8>()
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        let packed = i64::from_be_bytes(*bytes);
        let x = packed >> 38;
        let y = packed.wrapping_shl(52) >> 52;
        let z = packed.wrapping_shl(26) >> 38;
        for coordinate in [x, y, z] {
            let coordinate = i32::try_from(coordinate).map_err(|_| self.bad())?;
            self.put_var_int(coordinate, output)?;
        }
        Ok(())
    }

    fn bytes(
        self,
        input: &mut &[u8],
        count: usize,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let (bytes, rest) = input
            .split_at_checked(count)
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        output.extend_from_slice(bytes);
        Ok(())
    }

    fn string(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let length = self.var_int(input, output)?;
        let length = usize::try_from(length).map_err(|_| self.bad())?;
        self.bytes(input, length, output)
    }

    fn text(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let mut tag =
            mcrs_minecraft_nbt::split_wire(input).map_err(|error| match error.kind() {
                ErrorKind::UnexpectedEnd => ShapeError::UnexpectedEnd,
                _ => self.bad(),
            })?;
        let text: Text = mcrs_minecraft_nbt::without_nbt_budget(|| Text::decode(&mut tag))
            .map_err(|_| self.bad())?;
        tape::record(&text, output).map_err(|_| self.bad())
    }

    fn nbt(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let tag = mcrs_minecraft_nbt::split_wire(input).map_err(|error| match error.kind() {
            ErrorKind::UnexpectedEnd => ShapeError::UnexpectedEnd,
            _ => self.bad(),
        })?;
        output.extend_from_slice(tag);
        Ok(())
    }
}
