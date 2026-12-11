use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_registries::{Namer, Resolver};
use mcrs_minecraft_resource::ResourceLocation;

pub(crate) struct RegistryNames<'a, C>(pub(crate) &'a C);

impl<C: Resolver + Namer> NameLookup for RegistryNames<'_, C> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.number_in(table.registry(), name)
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.name_in(table.registry(), id)
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.tag_number_in(table.registry(), name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.tag_name_in(table.registry(), id)
    }
}
