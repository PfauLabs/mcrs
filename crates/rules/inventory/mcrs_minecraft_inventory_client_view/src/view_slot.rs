#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewSlot {
    Menu(usize),
    Cursor,
}
