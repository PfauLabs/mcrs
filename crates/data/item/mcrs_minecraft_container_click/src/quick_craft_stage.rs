#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum QuickCraftStage {
    Header = 0,
    Slot = 1,
    End = 2,
}
