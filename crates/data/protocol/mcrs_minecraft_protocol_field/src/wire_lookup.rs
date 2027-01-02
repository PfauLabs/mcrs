use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::{
    Registered, ResourceKeyBuf, ResourceLocation, ResourceLocationBuf, TagKeyBuf,
};
use mcrs_minecraft_resource_id::{Id, TagId};
use mcrs_minecraft_resource_id::{Namer, ResolveError, Resolver};
use mcrs_minecraft_wire::BlockStates;

#[derive(Clone, Copy)]
pub struct WireLookup<'a> {
    registries: &'a Registries,
    blocks: Option<&'a BlockDefinitions>,
}

impl<'a> WireLookup<'a> {
    pub fn new(registries: &'a Registries) -> Self {
        WireLookup {
            registries,
            blocks: None,
        }
    }

    pub fn with_blocks(mut self, blocks: &'a BlockDefinitions) -> Self {
        self.blocks = Some(blocks);
        self
    }
}

impl Resolver for WireLookup<'_> {
    fn id<R: Registered>(&self, key: &ResourceKeyBuf<R>) -> Result<Id<R>, ResolveError> {
        self.registries.id(key)
    }

    fn tag<R: Registered>(&self, tag: &TagKeyBuf<R>) -> Result<TagId<R>, ResolveError> {
        self.registries.tag(tag)
    }

    fn number_in(&self, registry: ResourceLocation<'_>, name: ResourceLocation<'_>) -> Option<u16> {
        self.registries.number_in(registry, name)
    }

    fn tag_number_in(
        &self,
        registry: ResourceLocation<'_>,
        name: ResourceLocation<'_>,
    ) -> Option<u16> {
        self.registries.tag_number_in(registry, name)
    }
}

impl Namer for WireLookup<'_> {
    fn name<R: Registered>(&self, id: Id<R>) -> Option<&ResourceLocationBuf> {
        Namer::name(self.registries, id)
    }

    fn tag_name<R: Registered>(&self, tag: TagId<R>) -> Option<&ResourceLocationBuf> {
        self.registries.tag_name(tag)
    }

    fn name_in(&self, registry: ResourceLocation<'_>, number: u16) -> Option<ResourceLocation<'_>> {
        self.registries.name_in(registry, number)
    }

    fn tag_name_in(
        &self,
        registry: ResourceLocation<'_>,
        number: u16,
    ) -> Option<ResourceLocation<'_>> {
        self.registries.tag_name_in(registry, number)
    }
}

impl WireLookup<'_> {
    fn blocks(&self) -> Result<&BlockDefinitions, ResolveError> {
        self.blocks
            .ok_or_else(|| ResolveError::new("a block state needs the block definitions"))
    }
}

impl BlockStates for WireLookup<'_> {
    fn block_state(
        &self,
        id: u16,
    ) -> Result<(ResourceLocationBuf, Vec<(String, String)>), ResolveError> {
        self.blocks()?
            .properties_of(id)
            .ok_or_else(|| ResolveError::new(format!("no block state has id {id}")))
    }

    fn block_state_id(
        &self,
        block: &ResourceLocationBuf,
        properties: &[(&str, &str)],
    ) -> Result<u16, ResolveError> {
        self.blocks()?
            .state_id_of(block, properties)
            .ok_or_else(|| ResolveError::new(format!("{block} has no block state {properties:?}")))
    }
}
