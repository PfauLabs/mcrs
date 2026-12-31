use alloc::vec::Vec;
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_shared::{
    CaptureCause, PersistScope, PersistedAppExt, PersistedError, PersistedRegistrationError,
};
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::SlotStack;
use mcrs_minecraft_nbt::{NbtTag, TagRef};

use crate::EnderItems;
use crate::player_file_codec::decode_error;
use crate::player_file_codec::encode_error;
use crate::player_file_codec::registry_names;

const ENDER_SLOTS: u8 = 27;

const ENDER_ITEMS: &str = "EnderItems";

pub(crate) fn register_ender_items(app: &mut App) -> Result<(), PersistedRegistrationError> {
    app.register_persisted_codec(
        &[ENDER_ITEMS],
        PersistScope::Persisted,
        capture_ender_items,
        apply_ender_items,
    )
}

fn slot_stacks(
    tag: TagRef<'_>,
    names: &RegistryNames<'_>,
) -> Result<Vec<SlotStack<ItemStack>>, PersistedError> {
    let TagRef::List(entries) = tag else {
        return Err(decode_error(ENDER_ITEMS, "expected a list of slot stacks"));
    };
    entries
        .iter()
        .map(|entry| {
            let TagRef::Compound(compound) = entry else {
                return Err(decode_error(ENDER_ITEMS, "expected a slot stack compound"));
            };
            let slotted = mcrs_minecraft_item_stack_saved::read_saved_with_slot(
                &compound.to_compound(),
                names,
            )
            .map_err(|error| decode_error(ENDER_ITEMS, error))?;
            Ok(SlotStack {
                slot: slotted.slot,
                stack: ItemStack::normalize(slotted.stack, names),
            })
        })
        .collect()
}

fn capture_ender_items(
    world: &World,
    holder: Entity,
    _: CaptureCause,
) -> Result<Option<NbtTag>, PersistedError> {
    let Some(items) = world.get::<EnderItems>(holder) else {
        return Ok(None);
    };
    let names = registry_names(world).map_err(|missing| encode_error(ENDER_ITEMS, missing))?;
    let list = items
        .0
        .iter()
        .map(|slotted| {
            mcrs_minecraft_item_stack_saved::write_saved_with_slot(
                slotted.slot,
                slotted.stack.as_template(),
                &names,
            )
            .map(NbtTag::Compound)
            .map_err(|error| encode_error(ENDER_ITEMS, error))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(NbtTag::from(list)))
}

fn apply_ender_items(
    world: &mut World,
    holder: Entity,
    tag: TagRef<'_>,
) -> Result<(), PersistedError> {
    let names = registry_names(world).map_err(|missing| decode_error(ENDER_ITEMS, missing))?;
    let mut items = slot_stacks(tag, &names)?;
    items.retain(|slotted| slotted.slot < ENDER_SLOTS);
    world
        .get_entity_mut(holder)
        .map_err(|_| PersistedError::NoEntity(holder))?
        .insert(EnderItems(items));
    Ok(())
}
