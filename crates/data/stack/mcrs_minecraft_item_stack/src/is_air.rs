use mcrs_minecraft_resource::DEFAULT_NAMESPACE;
use mcrs_minecraft_resource::ResourceLocation;

const AIR: &str = "air";

pub(crate) fn is_air(item: ResourceLocation<'_>) -> bool {
    item.namespace() == DEFAULT_NAMESPACE && item.path() == AIR
}
