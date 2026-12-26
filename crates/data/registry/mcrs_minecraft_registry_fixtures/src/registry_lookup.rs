use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_resource::ResourceLocation;

use crate::test_registries::test_registries;

pub struct RegistryLookup;

impl NameLookup for RegistryLookup {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        test_registries().id_of(table.registry(), name)
    }

    fn name(&self, _: NameTable, _: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        test_registries().tag_id_of(table.registry(), name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        Some(
            test_registries()
                .tag_name_of(table.registry(), id)?
                .as_location(),
        )
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}
