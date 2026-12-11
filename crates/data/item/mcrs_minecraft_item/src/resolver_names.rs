use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_registries::Resolver;
use mcrs_minecraft_resource::ResourceLocation;

pub(crate) struct ResolverNames<'a, C>(pub(crate) &'a C);

impl<C: Resolver> NameLookup for ResolverNames<'_, C> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.number_in(table.registry(), name)
    }

    fn name(&self, _table: NameTable, _id: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.tag_number_in(table.registry(), name)
    }
}
