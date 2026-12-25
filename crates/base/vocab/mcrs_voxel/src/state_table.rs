use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::BlockStateId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateTable<T> {
    rows: Box<[T]>,
    index: Box<[u16]>,
}

impl<T> Default for StateTable<T> {
    fn default() -> Self {
        Self {
            rows: Box::default(),
            index: Box::default(),
        }
    }
}

impl<T> StateTable<T> {
    #[must_use]
    pub fn from_rows<K: Ord>(
        rows: impl IntoIterator<Item = T>,
        key: impl Fn(&T) -> K,
    ) -> Option<Self> {
        let mut known: BTreeMap<K, u16> = BTreeMap::new();
        let mut distinct = Vec::new();
        let mut index = Vec::new();
        for row in rows {
            let number = match known.entry(key(&row)) {
                alloc::collections::btree_map::Entry::Occupied(entry) => *entry.get(),
                alloc::collections::btree_map::Entry::Vacant(entry) => {
                    let number = u16::try_from(distinct.len()).ok()?;
                    distinct.push(row);
                    *entry.insert(number)
                }
            };
            index.push(number);
        }
        Some(Self {
            rows: distinct.into_boxed_slice(),
            index: index.into_boxed_slice(),
        })
    }

    #[must_use]
    pub fn get(&self, state: BlockStateId) -> Option<&T> {
        let row = *self.index.get(state.index())?;
        self.rows.get(usize::from(row))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.index.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_rows_share_one_entry() {
        let table = StateTable::from_rows(["a", "b", "a", "c"], |row| *row);
        let table = table.unwrap_or_default();
        let get = |number| BlockStateId::checked(number, 4).and_then(|id| table.get(id));
        assert_eq!(table.len(), 4);
        assert_eq!(table.rows.len(), 3);
        assert_eq!(get(0), Some(&"a"));
        assert_eq!(get(1), Some(&"b"));
        assert_eq!(get(2), Some(&"a"));
        assert_eq!(get(3), Some(&"c"));
        assert_eq!(
            BlockStateId::checked(4, 5).and_then(|id| table.get(id)),
            None
        );
    }
}
