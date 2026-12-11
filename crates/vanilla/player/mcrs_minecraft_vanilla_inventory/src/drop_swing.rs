use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_item_commit::RequestDrop;
use mcrs_minecraft_engine_player_swing::SwingPlayer;

use mcrs_minecraft_engine_item_commit::InventoryRequests;
use mcrs_minecraft_engine_item_request::RequestPurpose;

pub(crate) fn swing_on_hand_drop(
    mut drops: MessageReader<RequestDrop>,
    requests: Option<Res<InventoryRequests>>,
    mut swings: MessageWriter<SwingPlayer>,
) {
    let Some(requests) = requests else {
        return;
    };
    for drop in drops.read() {
        if drop.id.source != requests.source || drop.id.serial != RequestPurpose::HandDrop.serial()
        {
            continue;
        }
        swings.write(SwingPlayer::default_main(drop.holder));
    }
}
