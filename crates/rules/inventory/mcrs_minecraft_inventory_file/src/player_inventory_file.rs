use mcrs_minecraft_nbt::nbt_tag::NbtCompound;

use crate::PlayerItems;

#[derive(Clone, Debug, Default)]
pub struct PlayerInventoryFile {
    pub items: PlayerItems,
    pub kept_equipment: NbtCompound,
}
