use mcrs_minecraft_keys::command_argument_type as parser;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentForm {
    Plain,
    Range(usize),
    Fixed(usize),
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

impl ArgumentForm {
    #[must_use]
    pub fn of_key(key: &ResourceLocation<'_>) -> Self {
        let is = |entry: ResourceLocation<'static>| *key == entry;
        if is(parser::DOUBLE) || is(parser::LONG) {
            Self::Range(8)
        } else if is(parser::FLOAT) || is(parser::INTEGER) || is(parser::TIME) {
            Self::Range(4)
        } else if is(parser::ENTITY) {
            Self::Flags
        } else if is(parser::SCORE_HOLDER) || is(parser::VEC2) || is(parser::VEC3) {
            Self::Bool
        } else if is(parser::PATTERN) {
            Self::Pattern
        } else if [
            parser::LOOT_TABLE,
            parser::LOOT_PREDICATE,
            parser::LOOT_MODIFIER,
            parser::CONTEXT_FLOAT_PROVIDER,
            parser::CONTEXT_INT_PROVIDER,
            parser::SLOT_SOURCE,
        ]
        .into_iter()
        .any(is)
        {
            Self::VarInt
        } else if [
            parser::RESOURCE_OR_TAG,
            parser::RESOURCE,
            parser::RESOURCE_SELECTOR,
        ]
        .into_iter()
        .any(is)
        {
            Self::Registry
        } else {
            Self::Plain
        }
    }

    #[must_use]
    pub fn native(id: u32) -> Option<Self> {
        let index = usize::try_from(id).ok()?;
        parser::ENTRIES.get(index).map(Self::of_key)
    }
}

include!("../generated/command_arguments.rs");
