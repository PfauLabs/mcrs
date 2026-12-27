use alloc::vec::Vec;
use core::ops::Range;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;

use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::FieldDefault;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::ValueSplit;

use crate::scalar::Scalar;
use crate::stack_key::MAX_COUNT;

pub(crate) const VALUE: u8 = 0;
pub(crate) const REMOVAL: u8 = 1;
pub(crate) const SLOT_SIZE: usize = 4;

struct PatchEntry {
    marker: u8,
    component: ComponentType,
    start: usize,
    end: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct Earlier {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) count: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct Written<'t> {
    table: ShapeTable<'t>,
    root: RootId,
}

impl<'t> Written<'t> {
    pub(crate) fn new(table: ShapeTable<'t>, root: RootId) -> Self {
        Self { table, root }
    }

    fn bad(self) -> ShapeError {
        ShapeError::bad_shape(self.root)
    }

    fn split(self) -> ValueSplit<'t> {
        ValueSplit::new(self.table, self.root)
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
                    .split()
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

    pub(crate) fn contains(
        self,
        item: NodeId,
        earlier: Earlier,
        output: &[u8],
    ) -> Result<bool, ShapeError> {
        let mut rest = output.get(earlier.start..earlier.end).ok_or(self.bad())?;
        let new = output.get(earlier.end..).ok_or(self.bad())?;
        for _ in 0..earlier.count {
            if self.split().split(item, &mut rest)? == new {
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
        let Shape::Record { fields, .. } = self.table.node(item).ok_or(self.bad())? else {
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
        let record = self.split().split(item, &mut rest)?;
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
        let range = self.split().field_range(fields, key, record)?;
        record.get(range).ok_or(self.bad())
    }

    pub(crate) fn var_int(self, value: i32, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        VarInt(value).encode(&mut *out).map_err(|_| self.bad())
    }

    pub(crate) fn count(self, count: usize, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        self.var_int(i32::try_from(count).map_err(|_| self.bad())?, out)
    }

    pub(crate) fn cut(self, range: Range<usize>, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let removed = range.len();
        out.get_mut(range.start..)
            .filter(|tail| tail.len() >= removed)
            .ok_or(self.bad())?
            .rotate_left(removed);
        out.truncate(out.len().saturating_sub(removed));
        Ok(())
    }

    fn patch_entry(self, at: usize, out: &[u8]) -> Result<PatchEntry, ShapeError> {
        let marker = *out.get(at).ok_or_else(|| self.bad())?;
        let start = at.saturating_add(1);
        let mut rest = out.get(start..).ok_or_else(|| self.bad())?;
        let raw = self.split().var_int(&mut rest)?;
        let component = u16::try_from(raw)
            .map(ComponentType)
            .map_err(|_| self.bad())?;
        if marker == VALUE {
            let root = self
                .table
                .component_root(component)
                .ok_or_else(|| self.bad())?;
            ValueSplit::new(self.table, RootId::Component(component)).split(root, &mut rest)?;
        }
        Ok(PatchEntry {
            marker,
            component,
            start,
            end: out.len().saturating_sub(rest.len()),
        })
    }

    pub(crate) fn replace(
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

    pub(crate) fn finish_stack(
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

    fn slot_entry(self, at: usize, out: &[u8]) -> Result<(i32, Range<usize>), ShapeError> {
        let start = at.saturating_add(SLOT_SIZE);
        let slot = out.get(at..start).ok_or_else(|| self.bad())?;
        let slot = i32::from_be_bytes(slot.try_into().map_err(|_| self.bad())?);
        let mut rest = out.get(start..).ok_or_else(|| self.bad())?;
        let stack = self.split().split_stack(&mut rest)?;
        Ok((slot, start..start.saturating_add(stack.len())))
    }

    pub(crate) fn finish_slots(
        self,
        max: u32,
        scratch: usize,
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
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
}
