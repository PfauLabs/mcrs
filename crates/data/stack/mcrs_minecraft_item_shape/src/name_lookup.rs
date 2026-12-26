use mcrs_minecraft_resource::DEFAULT_NAMESPACE;
use mcrs_minecraft_resource::ResourceLocation;

use crate::name_table::NameTable;

pub trait NameLookup {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16>;

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>>;

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16>;

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>>;

    fn lists_tags(&self) -> bool;

    fn tag_members(&self, table: NameTable, id: u16) -> Option<&[u16]>;
}

impl<L: NameLookup> NameLookup for Option<L> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.as_ref()?.id(table, name)
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.as_ref()?.name(table, id)
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.as_ref()?.tag_id(table, name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.as_ref()?.tag_name(table, id)
    }

    fn lists_tags(&self) -> bool {
        self.as_ref().is_some_and(NameLookup::lists_tags)
    }

    fn tag_members(&self, table: NameTable, id: u16) -> Option<&[u16]> {
        self.as_ref()?.tag_members(table, id)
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

const AIR: &str = "air";

#[must_use]
pub fn is_air(item: ResourceLocation<'_>) -> bool {
    item.namespace() == DEFAULT_NAMESPACE && item.path() == AIR
}
