use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_registries::Namer;
use mcrs_minecraft_resource::ResourceLocation;

pub(crate) struct NamerNames<'a, C>(pub(crate) &'a C);

impl<C: Namer> NameLookup for NamerNames<'_, C> {
    fn id(&self, _table: NameTable, _name: ResourceLocation<'_>) -> Option<u16> {
        None
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.name_in(table.registry(), id)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.tag_name_in(table.registry(), id)
    }
}
