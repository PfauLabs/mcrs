use alloc::vec::Vec;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemTableInputs {
    names: [Vec<ResourceLocationBuf>; NameTable::ALL.len()],
    tags: [Vec<TagName>; NameTable::ALL.len()],
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TagName {
    id: u16,
    name: ResourceLocationBuf,
}

impl ItemTableInputs {
    #[must_use]
    pub fn of(registries: &Registries) -> Self {
        Self {
            names: NameTable::ALL.map(|table| names(registries, table)),
            tags: NameTable::ALL.map(|table| tag_names(registries, table)),
        }
    }
}

fn names(registries: &Registries, table: NameTable) -> Vec<ResourceLocationBuf> {
    registries
        .names_of(table.registry())
        .map(|names| names.iter().cloned().collect())
        .unwrap_or_default()
}

fn tag_names(registries: &Registries, table: NameTable) -> Vec<TagName> {
    let key = table.registry();
    (0..=u16::MAX)
        .map_while(|id| Some((id, registries.tag_name_of(key, id)?)))
        .filter(|(id, name)| registries.tag_id_of(key, *name) == Some(*id))
        .map(|(id, name)| TagName {
            id,
            name: name.clone(),
        })
        .collect()
}
