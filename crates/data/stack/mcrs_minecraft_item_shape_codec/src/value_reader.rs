use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;
use serde::de::DeserializeSeed;

use crate::saved_seed::SavedSeed;
use crate::saved_seed::check_events;
use crate::stack_key::MAX_COUNT;
use crate::written::Earlier;
use crate::written::Written;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::FieldDefault;
use mcrs_minecraft_item_shape::Held;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NbtForm;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::OutOfRange;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::Roots;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::Tag;
use mcrs_minecraft_item_shape::TextTape;
use mcrs_minecraft_item_shape::ValueSplit;
use mcrs_minecraft_item_shape::Wire;
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_shape::{IdNames, NameIds};

const BYTE_MAX: i32 = 255;

pub fn read_wire<L: NameIds + IdNames>(
    table: &ShapeTable<'_>,
    component: ComponentType,
    input: &mut &[u8],
    value_level: u32,
    names: &L,
    value: &mut Vec<u8>,
) -> Result<(), ShapeError> {
    let mut checked = table.check(component, input, value_level)?;
    let root = table.root(component)?;
    value
        .try_reserve(checked.len())
        .map_err(|_| ShapeError::Malformed)?;
    let start = value.len();
    let read = mcrs_minecraft_nbt::without_nbt_budget(|| {
        ValueReader::new(*table, component, names).value(root.node, &mut checked, value)
    });
    match read {
        Ok(()) if checked.is_empty() => Ok(()),
        Ok(()) => {
            value.truncate(start);
            Err(ShapeError::BadShape(component))
        }
        Err(error) => {
            value.truncate(start);
            Err(error)
        }
    }
}

pub(crate) struct ValueReader<'t, L> {
    table: ShapeTable<'t>,
    root: RootId,
    names: &'t L,
}

impl<L> Clone for ValueReader<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for ValueReader<'_, L> {}

impl<'t, L: NameIds + IdNames> ValueReader<'t, L> {
    fn new(table: ShapeTable<'t>, component: ComponentType, names: &'t L) -> Self {
        Self {
            table,
            root: RootId::Component(component),
            names,
        }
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

    fn splitter(self) -> ValueSplit<'t> {
        ValueSplit::new(self.table, self.root)
    }

