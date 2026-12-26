use mcrs_minecraft_resource::DEFAULT_NAMESPACE;
use mcrs_minecraft_resource::ResourceLocation;

use crate::name_table::NameTable;

pub trait NameLookup {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16>;

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>>;

    fn tag_id(&self, _table: NameTable, _name: ResourceLocation<'_>) -> Option<u16> {
        None
    }

    fn tag_name(&self, _table: NameTable, _id: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}

pub struct NoNames;

impl NameLookup for NoNames {
    fn id(&self, _table: NameTable, _name: ResourceLocation<'_>) -> Option<u16> {
        None
    }

    fn name(&self, _table: NameTable, _id: u16) -> Option<ResourceLocation<'_>> {
        None
    }
}

const AIR: &str = "air";

#[must_use]
pub fn is_air(item: ResourceLocation<'_>) -> bool {
    item.namespace() == DEFAULT_NAMESPACE && item.path() == AIR
}
