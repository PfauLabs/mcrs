use mcrs_minecraft_item_shape::{NameIds, NameTable};
use mcrs_minecraft_resource::ResourceLocation;

use crate::test_registries::test_registries;

pub struct RegistryLookup;

impl NameIds for RegistryLookup {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        test_registries().id_of(table.registry(), name)
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        test_registries().tag_id_of(table.registry(), name)
    }
}
