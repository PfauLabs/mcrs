use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_player_swing::{SwingPlayer, SwingSource};
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_protocol_field::{Hand, SwingAnimationKind};
use mcrs_minecraft_swing::{SwingAnimation, SwingKind};

pub(crate) const OPERATOR_LEVEL: u8 = 2;

pub(crate) fn used_slot(hand: Hand, selected: Option<&Selected>) -> Option<u16> {
    match hand {
        Hand::Main => selected.map(|selected| u16::from(selected.0)),
        Hand::Off => Some(OFF_HAND),
    }
}

pub(crate) fn interact_swing(
    player: Entity,
    hand: Hand,
    animation: Option<SwingAnimation>,
) -> SwingPlayer {
    let animation = animation.unwrap_or_default();
    let kind = match animation.kind {
        SwingKind::None => SwingAnimationKind::None,
        SwingKind::Whack => SwingAnimationKind::Whack,
        SwingKind::Stab => SwingAnimationKind::Stab,
    };
    SwingPlayer::new(
        player,
        SwingSource::Interaction,
        hand,
        kind,
        animation.duration.max(0),
    )
}
