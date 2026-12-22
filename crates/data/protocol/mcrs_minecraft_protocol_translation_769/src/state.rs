#[derive(Clone, Debug, Default)]
pub struct State {
    pub(crate) cursor: Cursor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Cursor {
    #[default]
    Certain,
    Uncertain,
}

impl State {
    pub fn leave_game(&mut self) {
        self.cursor = Cursor::Certain;
    }
}
