use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PatchKey<'name> {
    Unknown(ResourceLocation<'name>),
    Type(ComponentType),
}