    fn written(self) -> Written<'t> {
        Written::new(self.table, self.root)
    }

    fn value(
        self,
        node: NodeId,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let shape = self.table.node(node).ok_or(self.bad())?;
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
            | Shape::TagName
            | Shape::Entry(_)
            | Shape::Word(_)
            | Shape::Text
            | Shape::Nbt(_)
            | Shape::Position
            | Shape::Bounds(_)
            | Shape::EntrySet(_)
            | Shape::TypedNbt(_)
            | Shape::SavedNbt(_)
            | Shape::WireStack(_) => self.leaf(shape, input, output),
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
            Shape::Int { min, max, wire } => {
                let int = self.var_int(input, output)?;
                match wire {
                    Wire::Checked if !(*min..=*max).contains(&int) => Err(self.bad()),
                    Wire::Checked | Wire::Unchecked => Ok(()),
                }
            }
            Shape::Word(_) => self.var_int(input, output).map(drop),
            Shape::Entry(table) => self.entry(*table, input, output),
            Shape::FixedInt(_) | Shape::Float(_) => self.bytes(input, 4, output),
            Shape::Long | Shape::Double => self.bytes(input, 8, output),
            Shape::String { .. } | Shape::Name | Shape::TagName => {
                self.string(input, output).map(drop)
            }
            Shape::Text => self.text(input, output),
            Shape::Nbt(NbtForm::Compound) => self.compound(input, output),
            Shape::Nbt(_) => self.nbt(input, output),
            Shape::SavedNbt(item) => self.saved_nbt(*item, input, output),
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
            | Shape::WireStack(_)
            | Shape::Slots { .. } => Err(self.bad()),
        }
    }

    fn byte(
        self,
        form: OutOfRange,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let byte = self.splitter().var_int(input)?;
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
        Err(ShapeError::unknown_entry(self.root, table))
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
        if field.held == Held::No {
            let start = output.len();
            self.skip(field.shape, input, output)?;
            output.truncate(start);
            return self.absent(fields, index, field, record, output);
        }
        match self.splitter().defaulted_item(field) {
            Some(item) => {
                if self.present(input)? {
                    self.value(item, input, output)?;
                } else {
                    self.written().default(fields, index, record, output)?;
                }
            }
            None => self.value(field.shape, input, output)?,
        }
        Ok(())
    }

    fn skip(
        self,
        start: NodeId,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let mut node = start;
        loop {
            match self.table.node(node).ok_or(self.bad())? {
                Shape::Optional(item) => {
                    if !self.boolean(input, output)? {
                        return Ok(());
                    }
                    node = *item;
                }
                Shape::Record { fields, .. } => {
                    let Some((last, head)) = fields.split_last() else {
                        return Ok(());
                    };
                    let record = output.len();
                    for (index, field) in head.iter().enumerate() {
                        self.field(fields, index, field, record, input, output)?;
                    }
                    let index = head.len();
                    if last.shape != start {
                        return self.field(fields, index, last, record, input, output);
                    }
                    node = start;
                }
                _ => return self.value(node, input, output),
            }
        }
    }

    fn absent(
        self,
        fields: &[Field],
        index: usize,
        field: &Field,
        record: usize,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        match (field.default, self.table.node(field.shape)) {
            (FieldDefault::Absent, Some(Shape::Optional(_))) => {
                output.push(0);
                Ok(())
            }
            (FieldDefault::Absent, _) => Err(self.bad()),
            (FieldDefault::Unstated, _) => Err(ShapeError::NoValue {
                root: self.root,
                field: field.name,
            }),
            _ => self.written().default(fields, index, record, output),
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
            if self.written().contains(item, earlier, output)? {
                output.truncate(element);
            } else {
                kept = kept.saturating_add(1);
            }
        }
        self.recount(count_at, items, kept, output)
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
        self.written().group_all(item, key, items, output)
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
                    let predicate = self.boolean(input, output)?;
                    let id = self.var_int(input, output)?;
                    if predicate {
                        let root = self.splitter().predicate_root(id)?;
                        self.saved_nbt(root, input, output)?;
                    } else {
                        self.nbt(input, output)?;
                    }
                }
                Roots::PredicateOnly => {
                    let id = self.var_int(input, output)?;
                    let root = self.splitter().predicate_root(id)?;
                    self.saved_nbt(root, input, output)?;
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
        let item = self.var_int(input, output)?;
        self.known(NameTable::Item, item)?;
        let named = u16::try_from(item)
            .ok()
            .and_then(|item| self.names.name(NameTable::Item, item));
        if named.is_some_and(is_air) {
            return Err(self.bad());
        }
        let count = self.var_int(input, output)?;
        if !(1..=MAX_COUNT).contains(&count) {
            return Err(self.bad());
        }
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
            .table
            .component_root(component)
            .ok_or(ShapeError::UnknownComponentType(raw))?;
        self.of(component).value(root, input, output)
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
        let length = usize::try_from(self.splitter().var_int(input)?).map_err(|_| self.bad())?;
        let (text, rest) = input
            .split_at_checked(length)
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        let name = core::str::from_utf8(text).map_err(|_| self.bad())?;
        let name = ResourceLocation::read(name).map_err(|_| self.bad())?;
        let id = self
            .names
            .tag_id(table, name)
            .ok_or_else(|| ShapeError::unknown_tag(self.root, table).naming(name))?;
        self.put_var_int(i32::from(id), output)
    }

    fn var_int(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<i32, ShapeError> {
        let value = self.splitter().var_int(input)?;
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
        self.splitter().present(input)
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
        output.extend_from_slice(self.splitter().take(input, count)?);
        Ok(())
    }

    fn string(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let length = self.var_int(input, output)?;
        let length = usize::try_from(length).map_err(|_| self.bad())?;
        self.bytes(input, length, output)
    }

    fn text(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let mut tag = self.splitter().split_nbt(input)?;
        let text: Text = mcrs_minecraft_nbt::without_nbt_budget(|| Text::decode(&mut tag))
            .map_err(|_| self.bad())?;
        check_events(self.table, self.root, self.names, &text)?;
        TextTape::record(&text, output).map_err(|_| self.bad())
    }

    fn saved_nbt(
        self,
        item: NodeId,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let mut tag = self.splitter().split_nbt(input)?;
        let seed = SavedSeed::of_node(self.table, self.root, self.names, item, output);
        let read = mcrs_minecraft_nbt::without_nbt_budget(|| {
            mcrs_minecraft_nbt_serde::read_wire(&mut tag, |deserializer| {
                Ok(seed.deserialize(deserializer))
            })
        });
        match read {
            Ok(Ok(())) if tag.is_empty() => Ok(()),
            _ => Err(self.bad()),
        }
    }

    fn compound(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let tag = self.splitter().split_compound(input)?;
        self.positive_zero_copy(tag, output)
    }

    fn nbt(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let tag = self.splitter().split_nbt(input)?;
        self.positive_zero_copy(tag, output)
    }

    fn positive_zero_copy(self, tag: &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let start = output.len();
        output.extend_from_slice(tag);
        let copied = output.get_mut(start..).unwrap_or_default();
        mcrs_minecraft_nbt::positive_zero_in_place(copied).map_err(|_| self.bad())
    }
}
