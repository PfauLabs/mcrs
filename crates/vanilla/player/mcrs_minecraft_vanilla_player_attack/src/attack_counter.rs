use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::{Has, With};
use bevy_ecs::system::{Populated, Query, Res};
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPunch;

use crate::birth_tick::birth_tick;
use crate::ignores_attacks::ignores_attacks;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LastMainHandKind(Option<Kind>);

pub(crate) fn start_counting(
    added: On<Add<AttackCounter>>,
    clock: Option<Res<BirthClock>>,
    mut counters: Query<&mut AttackCounter>,
) {
    if let Ok(mut counter) = counters.get_mut(added.entity) {
        counter.set_if_neq(AttackCounter {
            reset_at: birth_tick(clock.as_deref()),
        });
    }
}

pub(crate) fn reset_on_punch(
    received: On<Received<ServerboundPunch>>,
    clock: Option<Res<BirthClock>>,
    mut players: Query<(
        &mut AttackCounter,
        &PlayerGameMode,
        Option<&Vitals>,
        Has<UnloadedClient>,
    )>,
) {
    if received.packet().is_none() {
        return;
    }
    let Ok((mut counter, mode, vitals, unloaded)) = players.get_mut(received.entity) else {
        return;
    };
    if ignores_attacks(unloaded, mode, vitals) {
        return;
    }
    counter.set_if_neq(AttackCounter {
        reset_at: birth_tick(clock.as_deref()),
    });
}

pub(crate) fn reset_on_main_hand_change(
    clock: Option<Res<BirthClock>>,
    mut players: Populated<
        (
            &mut AttackCounter,
            &mut LastMainHandKind,
            Option<&Slots>,
            Option<&Selected>,
        ),
        With<Player>,
    >,
    kinds: Query<&Kind>,
) {
    let now = birth_tick(clock.as_deref());
    for (mut counter, mut last, slots, selected) in &mut players {
        let held = slots
            .zip(selected)
            .and_then(|(slots, selected)| slots.get(usize::from(selected.0)))
            .and_then(|stack| kinds.get(stack).ok().copied());
        if last.0 != held {
            last.0 = held;
            counter.set_if_neq(AttackCounter { reset_at: now });
        }
    }
}
