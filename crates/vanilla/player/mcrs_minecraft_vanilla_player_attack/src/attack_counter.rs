use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::Has;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_engine_player_swing::{SwingPlayer, SwingSource};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPunch;

use crate::ignores_attacks::ignores_attacks;

pub(crate) fn start_counting(
    added: On<Add<AttackCounter>>,
    clock: Res<BirthClock>,
    mut counters: Query<&mut AttackCounter>,
) {
    if let Ok(mut counter) = counters.get_mut(added.entity) {
        counter.set_if_neq(AttackCounter { reset_at: clock.0 });
    }
}

pub(crate) fn reset_on_punch(
    received: On<Received<ServerboundPunch>>,
    clock: Res<BirthClock>,
    mut players: Query<(
        &mut AttackCounter,
        &PlayerGameMode,
        Has<Dying>,
        Has<UnloadedClient>,
    )>,
) {
    if received.packet().is_none() {
        return;
    }
    let Ok((mut counter, mode, dying, unloaded)) = players.get_mut(received.entity) else {
        return;
    };
    if ignores_attacks(unloaded, mode, dying) {
        return;
    }
    counter.set_if_neq(AttackCounter { reset_at: clock.0 });
}

pub(crate) fn reset_on_swing(
    swing: On<SwingPlayer>,
    clock: Res<BirthClock>,
    mut counters: Query<&mut AttackCounter>,
) {
    if matches!(swing.source, SwingSource::Interaction | SwingSource::Drop)
        && let Ok(mut counter) = counters.get_mut(swing.player)
    {
        counter.set_if_neq(AttackCounter { reset_at: clock.0 });
    }
}
