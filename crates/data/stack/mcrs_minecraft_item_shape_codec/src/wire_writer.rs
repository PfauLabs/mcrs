use alloc::vec::Vec;

use mcrs_minecraft_data_value::DataValueRef;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_nbt_serde::write_network;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;
use serde::de::DeserializeSeed;

use crate::interned_names::InternedNames;
use crate::saved::Saved;
use crate::saved_seed::SavedSeed;
use crate::text_writer::listed_tape;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::FieldDefault;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NbtForm;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Number;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::Roots;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::Tag;
use mcrs_minecraft_item_shape::TextTape;
use mcrs_minecraft_item_shape::ValueSplit;
use mcrs_minecraft_item_shape::WireRead;
use mcrs_minecraft_item_shape::check_component_quota;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt::COMPONENT_QUOTA;
use mcrs_minecraft_nbt::NetworkTag;

const MOST_CHARGE_PER_BYTE: usize = 256;
const SMALL_NBT: usize = COMPONENT_QUOTA as usize / MOST_CHARGE_PER_BYTE;

pub(crate) fn check_written(output: &[u8], start: usize) -> Result<(), ShapeError> {
    let mut nbt = output.get(start..).unwrap_or_default();
    if nbt.len() <= SMALL_NBT {
        return Ok(());
    }
    let nbt =
        NetworkTag::read(&mut nbt, &mut Budget::unlimited()).map_err(|_| ShapeError::Malformed)?;
    check_component_quota(nbt)
}

pub(crate) fn check_text(text: &Text, start: usize, tape: &mut Vec<u8>) -> Result<(), ShapeError> {
    let end = tape.len();
    if end.saturating_sub(start) <= SMALL_NBT {
        return Ok(());
    }
    let checked = match write_network(text, tape) {
        Ok(()) => check_written(tape, end),
        Err(_) => Ok(()),
    };
    tape.truncate(end);
    checked
}

pub(crate) fn check_saved_value(
    table: ShapeTable<'_>,
    root: RootId,
    node: NodeId,
    value: DataValueRef<'_>,
) -> Result<(), ShapeError> {
    let bad = || ShapeError::bad_shape(root);
    let names = InternedNames::of::<&str>([], [value]);
    let mut held = Vec::new();
    SavedSeed::of_node(table, root, &names, node, &mut held)
        .deserialize(value.into_deserializer())
        .map_err(|_| bad())?;
    let saved = Saved::of_node(table, root, &names, node, &held);
    let mut written = Vec::new();
    match write_network(&saved, &mut written) {
        Ok(()) => check_written(&written, 0),
        Err(_) => Ok(()),
    }
}

pub fn write_wire<L: NameIds + IdNames>(
    table: &ShapeTable<'_>,
    component: ComponentType,
    value: &[u8],
    names: &L,
    output: &mut Vec<u8>,
) -> Result<(), ShapeError> {
    let root = table.root(component)?;
    if root.wire == WireRead::Copy {
        output.extend_from_slice(value);
        return Ok(());
    }
    let start = output.len();
    let mut input = value;
    let written = WireWriter::new(*table, component, names).value(root.node, &mut input, output);
    match written {
        Ok(()) if input.is_empty() => Ok(()),
        Ok(()) => {
            output.truncate(start);
            Err(ShapeError::BadShape(component))
        }
        Err(error) => {
            output.truncate(start);
            Err(error)
        }
    }
}

pub(crate) struct WireWriter<'t, L> {
    table: ShapeTable<'t>,
    root: RootId,
    names: &'t L,
}

impl<L> Clone for WireWriter<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for WireWriter<'_, L> {}

impl<'t, L: NameIds + IdNames> WireWriter<'t, L> {
    pub(crate) fn new(table: ShapeTable<'t>, component: ComponentType, names: &'t L) -> Self {
        Self {
            table,
            root: RootId::Component(component),
            names,
        }
    }

    fn splitter(self) -> ValueSplit<'t> {
        ValueSplit::new(self.table, self.root)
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

