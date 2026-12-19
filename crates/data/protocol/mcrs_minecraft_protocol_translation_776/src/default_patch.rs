use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::Cursor;
use mcrs_minecraft_protocol_translation_core::HolderId;
use mcrs_minecraft_protocol_translation_core::Mark;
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
pub struct Defaults {
    rows: &'static [DefaultPatch],
    header: Header,
    mentioned: u128,
}

#[derive(Clone, Copy, Debug)]
enum Header {
    Unseen,
    Values(Mark),
    Held(Counts),
}

#[derive(Clone, Copy, Debug)]
struct Counts {
    values: Mark,
    removals: Mark,
    body: Mark,
    kept: Option<u32>,
    removed: Option<u32>,
}

impl Default for Defaults {
    fn default() -> Self {
        Self::of(&[], None)
    }
}

impl Defaults {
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

    pub fn hold(&mut self, count: Mark, body: Mark) {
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
    pub fn recount(&mut self, mark: Mark, count: u32) -> bool {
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

    pub fn close(
        &mut self,
        cursor: &mut Cursor<'_, '_>,
        holders: &[HolderId],
    ) -> Result<(), TranslateError> {
        let Header::Held(counts) = self.header else {
            return Ok(());
        };
        self.header = Header::Unseen;
        let (rows, mentioned) = (self.rows, self.mentioned);
        let pending = || {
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
                value.map(|value| (row, value))
            })
        };
        let sets = pending().filter(|(_, value)| value.is_some()).count();
        let removals = pending().filter(|(_, value)| value.is_none()).count();
        let recounted = counts.kept.is_some() || counts.removed.is_some();
        if sets == 0 && removals == 0 && !recounted {
            return Ok(());
        }
        let sets = u32::try_from(sets).map_err(|_| TranslateError::Internal)?;
        let removals = u32::try_from(removals).map_err(|_| TranslateError::Internal)?;
        for (row, value) in pending() {
            if value.is_none() {
                cursor.put_encoded(&VarInt(i32::from(row.component)))?;
            }
        }
        if sets > 0 {
            let from = cursor.mark();
            for (row, value) in pending() {
                if let Some(value) = value {
                    cursor.put_encoded(&VarInt(i32::from(row.component)))?;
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
