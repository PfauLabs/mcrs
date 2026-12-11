#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum QuickCraftKind {
    Split = 0,
    Single = 1,
    Full = 2,
}
