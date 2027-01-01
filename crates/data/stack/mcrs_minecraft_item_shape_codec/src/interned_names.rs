use alloc::borrow::Cow;
use alloc::vec::Vec;
use core::cmp::Ordering;

use mcrs_minecraft_data_value::DataValueRef;
use mcrs_minecraft_item_shape::{IdNames, NameIds, NameTable};
use mcrs_minecraft_registry_catalog::{Names, STATIC_REGISTRIES};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};

use crate::stack_key::TAG_MARKER;

#[derive(Debug)]
enum Name<'v> {
    Borrowed(ResourceLocation<'v>),
    Owned(ResourceLocationBuf),
}

impl Name<'_> {
    fn location(&self) -> ResourceLocation<'_> {
        match self {
            Self::Borrowed(name) => *name,
            Self::Owned(name) => name.as_location(),
        }
    }

    fn order(&self, other: &Self) -> Ordering {
        self.location().cmp(&other.location())
    }
}

#[derive(Debug, Default)]
pub struct InternedNames<'v>(Vec<Name<'v>>);

impl<'v> InternedNames<'v> {
    #[must_use]
    pub fn of(
        keys: impl IntoIterator<Item = Cow<'v, str>>,
        values: impl IntoIterator<Item = DataValueRef<'v>>,
    ) -> Self {
        let mut names = Vec::new();
        for key in keys {
            collect_name(key, &mut names);
        }
        for value in values {
            collect(value, &mut names);
        }
        names.sort_unstable_by(Name::order);
        names.dedup_by(|name, kept| name.location() == kept.location());
        Self(names)
    }
}

fn collect<'v>(value: DataValueRef<'v>, names: &mut Vec<Name<'v>>) {
    if let Some(text) = value.as_str() {
        collect_name(text, names);
    }
    for item in value.items().into_iter().flatten() {
        collect(item, names);
    }
    for (key, value) in value.entries().into_iter().flatten() {
        collect_name(key, names);
        collect(value, names);
    }
}

fn unmarked(text: &str) -> &str {
    text.strip_prefix(TAG_MARKER).unwrap_or(text)
}

fn collect_name<'v>(text: Cow<'v, str>, names: &mut Vec<Name<'v>>) {
    names.extend(match text {
        Cow::Borrowed(text) => ResourceLocation::parse(unmarked(text)).map(Name::Borrowed),
        Cow::Owned(text) => {
            ResourceLocation::parse(unmarked(&text)).map(|name| Name::Owned(name.to_buf()))
        }
    });
}

#[derive(Clone, Copy)]
struct Listed {
    names: &'static [ResourceLocation<'static>],
    id: fn(ResourceLocation<'_>) -> Option<u16>,
}

const fn same_text(mut a: &[u8], mut b: &[u8]) -> bool {
    while let ([first, rest_a @ ..], [second, rest_b @ ..]) = (a, b) {
        if *first != *second {
            return false;
        }
        (a, b) = (rest_a, rest_b);
    }
    a.is_empty() && b.is_empty()
}

const fn find_listed(registry: ResourceLocation<'static>) -> Option<Listed> {
    let mut registries = STATIC_REGISTRIES;
    while let [(key, names), rest @ ..] = registries {
        if let Names::Listed { names, id } = *names
            && same_text(key.namespace().as_bytes(), registry.namespace().as_bytes())
            && same_text(key.path().as_bytes(), registry.path().as_bytes())
        {
            return Some(Listed { names, id });
        }
        registries = rest;
    }
    None
}

static LISTED: [Option<Listed>; NameTable::ALL.len()] = {
    let mut listed = [None; NameTable::ALL.len()];
    let mut slots = listed.as_mut_slice();
    let mut tables: &[NameTable] = &NameTable::ALL;
    while let ([slot, slots_rest @ ..], [table, tables_rest @ ..]) = (slots, tables) {
        *slot = find_listed(table.registry());
        slots = slots_rest;
        tables = tables_rest;
    }
    listed
};

fn listed(table: NameTable) -> Option<Listed> {
    LISTED.get(table as usize).copied().flatten()
}

impl InternedNames<'_> {
    fn interned_id(&self, name: ResourceLocation<'_>) -> Option<u16> {
        let index = self
            .0
            .binary_search_by(|candidate| candidate.location().cmp(&name))
            .ok()?;
        u16::try_from(index).ok()
    }

    fn interned_name(&self, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.get(usize::from(id)).map(Name::location)
    }
}

impl NameIds for InternedNames<'_> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        match listed(table) {
            Some(listed) => (listed.id)(name),
            None => self.interned_id(name),
        }
    }

    fn tag_id(&self, _table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.interned_id(name)
    }
}

impl IdNames for InternedNames<'_> {
    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        match listed(table) {
            Some(listed) => listed.names.get(usize::from(id)).copied(),
            None => self.interned_name(id),
        }
    }

    fn tag_name(&self, _table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.interned_name(id)
    }
}
