use mcrs_minecraft_datapack::{PackFiles, Typed};
use mcrs_minecraft_registries::{DataRegistryValue, Declaration};
use mcrs_minecraft_resource::{Registered, ResourceLocationBuf};

#[derive(Default)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::prelude::Resource))]
pub struct RegistryAdditions {
    pub declarations: Vec<Declaration>,
    pub embedded_packs: Vec<String>,
    pub files: PackFiles,
    pub local_packs: Vec<String>,
}

pub fn insert_entry<V: DataRegistryValue>(
    files: &mut PackFiles,
    pack: &str,
    name: &ResourceLocationBuf,
    value: V::Named,
) where
    V::Named: Send + Sync,
{
    let registry = <V::Registry as Registered>::REGISTRY.location();
    let path = mcrs_minecraft_datapack::entry_path(registry.path(), name);
    files.insert_value(pack, path, Typed::new(value));
}
