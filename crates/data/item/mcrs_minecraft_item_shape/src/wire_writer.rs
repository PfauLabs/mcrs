use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;

use crate::leaf::Bounds;
use crate::leaf::Leaf;
use crate::name_lookup::NameLookup;
use crate::name_table::NameTable;
use crate::saved::Saved;
use crate::shape::FieldDefault;
use crate::shape::Roots;
use crate::shape::Shape;
use crate::shape::Tag;
use crate::shape_error::ShapeError;
use crate::shape_table::ShapeTable;
use crate::value_ref::Elements;
use crate::value_ref::Entries;
use crate::value_ref::EntryKey;
use crate::value_ref::EntryRef;
use crate::value_ref::EntrySet;
use crate::value_ref::Record;
use crate::value_ref::StackRef;
use crate::value_ref::ValueRef;
use crate::value_ref::ValueView;

const HORIZONTAL_MIN: i32 = -33_554_432;
const HORIZONTAL_MAX: i32 = 33_554_431;
const VERTICAL_MIN: i32 = -2048;
const VERTICAL_MAX: i32 = 2047;

pub(crate) struct WireWriter<'t, L> {
    table: ShapeTable<'t>,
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
    pub(crate) fn new(table: ShapeTable<'t>, component: ComponentType, names: &'t L) -> Self {
        Self {
            table,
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

    pub(crate) fn component(
        self,
        value: ValueRef<'t>,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let root = self.table.root(self.component)?;
        match self.table.node(root.node) {
            Some(Shape::SavedNbt(_)) => self.saved_nbt(value, output),
            _ => self.value(value, output),
        }
    }

    fn value(self, value: ValueRef<'t>, output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let shape = value.shape();
        match value.view()? {
            ValueView::Leaf(leaf) => self.leaf(shape, leaf, output),
            ValueView::Optional(item) => {
                output.push(u8::from(item.is_some()));
                match item {
                    Some(item) => self.value(item, output),
                    None => Ok(()),
                }
            }
            ValueView::Elements(items) => self.elements(shape, items, output),
            ValueView::Entries(entries) => self.entries(shape, entries, output),
            ValueView::Record(record) => self.record(shape, &record, output),
            ValueView::Entry(entry) => match (shape, entry) {
                (Some(Shape::Entry(_)), EntryRef::Id(id)) => var_int(id, output),
                (Some(Shape::EntryOrInline { .. }), EntryRef::Id(id)) => {
                    var_int(id.checked_add(1).ok_or(self.bad())?, output)
                }
                (Some(Shape::EntryOrInline { .. }), EntryRef::Inline(inline)) => {
                    var_int(0, output)?;
                    self.value(inline, output)
                }
                _ => Err(self.bad()),
            },
            ValueView::EntrySet(set) => {
                let Some(Shape::EntrySet(table)) = shape else {
                    return Err(self.bad());
                };
                self.entry_set(*table, set, output)
            }
            ValueView::Case { index, value } => {
                let Some(Shape::Choice { tag, .. }) = shape else {
                    return Err(self.bad());
                };
                match tag {
                    Tag::Bool => output.push(u8::try_from(index).map_err(|_| self.bad())?),
                    Tag::Entry { .. } | Tag::Word { .. } => {
                        var_int(i32::try_from(index).map_err(|_| self.bad())?, output)?;
                    }
                }
                self.value(value, output)
            }
            ValueView::Stack(stack) => self.stack(&stack, output),
            ValueView::Nbt(bytes) => {
                output.extend_from_slice(bytes);
                Ok(())
            }
            ValueView::TypedNbt { entry, nbt } => {
                var_int(entry, output)?;
                output.extend_from_slice(nbt);
                Ok(())
            }
        }
    }

    fn leaf(
        self,
        shape: Option<&Shape>,
        leaf: Leaf<'_>,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        match leaf {
            Leaf::Unit => {}
            Leaf::Bool(value) => output.push(u8::from(value)),
            Leaf::Byte(byte) => var_int(i32::from(byte), output)?,
            Leaf::Int(int) => match shape {
                Some(Shape::FixedInt(_)) => output.extend_from_slice(&int.to_be_bytes()),
                _ => var_int(int, output)?,
            },
            Leaf::Long(long) => output.extend_from_slice(&long.to_be_bytes()),
            Leaf::Float(float) => output.extend_from_slice(&float.to_be_bytes()),
            Leaf::Double(double) => output.extend_from_slice(&double.to_be_bytes()),
            Leaf::String(text) | Leaf::Name(text) => {
                self.count(text.len(), output)?;
                output.extend_from_slice(text.as_bytes());
            }
            Leaf::Word(word) => var_int(word.id, output)?,
            Leaf::Text(tape) => mcrs_minecraft_nbt_serde::encode_wire_bytes(&tape, output)
                .map_err(|_| self.bad())?,
            Leaf::Position { x, y, z } => self.position(x, y, z, output)?,
            Leaf::Bounds(Bounds::Int { min, max }) => {
                for bound in [min, max] {
                    output.push(u8::from(bound.is_some()));
                    if let Some(bound) = bound {
                        var_int(bound, output)?;
                    }
                }
            }
            Leaf::Bounds(Bounds::Double { min, max }) => {
                for bound in [min, max] {
                    output.push(u8::from(bound.is_some()));
                    if let Some(bound) = bound {
                        output.extend_from_slice(&bound.to_be_bytes());
                    }
                }
            }
        }
        Ok(())
    }

    fn elements(
        self,
        shape: Option<&Shape>,
        items: Elements<'t>,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        if !matches!(shape, Some(Shape::Repeat { .. })) {
            self.count(items.len(), output)?;
        }
        for item in items {
            self.value(item?, output)?;
        }
        Ok(())
    }

    fn record(
        self,
        shape: Option<&Shape>,
        record: &Record<'t>,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = shape else {
            return Err(self.bad());
        };
        for (field, item) in fields.iter().zip(record.fields()) {
            let item = item?;
            let value = item.value();
            let defaulted = field.default != FieldDefault::Absent
                && matches!(self.table.node(field.shape), Some(Shape::Optional(_)));
            if !defaulted {
                self.value(value, output)?;
                continue;
            }
            if item.is_default() {
                output.push(0);
                continue;
            }
            output.push(1);
            self.value(value, output)?;
        }
        Ok(())
    }

    fn entries(
        self,
        shape: Option<&Shape>,
        entries: Entries<'t>,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        self.count(entries.len(), output)?;
        for entry in entries {
            match (shape, entry?) {
                (Some(Shape::Map { .. }), (EntryKey::Value(key), value)) => {
                    self.value(key, output)?;
                    self.value(value, output)?;
                }
                (
                    Some(Shape::KeyedMap {
                        roots: Roots::Component,
                        ..
                    }),
                    (EntryKey::Component(component), value),
                ) => self.component_entry(component, value, output)?,
                (
                    Some(Shape::KeyedMap {
                        roots: Roots::Predicate,
                        ..
                    }),
                    (EntryKey::Predicate(id), value),
                ) => {
                    output.push(1);
                    var_int(i32::from(id), output)?;
                    self.saved_nbt(value, output)?;
                }
                (
                    Some(Shape::KeyedMap {
                        roots: Roots::Predicate,
                        ..
                    }),
                    (EntryKey::Component(component), value),
                ) => {
                    output.push(0);
                    var_int(i32::from(component.0), output)?;
                    self.value(value, output)?;
                }
                _ => return Err(self.bad()),
            }
        }
        Ok(())
    }

    fn component_entry(
        self,
        component: ComponentType,
        value: ValueRef<'t>,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        var_int(i32::from(component.0), output)?;
        self.of(component).component(value, output)
    }

    fn stack(self, stack: &StackRef<'t>, output: &mut Vec<u8>) -> Result<(), ShapeError> {
        var_int(stack.item(), output)?;
        var_int(stack.count(), output)?;
        let values = stack.values();
        let removals = stack.removals();
        self.count(values.len(), output)?;
        self.count(removals.len(), output)?;
        for entry in values {
            let (EntryKey::Component(component), value) = entry? else {
                return Err(self.bad());
            };
            self.component_entry(component, value, output)?;
        }
        for removal in removals {
            var_int(removal?, output)?;
        }
        Ok(())
    }

    fn entry_set(
        self,
        table: NameTable,
        set: EntrySet<'t>,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        match set {
            EntrySet::Tag(id) => {
                var_int(0, output)?;
                self.tag(table, id, output)
            }
            EntrySet::Ids(ids) => {
                self.count(ids.len().checked_add(1).ok_or(self.bad())?, output)?;
                for id in ids {
                    var_int(id?, output)?;
                }
                Ok(())
            }
        }
    }

    fn tag(self, table: NameTable, id: i32, output: &mut Vec<u8>) -> Result<(), ShapeError> {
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
        self.count(length, output)?;
        output.extend_from_slice(name.namespace().as_bytes());
        output.push(b':');
        output.extend_from_slice(name.path().as_bytes());
        Ok(())
    }

    fn count(self, count: usize, output: &mut Vec<u8>) -> Result<(), ShapeError> {
        var_int(i32::try_from(count).map_err(|_| self.bad())?, output)
    }

    fn position(self, x: i32, y: i32, z: i32, output: &mut Vec<u8>) -> Result<(), ShapeError> {
        if !(HORIZONTAL_MIN..=HORIZONTAL_MAX).contains(&x)
            || !(HORIZONTAL_MIN..=HORIZONTAL_MAX).contains(&z)
            || !(VERTICAL_MIN..=VERTICAL_MAX).contains(&y)
        {
            return Err(self.bad());
        }
        let packed = ((i64::from(x) & 0x03ff_ffff) << 38)
            | ((i64::from(z) & 0x03ff_ffff) << 12)
            | (i64::from(y) & 0x0fff);
        output.extend_from_slice(&packed.to_be_bytes());
        Ok(())
    }

    fn saved_nbt(self, value: ValueRef<'t>, output: &mut Vec<u8>) -> Result<(), ShapeError> {
        let saved = Saved::new(value, self.component, self.names);
        mcrs_minecraft_nbt_serde::encode_wire_bytes(&saved, output).map_err(|_| self.bad())
    }
}

fn var_int(value: i32, output: &mut Vec<u8>) -> Result<(), ShapeError> {
    VarInt(value)
        .encode(&mut *output)
        .map_err(|_| ShapeError::Malformed)
}
