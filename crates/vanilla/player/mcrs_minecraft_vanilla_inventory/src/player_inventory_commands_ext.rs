use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::system::In;
use bevy_ecs::system::IntoSystem;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::HolderCommandsExt;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item_commit::InventoryRequests;
use mcrs_minecraft_engine_item_commit::RequestCommandsExt;
use mcrs_minecraft_engine_item_request::RequestId;
use mcrs_minecraft_engine_item_request::RequestPurpose;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_inventory_file::PlayerItems;
use mcrs_minecraft_inventory_player::HOTBAR;
use mcrs_minecraft_item_entity::Cause;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_player_holders::HandAction;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_player_holders::restore_holders;
use mcrs_minecraft_pose::Pose;

use crate::apply_creative_set::apply_creative_set;
use crate::apply_creative_set::apply_set_slot;
use crate::apply_creative_set::fits;
use crate::apply_creative_set::is_creative;
use crate::apply_pick_item::apply_pick_item;
use crate::launch_drops::eye_height_of;
use crate::launch_drops::launch_from_player;

pub trait PlayerInventoryCommandsExt {
    fn hand_action(&mut self, action: HandAction) -> &mut Self;

    fn select_slot(&mut self, slot: u8) -> &mut Self;

    fn creative_set(&mut self, slot: SlotRef, stack: Option<ItemStack>) -> &mut Self;

    fn set_slot(&mut self, slot: SlotRef, stack: Option<ItemStack>) -> &mut Self;

    fn creative_drop(&mut self, stack: ItemStack) -> &mut Self;

    fn pick_item(&mut self, stack: ItemStack) -> &mut Self;

    fn clear_items(&mut self) -> &mut Self;

    fn restore_items(&mut self, items: PlayerItems) -> &mut Self;
}

impl PlayerInventoryCommandsExt for EntityCommands<'_> {
    fn hand_action(&mut self, action: HandAction) -> &mut Self {
        queue_system(self, apply_hand_action, move |player| (player, action))
    }

    fn select_slot(&mut self, slot: u8) -> &mut Self {
        queue_system(self, apply_selected_slot, move |player| (player, slot))
    }

    fn creative_set(&mut self, slot: SlotRef, stack: Option<ItemStack>) -> &mut Self {
        queue_system(self, apply_creative_set, move |player| {
            (player, slot, stack)
        })
    }

    fn set_slot(&mut self, slot: SlotRef, stack: Option<ItemStack>) -> &mut Self {
        queue_system(self, apply_set_slot, move |player| (player, slot, stack))
    }

    fn creative_drop(&mut self, stack: ItemStack) -> &mut Self {
        queue_system(self, apply_creative_drop, move |player| (player, stack))
    }

    fn pick_item(&mut self, stack: ItemStack) -> &mut Self {
        queue_system(self, apply_pick_item, move |player| (player, stack))
    }

    fn clear_items(&mut self) -> &mut Self {
        queue_system(self, clear_items, |player| player)
    }

    fn restore_items(&mut self, items: PlayerItems) -> &mut Self {
        queue_system(self, restore_holders, move |player| (player, items))
    }
}

fn queue_system<'commands, 'world, T, M, S>(
    commands: &'commands mut EntityCommands<'world>,
    system: S,
    input: impl FnOnce(Entity) -> T + Send + 'static,
) -> &'commands mut EntityCommands<'world>
where
    T: Send + 'static,
    S: IntoSystem<In<T>, (), M> + Send + 'static,
{
    commands.queue_silenced(move |entity: EntityWorldMut| {
        let player = entity.id();
        let applied = entity
            .into_world_mut()
            .run_system_cached_with(system, input(player));
        if let Err(error) = applied {
            tracing::warn!(%error, "an inventory command did not apply");
        }
    })
}

fn apply_hand_action(
    In((player, action)): In<(Entity, HandAction)>,
    players: Query<(&Slots, &Selected, Option<&PlayerGameMode>), With<PlayerHolders>>,
    counts: Query<&Count>,
    requests: Option<Res<InventoryRequests>>,
    mut commands: Commands,
) {
    let Some(requests) = requests else {
        return;
    };
    let Ok((slots, selected, game_mode)) = players.get(player) else {
        return;
    };
    if game_mode.is_some_and(|game_mode| game_mode.0 == GameMode::Spectator) {
        return;
    }
    let purpose = match action {
        HandAction::DropOne | HandAction::DropStack => RequestPurpose::HandDrop,
        HandAction::SwapHands => RequestPurpose::HandSwap,
    };
    let id = RequestId {
        source: requests.source,
        serial: purpose.serial(),
    };
    let held_count = slots
        .selected(*selected)
        .and_then(|stack| counts.get(stack).ok())
        .map(|count| count.get());
    let Some(request) = action.request(player, slots, *selected, held_count, id) else {
        return;
    };
    commands.entity(player).request(request);
}

fn apply_selected_slot(
    In((player, slot)): In<(Entity, u8)>,
    mut players: Query<&mut Selected, With<PlayerHolders>>,
) {
    if !HOTBAR.contains(&u16::from(slot)) {
        return;
    }
    if let Ok(mut selected) = players.get_mut(player) {
        selected.set_if_neq(Selected(slot));
    }
}

fn apply_creative_drop(
    In((player, stack)): In<(Entity, ItemStack)>,
    players: Query<
        (
            Option<&PlayerGameMode>,
            Option<&Transform>,
            Option<&Pose>,
            Option<&Attributes>,
            Option<&GameProfile>,
        ),
        With<PlayerHolders>,
    >,
    table: Res<ItemTable>,
    mut commands: Commands,
) {
    let Ok((game_mode, transform, pose, attributes, profile)) = players.get(player) else {
        return;
    };
    if !is_creative(game_mode) || !fits(Some(&stack), &table) {
        return;
    }
    let entity = commands.spawn_stack(stack);
    let eye_height = eye_height_of(pose, attributes);
    launch_from_player(entity, transform, eye_height, profile, Cause::Throw);
}

fn clear_items(
    In(player): In<Entity>,
    players: Query<&PlayerHolders>,
    holder_slots: Query<&Slots>,
    mut commands: Commands,
) {
    let Ok(holders) = players.get(player) else {
        return;
    };
    for holder in [
        player,
        holders.cursor,
        holders.craft_grid,
        holders.craft_result,
    ] {
        if let Ok(slots) = holder_slots.get(holder) {
            commands
                .entity(holder)
                .load_inventory(vec![None; slots.len()]);
        }
    }
}