    pub(crate) fn value(
        self,
        node: NodeId,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let shape = self.table.node(node).ok_or(self.bad())?;
        match shape {
            Shape::Optional(item) => self.optional(*item, input, output),
            Shape::EntryOrInline { inline, .. } => self.entry_or_inline(*inline, input, output),
            Shape::Choice { tag, cases, .. } => self.choice(*tag, cases, input, output),
            Shape::Stack => self.stack(input, output),
            Shape::List { item, .. } | Shape::Set { item } | Shape::Multimap { item, .. } => {
                let count = self.var_int(input, output)?;
                self.repeat(*item, count, input, output)
            }
            Shape::Repeat { item, count, .. } => {
                let count = i32::try_from(*count).map_err(|_| self.bad())?;
                self.repeat(*item, count, input, output)
            }
            Shape::Record { fields, .. } => self.record(fields, input, output),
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
            Shape::Byte(_) | Shape::Int { .. } | Shape::Entry(_) | Shape::Word(_) => {
                self.var_int(input, output).map(drop)
            }
            Shape::FixedInt(_) | Shape::Float(_) => self.bytes(input, 4, output),
            Shape::Long | Shape::Double => self.bytes(input, 8, output),
            Shape::String { .. } | Shape::Name | Shape::TagName => self.string(input, output),
            Shape::Text => self.text(input, output),
            Shape::Nbt(NbtForm::Compound) => self.compound(input, output),
            Shape::Nbt(_) => self.nbt(input, output),
            Shape::SavedNbt(item) => self.saved_nbt(*item, input, output),
            Shape::TypedNbt(_) => {
                self.var_int(input, output)?;
                self.nbt(input, output)
            }
            Shape::EntrySet(table) => self.entry_set(*table, input, output),
            Shape::Position => self.position(input, output),
            Shape::Bounds(number) => {
                self.bound(*number, input, output)?;
                self.bound(*number, input, output)
            }
            Shape::Optional(_)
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
        inline: Option<NodeId>,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        match (self.var_int(input, output)?, inline) {
            (0, Some(inline)) => self.value(inline, input, output),
            (id, _) if id > 0 => Ok(()),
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
            Tag::Entry { .. } | Tag::Word { .. } => {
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
        let record = *input;
        for (index, field) in fields.iter().enumerate() {
            match self.splitter().defaulted_item(field) {
                Some(item) => self.defaulted(fields, index, item, record, input, output)?,
                None => self.value(field.shape, input, output)?,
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
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let value = self.splitter().split(item, input)?;
        let default = match fields.get(index).map(|field| field.default) {
            Some(FieldDefault::Constant(bytes)) => bytes,
            Some(FieldDefault::Field(other)) if usize::from(other) < index => {
                let range = self
                    .splitter()
                    .field_range(fields, usize::from(other), record)?;
                record.get(range).ok_or(self.bad())?
            }
            _ => return Err(self.bad()),
        };
        if value == default {
            output.push(0);
            return Ok(());
        }
        output.push(1);
        self.value(item, &mut &value[..], output)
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
        for _ in 0..self.var_int(input, output)? {
            if self.boolean(input, output)? {
                self.stack(input, output)?;
            }
        }
        Ok(())
    }

    fn stack(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        self.var_int(input, output)?;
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
        match self.splitter().var_int(input)? {
            0 => self.tag(table, input, output),
            size if size > 0 => {
                self.put_var_int(size, output)?;
                for _ in 1..size {
                    self.var_int(input, output)?;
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
        let id = self.splitter().var_int(input)?;
        let unknown = ShapeError::unknown_tag(self.root, table);
        let id = u16::try_from(id).map_err(|_| unknown.clone())?;
        if let Some(members) = self.names.tag_members(table, id) {
            let size = i32::try_from(members.len()).map_err(|_| self.bad())?;
            self.put_var_int(size.checked_add(1).ok_or(self.bad())?, output)?;
            for &member in members {
                self.put_var_int(i32::from(member), output)?;
            }
            return Ok(());
        }
        let name = self.names.tag_name(table, id).ok_or(unknown)?;
        self.put_var_int(0, output)?;
        let length = name
            .namespace()
            .len()
            .saturating_add(1)
            .saturating_add(name.path().len());
        let length = i32::try_from(length).map_err(|_| self.bad())?;
        VarInt(length)
            .encode(&mut *output)
            .map_err(|_| self.bad())?;
        output.extend_from_slice(name.namespace().as_bytes());
        output.push(b':');
        output.extend_from_slice(name.path().as_bytes());
        Ok(())
    }

    fn var_int(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<i32, ShapeError> {
        let value = self.splitter().var_int(input)?;
        self.put_var_int(value, output)?;
        Ok(value)
    }

    fn put_var_int(self, value: i32, output: &mut Vec<u8>) -> Result<(), ShapeError> {
        VarInt(value)
            .encode(&mut *output)
            .map_err(|_| ShapeError::Malformed)
    }

    fn boolean(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<bool, ShapeError> {
        let value = self.splitter().boolean(input)?;
        output.push(u8::from(value));
        Ok(value)
    }

    fn bound(
        self,
        number: Number,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        if !self.boolean(input, output)? {
            return Ok(());
        }
        match number {
            Number::Int => self.var_int(input, output).map(drop),
            Number::Double => self.bytes(input, 8, output),
        }
    }

    fn position(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let x = self.splitter().var_int(input)?;
        let y = self.splitter().var_int(input)?;
        let z = self.splitter().var_int(input)?;
        let packed = ((i64::from(x) & 0x03ff_ffff) << 38)
            | ((i64::from(z) & 0x03ff_ffff) << 12)
            | (i64::from(y) & 0x0fff);
        output.extend_from_slice(&packed.to_be_bytes());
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
        let held = *input;
        let value = TextTape::split(input).ok_or(self.bad())?;
        let used = held.len().saturating_sub(input.len());
        let start = output.len();
        match listed_tape(held.get(..used).ok_or(self.bad())?, self.names) {
            Some(text) => write_network(&text, output),
            None => write_network(&value, output),
        }
        .map_err(|_| self.bad())?;
        check_written(output, start)
    }

    fn saved_nbt(
        self,
        item: NodeId,
        input: &mut &[u8],
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let value = self.splitter().split(item, input)?;
        let saved = Saved::of_node(self.table, self.root, self.names, item, value);
        let start = output.len();
        write_network(&saved, output).map_err(|_| self.bad())?;
        check_written(output, start)
    }

    fn compound(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let start = output.len();
        output.extend_from_slice(self.splitter().split_compound(input)?.as_bytes());
        check_written(output, start)
    }

    fn nbt(self, input: &mut &[u8], output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let start = output.len();
        output.extend_from_slice(self.splitter().split_nbt(input)?.as_bytes());
        check_written(output, start)
    }
}
