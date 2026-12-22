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
    Registry(ResourceKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Resource,
    ResourceKey,
    OrTag,
    OrTagKey,
    Selector,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArgumentRow {
    pub id: u32,
    pub form: ArgumentForm,
}

#[derive(Clone, Copy, Debug)]
pub struct ArgumentTable {
    pub(crate) count: u32,
    pub(crate) resource_location: u32,
    pub(crate) rows: &'static [ArgumentRow],
}

impl ArgumentTable {
    #[must_use]
    pub const fn form(&self, id: u32) -> Option<ArgumentForm> {
        if id >= self.count {
            return None;
        }
        let mut rows = self.rows;
        while let [row, rest @ ..] = rows {
            if row.id == id {
                return Some(row.form);
            }
            rows = rest;
        }
        Some(ArgumentForm::Plain)
    }

    #[must_use]
    pub fn resource(&self, kind: ResourceKind) -> Option<u32> {
        self.rows
            .iter()
            .find(|row| row.form == ArgumentForm::Registry(kind))
            .map(|row| row.id)
    }

    #[must_use]
    pub const fn count(&self) -> usize {
        self.count as usize
    }

    #[must_use]
    pub const fn resource_location(&self) -> u32 {
        self.resource_location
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
        } else if is(parser::RESOURCE_OR_TAG) {
            Self::Registry(ResourceKind::OrTag)
        } else if is(parser::RESOURCE) {
            Self::Registry(ResourceKind::Resource)
        } else if is(parser::RESOURCE_SELECTOR) {
            Self::Registry(ResourceKind::Selector)
        } else {
            Self::Plain
        }
    }
}

include!("../generated/command_arguments.rs");
