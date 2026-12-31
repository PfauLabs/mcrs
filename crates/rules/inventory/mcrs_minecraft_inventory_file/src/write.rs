use mcrs_minecraft_inventory_player::MAIN;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_stack_saved::{write_saved, write_saved_with_slot};
use mcrs_minecraft_nbt::{NbtCompound, NbtTag};

use crate::player_file::{EQUIPMENT, EQUIPMENT_KEY, EquipmentKey, INVENTORY_KEY, PlayerFile};
use crate::{FileError, PlayerInventoryFile};

pub fn write<L: NameIds + IdNames>(
    file: &PlayerInventoryFile,
    names: &L,
    player: &mut NbtCompound,
) -> Result<(), FileError> {
    let items = &file.items;
    let mut saved_file = PlayerFile {
        selected_item_slot: i32::from(items.selected),
        ..PlayerFile::default()
    };
    let main = items.slots.iter().take(usize::from(MAIN.end));
    for (slot, stack) in (0..=u8::MAX).zip(main) {
        let Some(stack) = stack else {
            continue;
        };
        let saved = write_saved_with_slot(slot, stack.as_template(), names).map_err(|cause| {
            FileError::Stack {
                key: INVENTORY_KEY,
                cause,
            }
        })?;
        saved_file.inventory.push(saved);
    }
    for EquipmentKey { key, index } in EQUIPMENT {
        if let Some(Some(stack)) = items.slots.get(usize::from(index)) {
            let saved =
                write_saved(stack.as_template(), names).map_err(|cause| FileError::Stack {
                    key: EQUIPMENT_KEY,
                    cause,
                })?;
            saved_file.equipment.insert(key, NbtTag::Compound(saved));
        }
    }
    for (key, saved) in &file.kept_equipment.child_tags {
        saved_file.equipment.insert(key, saved.clone());
    }
    let Ok(NbtTag::Compound(written)) = mcrs_minecraft_nbt_serde::to_nbt_tag(&saved_file) else {
        return Err(FileError::NotACompound);
    };
    if written.node(EQUIPMENT_KEY).is_none() {
        player.child_tags.retain(|(key, _)| key != EQUIPMENT_KEY);
    }
    for (key, tag) in written.child_tags {
        player.insert(&key, tag);
    }
    Ok(())
}
