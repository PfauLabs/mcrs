use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::Cursor;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::HolderId;
use mcrs_minecraft_protocol_translation_core::Mark;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::TranslateError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultValue {
    Remove,
    VarInt(u32),
    Holder {
        registry: &'static str,
        key: &'static str,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefaultPatch {
    pub item: u32,
    pub component: u16,
    pub value: DefaultValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemovedItems {
    Every,
    Listed(&'static [u16]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemovedDefault {
    pub component: u16,
    pub items: RemovedItems,
}

impl RemovedDefault {
    #[must_use]
    pub fn has(table: &[Self], component: u16, item: u32) -> bool {
        let Ok(index) = table.binary_search_by_key(&component, |row| row.component) else {
            return false;
        };
        match table.get(index).map(|row| row.items) {
            Some(RemovedItems::Every) => true,
            Some(RemovedItems::Listed(items)) => {
                u16::try_from(item).is_ok_and(|item| items.binary_search(&item).is_ok())
            }
            None => false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Defaults<M> {
    rows: &'static [DefaultPatch],
    header: Header<M>,
    mentioned: u128,
}

#[derive(Clone, Copy, Debug)]
enum Header<M> {
    Unseen,
    Values(M),
    Held(Counts<M>),
}

#[derive(Clone, Copy, Debug)]
struct Counts<M> {
    values: M,
    removals: M,
    body: M,
    kept: Option<u32>,
    removed: Option<u32>,
}

#[derive(Clone, Copy)]
struct Pending<M> {
    counts: Counts<M>,
    sets: u32,
    removals: u32,
}

impl<M: Copy + PartialEq> Default for Defaults<M> {
    fn default() -> Self {
        Self::of(&[], None)
    }
}

impl<M: Copy + PartialEq> Defaults<M> {
    #[must_use]
    pub fn of(table: &'static [DefaultPatch], item: Option<u32>) -> Self {
        let rows = item.map_or(&[][..], |item| {
            let start = table.partition_point(|row| row.item < item);
            let end = table.partition_point(|row| row.item <= item);
            table.get(start..end).unwrap_or(&[])
        });
        Self {
            rows,
            header: Header::Unseen,
            mentioned: 0,
        }
    }

    pub fn mention(&mut self, component: u32) {
        if let Some(bit) = 1u128.checked_shl(component) {
            self.mentioned |= bit;
        }
    }

    pub fn hold(&mut self, count: M, body: M) {
        self.header = match self.header {
            Header::Unseen => Header::Values(count),
            Header::Values(values) => Header::Held(Counts {
                values,
                removals: count,
                body,
                kept: None,
                removed: None,
            }),
            held @ Header::Held(_) => held,
        };
    }

    #[must_use]
    pub fn recount(&mut self, mark: M, count: u32) -> bool {
        let Header::Held(counts) = &mut self.header else {
            return false;
        };
        if mark == counts.removals {
            counts.removed = Some(count);
            true
        } else if mark == counts.values {
            counts.kept = Some(count);
            true
        } else {
            false
        }
    }

    fn rows<'h>(
        &self,
        holders: &'h [HolderId],
    ) -> impl Iterator<Item = (u16, Option<u32>)> + use<'h, M> {
        let (rows, mentioned) = (self.rows, self.mentioned);
        rows.iter().filter_map(move |row| {
            let mentioned = 1u128
                .checked_shl(u32::from(row.component))
                .is_some_and(|bit| mentioned & bit != 0);
            if mentioned {
                return None;
            }
            let value = match row.value {
                DefaultValue::Remove => Some(None),
                DefaultValue::VarInt(value) => Some(Some(value)),
                DefaultValue::Holder { registry, key } => holders
                    .iter()
                    .find(|holder| holder.registry == registry && holder.key == key)
                    .and_then(|holder| holder.id.checked_add(1))
                    .map(Some),
            };
            value.map(|value| (row.component, value))
        })
    }

    fn pending(&mut self, holders: &[HolderId]) -> Result<Option<Pending<M>>, TranslateError> {
        let Header::Held(counts) = self.header else {
            return Ok(None);
        };
        self.header = Header::Unseen;
        let sets = self
            .rows(holders)
            .filter(|(_, value)| value.is_some())
            .count();
        let removals = self
            .rows(holders)
            .filter(|(_, value)| value.is_none())
            .count();
        let recounted = counts.kept.is_some() || counts.removed.is_some();
        if sets == 0 && removals == 0 && !recounted {
            return Ok(None);
        }
        Ok(Some(Pending {
            counts,
            sets: u32::try_from(sets).map_err(|_| TranslateError::Internal)?,
            removals: u32::try_from(removals).map_err(|_| TranslateError::Internal)?,
        }))
    }
}

impl Defaults<Mark> {
    pub fn close(
        &mut self,
        cursor: &mut Cursor<'_, '_>,
        holders: &[HolderId],
    ) -> Result<(), TranslateError> {
        let Some(Pending {
            counts,
            sets,
            removals,
        }) = self.pending(holders)?
        else {
            return Ok(());
        };
        for (component, value) in self.rows(holders) {
            if value.is_none() {
                cursor.put_encoded(&VarInt(i32::from(component)))?;
            }
        }
        if sets > 0 {
            let from = cursor.mark();
            for (component, value) in self.rows(holders) {
                if let Some(value) = value {
                    cursor.put_encoded(&VarInt(i32::from(component)))?;
                    let value = i32::try_from(value).map_err(|_| TranslateError::Internal)?;
                    cursor.put_encoded(&VarInt(value))?;
                }
            }
            cursor.insert(counts.body, from)?;
        }
        let removed = counts.removed.unwrap_or(0).saturating_add(removals);
        cursor.set_var_int(counts.removals, removed)?;
        let kept = counts.kept.unwrap_or(0).saturating_add(sets);
        cursor.set_var_int(counts.values, kept)
    }
}

impl<'a> Defaults<Part<'a, ()>> {
    pub fn close(
        &mut self,
        editor: &mut Editor<'a, '_>,
        holders: &[HolderId],
        end: &Part<'a, ()>,
    ) -> Result<(), TranslateError> {
        let Some(Pending {
            counts,
            sets,
            removals,
        }) = self.pending(holders)?
        else {
            return Ok(());
        };
        for (component, value) in self.rows(holders) {
            if let Some(value) = value {
                let value = i32::try_from(value).map_err(|_| TranslateError::Internal)?;
                editor.insert(&counts.removals, &VarInt(i32::from(component)))?;
                editor.insert(&counts.removals, &VarInt(value))?;
            }
        }
        for (component, value) in self.rows(holders) {
            if value.is_none() {
                editor.insert(end, &VarInt(i32::from(component)))?;
            }
        }
        let removed = counts.removed.unwrap_or(0).saturating_add(removals);
        recount(editor, &counts.removals, removed)?;
        let kept = counts.kept.unwrap_or(0).saturating_add(sets);
        recount(editor, &counts.values, kept)
    }
}

pub(crate) fn recount<'a>(
    editor: &mut Editor<'a, '_>,
    count: &Part<'a, ()>,
    value: u32,
) -> Result<(), TranslateError> {
    let mut old = count.bytes();
    let unchanged = VarInt::decode(&mut old)
        .ok()
        .and_then(|old| u32::try_from(old.0).ok())
        == Some(value);
    if unchanged {
        return Ok(());
    }
    let value = i32::try_from(value).map_err(|_| TranslateError::Internal)?;
    editor.replace(count, &VarInt(value))
}
