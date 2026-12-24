use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_protocol_field::Hand;

pub(crate) fn hand_slot(selected: Option<&Selected>, hand: Hand) -> u16 {
    match hand {
        Hand::Main => u16::from(selected.map_or(0, |selected| selected.0)),
        Hand::Off => OFF_HAND,
    }
}

pub(crate) fn hand_stack(
    slots: Option<&Slots>,
    selected: Option<&Selected>,
    hand: Hand,
) -> Option<Entity> {
    slots?.get(usize::from(hand_slot(selected, hand)))
}
