use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_protocol_field::Hand;

use crate::active_use::{ActiveUse, ItemInUse};
use crate::correction::MispredictedSlots;
use crate::end_use::cancelled;
use crate::hand_slot::{hand_slot, hand_stack};

pub trait ItemUseCommandsExt {
    fn start_item_use(&mut self, hand: Hand) -> &mut Self;
}

impl ItemUseCommandsExt for EntityCommands<'_> {
    fn start_item_use(&mut self, hand: Hand) -> &mut Self {
        self.queue_silenced(move |mut user: EntityWorldMut| start(&mut user, hand))
    }
}

fn start(user: &mut EntityWorldMut, hand: Hand) {
    let watches = user
        .get::<PlayerGameMode>()
        .is_some_and(|mode| mode.0 == GameMode::Spectator);
    if watches || user.contains::<Dying>() || user.contains::<UnloadedClient>() {
        return;
    }
    let Some(stack) = hand_stack(user.get::<Slots>(), user.get::<Selected>(), hand) else {
        return;
    };
    let now = *user.resource::<BirthClock>();
    let Some(mut active) = user.get_mut::<ActiveUse>() else {
        return;
    };
    let last = active.get();
    active.set_if_neq(ActiveUse::new(ItemInUse {
        hand,
        stack,
        start: now.0,
    }));
    let slot = hand_slot(user.get::<Selected>(), hand);
    if let Some(mut mispredicted) = user.get_mut::<MispredictedSlots>() {
        let next = mispredicted.with_used(slot);
        mispredicted.set_if_neq(next);
    }
    if let Some(last) = last {
        user.trigger(|entity| cancelled(entity, last, now));
    }
}
