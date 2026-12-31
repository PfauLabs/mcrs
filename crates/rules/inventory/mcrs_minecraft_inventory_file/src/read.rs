use mcrs_minecraft_inventory_player::{HOTBAR, MAIN};
use mcrs_minecraft_item_shape::NameIds;
use mcrs_minecraft_item_stack::{ItemStack, Prototypes};
use mcrs_minecraft_item_stack_saved::{read_saved, read_saved_with_slot};
use mcrs_minecraft_nbt::{CompoundRef, NbtCompound, NbtTag};

use crate::player_file::{
    EQUIPMENT, EQUIPMENT_KEY, EquipmentKey, FILE_KEYS, INVENTORY_KEY, PlayerFile, is_slot_key,
};
use crate::{FileError, PlayerInventoryFile, PlayerItems};

pub fn read<L: NameIds + Prototypes>(
    player: CompoundRef<'_>,
    names: &L,
) -> Result<PlayerInventoryFile, FileError> {
    let file: PlayerFile = mcrs_minecraft_nbt_serde::from_tag(NbtTag::Compound(file_keys(player)))
        .map_err(|_| FileError::BadShape(bad_key(player)))?;
    let mut items = PlayerItems::default();
    for saved in &file.inventory {
        let slotted = read_saved_with_slot(saved, names).map_err(|cause| FileError::Stack {
            key: INVENTORY_KEY,
            cause,
        })?;
        if !MAIN.contains(&u16::from(slotted.slot)) {
            continue;
        }
        if let Some(slot) = items.slots.get_mut(usize::from(slotted.slot)) {
            *slot = Some(ItemStack::normalize(slotted.stack, names));
        }
    }
    for EquipmentKey { key, index } in EQUIPMENT {
        if let Some(saved) = file.equipment.node_compound(key)
            && let Some(slot) = items.slots.get_mut(usize::from(index))
        {
            let template = read_saved(saved, names).map_err(|cause| FileError::Stack {
                key: EQUIPMENT_KEY,
                cause,
            })?;
            *slot = Some(ItemStack::normalize(template, names));
        }
    }
    items.selected = u8::try_from(file.selected_item_slot)
        .ok()
        .filter(|selected| HOTBAR.contains(&u16::from(*selected)))
        .unwrap_or(0);
    let kept_equipment: NbtCompound = file
        .equipment
        .into_iter()
        .filter(|(key, _)| !is_slot_key(key))
        .collect();
    Ok(PlayerInventoryFile {
        items,
        kept_equipment,
    })
}

fn file_keys(player: CompoundRef<'_>) -> NbtCompound {
    player
        .iter()
        .filter(|(key, _)| FILE_KEYS.iter().any(|known| key == *known))
        .map(|(key, tag)| (key, tag.to_tag()))
        .collect()
}

fn bad_key(player: CompoundRef<'_>) -> &'static str {
    FILE_KEYS
        .into_iter()
        .find(|key| {
            let Some(tag) = player.get(key) else {
                return false;
            };
            let mut alone = NbtCompound::new();
            alone.insert(*key, tag.to_tag());
            mcrs_minecraft_nbt_serde::from_tag::<PlayerFile>(NbtTag::Compound(alone)).is_err()
        })
        .unwrap_or(INVENTORY_KEY)
}
