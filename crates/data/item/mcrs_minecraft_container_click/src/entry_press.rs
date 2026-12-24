#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryPress {
    Primary,
    Secondary,
    ShiftPrimary,
    ShiftSecondary,
    HotbarKey { slot: u8 },
    OffHandKey,
    DropOneKey,
    DropStackKey,
    PickItem,
}
