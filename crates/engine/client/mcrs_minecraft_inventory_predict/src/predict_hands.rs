use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_item_commit::RequestCommandsExt;
use mcrs_minecraft_engine_item_request::RequestId;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_inventory_input::HandInput;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_player_holders::HandAction;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_wire::VarInt;
use mcrs_voxel::BlockPos;

use crate::click_request_id::ClickPurpose;
use crate::click_request_id::ClickSource;
use crate::outbox::Outbox;
use crate::outbox::Outgoing;

pub(crate) fn predict_hands(mut inputs: MessageReader<HandInput>, mut commands: Commands) {
    for input in inputs.read() {
        commands.run_system_cached_with(predict_hand, *input);
    }
}

fn predict_hand(
    In(input): In<HandInput>,
    players: Query<(&Slots, &Selected, Option<&PlayerGameMode>), With<PlayerHolders>>,
    counts: Query<&Count>,
    source: Option<Res<ClickSource>>,
    mut outbox: ResMut<Outbox>,
    mut commands: Commands,
) {
    let Ok((slots, selected, game_mode)) = players.get(input.viewer) else {
        return;
    };
    if game_mode.is_some_and(|game_mode| game_mode.0 == GameMode::Spectator) {
        return;
    }
    if input.action != HandAction::SwapHands
        && let Some(source) = source
    {
        let id = RequestId {
            source: source.0,
            serial: ClickPurpose::Hand.serial(),
        };
        let held_count = slots
            .selected(*selected)
            .and_then(|stack| counts.get(stack).ok())
            .map(|count| count.get());
        if let Some(request) =
            (input.action).request(input.viewer, slots, *selected, held_count, id)
        {
            commands.entity(input.viewer).request(request);
        }
    }
    let action = match input.action {
        HandAction::DropOne => PlayerAction::DropItem,
        HandAction::DropStack => PlayerAction::DropAllItems,
        HandAction::SwapHands => PlayerAction::SwapItemWithOffhand,
    };
    outbox.0.push(Outgoing::Action(ServerboundPlayerAction {
        action,
        pos: BlockPos::new(0, 0, 0),
        direction: Direction::Down,
        sequence: VarInt(0),
    }));
}
