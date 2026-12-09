use mcrs_minecraft_resource::ResourceLocation;

use crate::BuiltinKey;
use mcrs_minecraft_item_component_key::component_type::ComponentType;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PatchKey<'name> {
    Builtin(BuiltinKey),
    Undecoded(ResourceLocation<'name>),
    UndecodedWire(ComponentType),
    Custom(&'static str),
}
