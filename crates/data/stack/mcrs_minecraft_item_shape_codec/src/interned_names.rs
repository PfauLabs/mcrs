use alloc::vec::Vec;

use mcrs_minecraft_data_value::DataValueRef;
use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_registry_catalog::{Names, STATIC_REGISTRIES};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};

#[derive(Debug, Default)]
pub struct InternedNames(Vec<ResourceLocationBuf>);

impl InternedNames {
    #[must_use]
    pub fn of<'k, 'v>(
        keys: impl IntoIterator<Item = &'k str>,
        values: impl IntoIterator<Item = DataValueRef<'v>>,
    ) -> Self {
        let mut names = Vec::new();
        for key in keys {
            collect_name(key, &mut names);
        }
        for value in values {
            collect(value, &mut names);
        }
        names.sort();
        names.dedup();
        Self(names)
    }
}

fn collect(value: DataValueRef<'_>, names: &mut Vec<ResourceLocationBuf>) {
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

fn collect_name(text: &str, names: &mut Vec<ResourceLocationBuf>) {
    let text = text.strip_prefix('#').unwrap_or(text);
    names.extend(ResourceLocationBuf::read(text));
}

fn listed(table: NameTable) -> Option<&'static [ResourceLocation<'static>]> {
    STATIC_REGISTRIES
        .iter()
        .find_map(|&(key, names)| match names {
            Names::Listed(listed) if key == table.registry() => Some(listed),
            Names::Listed(_) | Names::Reported => None,
        })
}

impl InternedNames {
    fn interned_id(&self, name: ResourceLocation<'_>) -> Option<u16> {
        let index = self
            .0
            .binary_search_by(|candidate| candidate.as_location().cmp(&name))
            .ok()?;
        u16::try_from(index).ok()
    }

    fn interned_name(&self, id: u16) -> Option<ResourceLocation<'_>> {
        self.0
            .get(usize::from(id))
            .map(ResourceLocationBuf::as_location)
    }
}

impl NameLookup for InternedNames {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        match listed(table) {
            Some(names) => u16::try_from(names.iter().position(|known| *known == name)?).ok(),
            None => self.interned_id(name),
        }
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        match listed(table) {
            Some(names) => names.get(usize::from(id)).copied(),
            None => self.interned_name(id),
        }
    }

    fn tag_id(&self, _table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.interned_id(name)
    }

    fn tag_name(&self, _table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.interned_name(id)
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}
