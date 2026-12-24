use uuid::Uuid;

use crate::entry::TabEntry;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Row {
    pub(crate) entry: TabEntry,
    pub(crate) slot: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Override {
    pub(crate) uuid: Uuid,
    pub(crate) entry: Option<TabEntry>,
}
