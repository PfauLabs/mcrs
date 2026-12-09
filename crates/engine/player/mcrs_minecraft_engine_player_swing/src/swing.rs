use alloc::vec::Vec;
use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageReader};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_item::component::SwingAnimationKind;
use mcrs_minecraft_motion_state::CORPSE_REMOVAL_TICKS;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_replication::SwingRecipients;
use mcrs_minecraft_swing::{SwingModifiers, SwingTracker};

use mcrs_minecraft_engine_player_state::{LoadedClientTickSet, PlayerFileState};

const DEFAULT_DURATION: i32 = 6;

pub struct PlayerSwingPlugin;

impl Plugin for PlayerSwingPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<Player, PlayerSwing>() {
            tracing::error!("a player does not require its swing state: {error}");
        }
        app.add_message::<SwingPlayer>();
        app.configure_sets(
            FixedUpdate,
            (
                (TickSet::ClientInput, TickSet::Simulate, TickSet::Project).chain(),
                SwingSimulateSet
                    .in_set(TickSet::Simulate)
                    .after(LoadedClientTickSet),
            ),
        );
        app.add_systems(
            FixedUpdate,
            apply_player_swings
                .run_if(on_message::<SwingPlayer>)
                .in_set(TickSet::Project),
        );
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SwingSimulateSet;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerSwing(pub SwingTracker);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum SwingEligibility {
    #[default]
    AliveActor,
    CommandTarget,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SwingPlayer {
    pub player: Entity,
    pub hand: Hand,
    pub animation: SwingAnimationKind,
    pub duration: i32,
    pub recipients: SwingRecipients,
    pub eligibility: SwingEligibility,
}

impl SwingPlayer {
    #[must_use]
    pub const fn new(
        player: Entity,
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
    ) -> Self {
        Self {
            player,
            hand,
            animation,
            duration,
            recipients: SwingRecipients::Observers,
            eligibility: SwingEligibility::AliveActor,
        }
    }

    #[must_use]
    pub const fn default_main(player: Entity) -> Self {
        Self::new(
            player,
            Hand::Main,
            SwingAnimationKind::Whack,
            DEFAULT_DURATION,
        )
    }

    #[must_use]
    pub const fn command(
        player: Entity,
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
    ) -> Self {
        Self {
            player,
            hand,
            animation,
            duration,
            recipients: SwingRecipients::SelfAndObservers,
            eligibility: SwingEligibility::CommandTarget,
        }
    }
}

#[derive(Resource, Default)]
pub struct PendingPlayerSwings {
    swings: Vec<SwingPlayer>,
}

impl PendingPlayerSwings {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.swings.is_empty()
    }

    pub fn drain(&mut self) -> impl Iterator<Item = SwingPlayer> + '_ {
        self.swings.drain(..)
    }
}

fn player_can_swing(
    eligibility: SwingEligibility,
    mode: Option<&PlayerGameMode>,
    vitals: Option<&Vitals>,
) -> bool {
    match eligibility {
        SwingEligibility::AliveActor => {
            let spectator = mode.is_some_and(|mode| mode.0 == GameMode::Spectator);
            let dead = vitals.is_some_and(|vitals| !vitals.is_alive());
            !spectator && !dead
        }
        SwingEligibility::CommandTarget => {
            let corpse_removed = vitals
                .and_then(|vitals| vitals.death_time)
                .is_some_and(|death_time| death_time >= CORPSE_REMOVAL_TICKS);
            !corpse_removed
        }
    }
}

fn swing_modifiers_for_player(state: Option<&PlayerFileState>) -> SwingModifiers {
    let Some(state) = state else {
        return SwingModifiers::default();
    };
    SwingModifiers::from_effects(
        state
            .active_effects
            .iter()
            .filter(|effect| effect.duration == -1 || effect.duration > 0)
            .map(|effect| (effect.id.as_str(), effect.amplifier)),
    )
}

fn apply_player_swings(
    mut requests: MessageReader<SwingPlayer>,
    clock: Option<Res<BirthClock>>,
    mut players: Query<(
        Option<&PlayerGameMode>,
        Option<&PlayerFileState>,
        Option<&Vitals>,
        &mut PlayerSwing,
    )>,
    mut pending: Option<ResMut<PendingPlayerSwings>>,
) {
    let now = clock.map_or(0, |clock| clock.0);
    for &request in requests.read() {
        let Ok((mode, file_state, vitals, mut swing)) = players.get_mut(request.player) else {
            continue;
        };
        if !player_can_swing(request.eligibility, mode, vitals) {
            continue;
        }
        if !swing.0.can_start(now) {
            continue;
        }
        let modifiers = swing_modifiers_for_player(file_state);
        let base_duration = request.duration.max(0);
        if swing.0.try_start(now, base_duration, modifiers).is_none() {
            continue;
        }
        if let Some(pending) = pending.as_deref_mut() {
            pending.swings.push(SwingPlayer {
                duration: base_duration,
                ..request
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_can_swing_enforces_action_and_command_eligibility_matrix() {
        let vitals = |health, death_time| Vitals {
            death_time,
            ..Vitals::new(health)
        };
        let cases = [
            (SwingEligibility::AliveActor, None, None, true),
            (
                SwingEligibility::AliveActor,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(vitals(20.0, None)),
                true,
            ),
            (
                SwingEligibility::AliveActor,
                Some(PlayerGameMode(GameMode::Spectator)),
                Some(vitals(20.0, None)),
                false,
            ),
            (
                SwingEligibility::AliveActor,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(vitals(0.0, Some(0))),
                false,
            ),
            (
                SwingEligibility::AliveActor,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(vitals(0.0, Some(1))),
                false,
            ),
            (SwingEligibility::CommandTarget, None, None, true),
            (
                SwingEligibility::CommandTarget,
                Some(PlayerGameMode(GameMode::Spectator)),
                Some(vitals(20.0, None)),
                true,
            ),
            (
                SwingEligibility::CommandTarget,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(vitals(0.0, Some(0))),
                true,
            ),
            (
                SwingEligibility::CommandTarget,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(vitals(0.0, Some(19))),
                true,
            ),
            (
                SwingEligibility::CommandTarget,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(vitals(0.0, Some(20))),
                false,
            ),
        ];
        for (eligibility, mode, vitals, expected) in cases {
            assert_eq!(
                player_can_swing(eligibility, mode.as_ref(), vitals.as_ref()),
                expected,
                "eligibility={eligibility:?} mode={mode:?} death_time={:?} health={:?}",
                vitals.as_ref().and_then(|v| v.death_time),
                vitals.as_ref().map(|v| v.health),
            );
        }
    }
}
