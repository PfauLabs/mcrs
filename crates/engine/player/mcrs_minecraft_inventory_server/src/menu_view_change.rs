use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use bevy_ecs::message::MessageId;

use crate::InventoryInput;

#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuViewChange {
    Resend {
        menu: Entity,
    },
    Click {
        menu: Entity,
        input: MessageId<InventoryInput>,
    },
    CreativeSet {
        player: Entity,
        input: MessageId<InventoryInput>,
    },
    RejectedSwap {
        player: Entity,
        selected: u8,
    },
}
