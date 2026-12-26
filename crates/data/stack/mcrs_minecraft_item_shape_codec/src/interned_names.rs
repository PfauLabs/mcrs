use alloc::vec::Vec;

use mcrs_minecraft_data_value::DataValueRef;
use mcrs_minecraft_item_shape::{NameLookup, NameTable};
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

impl NameLookup for InternedNames {
    fn id(&self, _table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        let index = self
            .0
            .binary_search_by(|candidate| candidate.as_location().cmp(&name))
            .ok()?;
        u16::try_from(index).ok()
    }

    fn name(&self, _table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0
            .get(usize::from(id))
            .map(ResourceLocationBuf::as_location)
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.id(table, name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.name(table, id)
    }
}
