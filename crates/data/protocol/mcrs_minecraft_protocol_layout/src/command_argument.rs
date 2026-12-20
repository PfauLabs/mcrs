#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentForm {
    Plain,
    Range(usize),
    Flags,
    Bool,
    Pattern,
    VarInt,
    Registry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArgumentRow {
    pub id: u32,
    pub form: ArgumentForm,
}

#[derive(Clone, Copy, Debug)]
pub struct ArgumentTable {
    count: u32,
    rows: &'static [ArgumentRow],
}

impl ArgumentTable {
    #[must_use]
    pub const fn new(count: u32, rows: &'static [ArgumentRow]) -> Self {
        Self { count, rows }
    }

    #[must_use]
    pub fn form(&self, id: u32) -> Option<ArgumentForm> {
        (id < self.count).then(|| {
            self.rows
                .iter()
                .find(|row| row.id == id)
                .map_or(ArgumentForm::Plain, |row| row.form)
        })
    }
}

include!("../generated/command_arguments.rs");
