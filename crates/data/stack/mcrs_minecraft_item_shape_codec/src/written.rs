use alloc::vec::Vec;

use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::FieldDefault;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::ValueSplit;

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
}
