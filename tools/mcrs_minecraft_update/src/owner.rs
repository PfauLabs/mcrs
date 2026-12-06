use std::collections::BTreeSet;

pub struct Owner {
    pub registry: &'static str,
    pub krate: &'static str,
    pub value: ValueType,
    pub constants: Constants,
}

#[derive(Clone, Copy)]
pub enum Constants {
    None,
    Keys,
    Tags,
    Both,
}

impl Constants {
    pub fn keys(self) -> bool {
        matches!(self, Constants::Keys | Constants::Both)
    }

    pub fn tags(self) -> bool {
        matches!(self, Constants::Tags | Constants::Both)
    }
}

pub enum ValueType {
    Defined(&'static str),
    Enum(&'static str),
    NoStdEnum(&'static str),
    Marker(&'static str),
    Reported(&'static str),
}

#[derive(Default)]
pub struct Crates {
    pub above_catalog: BTreeSet<String>,
    pub own_lists: BTreeSet<String>,
    pub key_crates: BTreeSet<String>,
}
