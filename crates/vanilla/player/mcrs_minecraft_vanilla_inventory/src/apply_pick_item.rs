use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_item_commit::InventoryRequests;
use mcrs_minecraft_engine_item_commit::RequestCommandsExt;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_item_request::RequestId;
use mcrs_minecraft_engine_item_request::RequestPurpose;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_inventory_player::PickPlan;
use mcrs_minecraft_inventory_player::PlayerMode;
use mcrs_minecraft_inventory_player::Probe;
use mcrs_minecraft_inventory_player::plan_pick;
use mcrs_minecraft_inventory_transaction::Op;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::Patch;
use mcrs_minecraft_player_holders::HeldSlotResend;
use mcrs_minecraft_player_holders::PlayerHolders;

use crate::apply_creative_set::despawn_if_rejected;
use crate::apply_creative_set::is_creative;

pub(crate) fn apply_pick_item(
    In((player, pick)): In<(Entity, ItemStack)>,
    mut players: Query<(&Slots, &mut Selected, Option<&PlayerGameMode>), With<PlayerHolders>>,
    shapes: Query<(&Kind, &Patch)>,
    stacks: Stacks,
    requests: Option<Res<InventoryRequests>>,
    mut resend: MessageWriter<HeldSlotResend>,
    mut commands: Commands,
) {
    let Some(requests) = requests else {
        return;
    };
    let Ok((slots, mut selected, game_mode)) = players.get_mut(player) else {
        return;
    };
    let mode = if is_creative(game_mode) {
        PlayerMode::Creative
    } else {
        PlayerMode::NotCreative
    };
    let probe = |slot: u16| {
        let Some(stack) = slots.get(usize::from(slot)) else {
            return Probe::Empty;
        };
        if shapes
            .get(stack)
            .is_ok_and(|(kind, patch)| *kind == pick.kind() && **patch == *pick.patch())
        {
            return Probe::Match;
        }
        let view = stacks.view(stack);
        let held: Option<Enchantments<'_>> = view.as_ref().and_then(Holds::get);
        if held.is_some_and(|enchantments| !enchantments.is_empty()) {
            Probe::Enchanted
        } else {
            Probe::Plain
        }
    };
    let plan = plan_pick(selected.0, mode, probe);
    let slot_of = |index: u16| SlotRef {
        holder: player,
        index,
    };
    let id = RequestId {
        source: requests.source,
        serial: RequestPurpose::Pick.serial(),
    };
    let (hotbar, request, spawned) = match plan {
        PickPlan::Stay => (selected.0, None, None),
        PickPlan::Select(hotbar) => (hotbar, None, None),
        PickPlan::Swap { hotbar, from } => {
            let swap = Op::Swap {
                left: slot_of(u16::from(hotbar)),
                right: slot_of(from),
            };
            (hotbar, Some(Request::new(id).with(swap)), None)
        }
        PickPlan::Create { hotbar, displaced } => {
            let spawned = commands.spawn_stack(pick.clone()).id();
            let target = slot_of(u16::from(hotbar));
            let mut request = Request::new(id);
            if let Some(empty) = displaced {
                request = request.with(Op::Swap {
                    left: target,
                    right: slot_of(empty),
                });
            }
            let set = Op::Set {
                slot: target,
                stack: Some(spawned),
                count: 1,
            };
            (hotbar, Some(request.with(set)), Some(spawned))
        }
    };
    selected.set_if_neq(Selected(hotbar));
    resend.write(HeldSlotResend { player });
    if let Some(request) = request {
        commands.entity(player).request(request);
    }
    if let Some(spawned) = spawned {
        commands.queue(move |world: &mut World| despawn_if_rejected(world, player, spawned, id));
    }
}
