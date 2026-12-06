use bevy_ecs::component::Component;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(crate) struct KeptEquipment(pub(crate) NbtCompound);
