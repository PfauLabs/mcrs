pub(crate) const MAX_COUNT: i32 = 99;
pub(crate) const ID: &str = "id";
pub(crate) const COUNT: &str = "count";
pub(crate) const COMPONENTS: &str = "components";
pub(crate) const SLOT: &str = "slot";
pub(crate) const ITEM: &str = "item";
pub(crate) const MIN: &str = "min";
pub(crate) const MAX: &str = "max";
pub(crate) const TAG_MARKER: char = '#';
pub(crate) const REMOVAL_MARKER: char = '!';

#[derive(Clone, Copy)]
pub(crate) enum StackKey {
    Id,
    Count,
    Components,
    Other,
}

#[derive(Clone, Copy)]
pub(crate) enum BoundKey {
    Min,
    Max,
    Other,
}

#[derive(Clone, Copy)]
pub(crate) enum SlotKey {
    Slot,
    Item,
    Other,
}

impl StackKey {
    pub(crate) fn from_name(name: &str) -> Self {
        match name {
            ID => Self::Id,
            COUNT => Self::Count,
            COMPONENTS => Self::Components,
            _ => Self::Other,
        }
    }
}

impl BoundKey {
    pub(crate) fn from_name(name: &str) -> Self {
        match name {
            MIN => Self::Min,
            MAX => Self::Max,
            _ => Self::Other,
        }
    }
}

impl SlotKey {
    pub(crate) fn from_name(name: &str) -> Self {
        match name {
            SLOT => Self::Slot,
            ITEM => Self::Item,
            _ => Self::Other,
        }
    }
}
