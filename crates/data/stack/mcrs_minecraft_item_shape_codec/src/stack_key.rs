pub(crate) const ID: &str = "id";
const COUNT: &str = "count";
const COMPONENTS: &str = "components";
const SLOT: &str = "slot";
const ITEM: &str = "item";
const MIN: &str = "min";
const MAX: &str = "max";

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
