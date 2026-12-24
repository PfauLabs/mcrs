use alloc::vec::Vec;
use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageReader};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_minecraft_damage::DyingState;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_replication::Recipients;
use mcrs_minecraft_swing::{SwingModifiers, SwingTracker};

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
            (TickSet::ClientInput, TickSet::Simulate, TickSet::Project).chain(),
        );
        app.init_resource::<BirthClock>();
        app.add_systems(
            FixedUpdate,
            apply_player_swings
                .run_if(on_message::<SwingPlayer>)
                .in_set(TickSet::Project),
        );
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerSwing(pub SwingTracker);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SwingSource {
    Punch,
    Stab,
    Interaction,
    Drop,
    Command,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SwingPlayer {
    pub player: Entity,
    pub source: SwingSource,
    pub hand: Hand,
    pub animation: SwingAnimationKind,
    pub duration: i32,
}

impl SwingPlayer {
    #[must_use]
    pub const fn new(
        player: Entity,
        source: SwingSource,
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
    ) -> Self {
        Self {
            player,
            source,
            hand,
            animation,
            duration,
        }
    }

    #[must_use]
    pub const fn default_main(player: Entity, source: SwingSource) -> Self {
        Self::new(
            player,
            source,
            Hand::Main,
            SwingAnimationKind::Whack,
            DEFAULT_DURATION,
        )
    }

    #[must_use]
    pub const fn recipients(&self) -> Recipients {
        match self.source {
            SwingSource::Command => Recipients::SelfAndObservers,
            SwingSource::Punch
            | SwingSource::Stab
            | SwingSource::Interaction
            | SwingSource::Drop => Recipients::Observers,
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
    source: SwingSource,
    mode: Option<&PlayerGameMode>,
    dying: Option<&DyingState>,
) -> bool {
    if source == SwingSource::Command {
        return !dying.is_some_and(DyingState::corpse_removed);
    }
    let spectator = mode.is_some_and(|mode| mode.0 == GameMode::Spectator);
    !spectator && dying.is_none()
}

fn apply_player_swings(
    mut requests: MessageReader<SwingPlayer>,
    clock: Res<BirthClock>,
    mut players: Query<(
        Option<&PlayerGameMode>,
        Option<&ActiveEffects>,
        Option<&Dying>,
        &mut PlayerSwing,
    )>,
    mut pending: Option<ResMut<PendingPlayerSwings>>,
) {
    let now = clock.0;
    for &request in requests.read() {
        let Ok((mode, effects, dying, mut swing)) = players.get_mut(request.player) else {
            continue;
        };
        if !player_can_swing(request.source, mode, dying.map(Dying::state)) {
            continue;
        }
        if !swing.0.can_start(now) {
            continue;
        }
        let modifiers = effects
            .map(|effects| SwingModifiers::from_effects(effects.amplifiers()))
            .unwrap_or_default();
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
    fn player_can_swing_allows_an_action_of_a_living_player_and_a_command() {
        let dying = |death_time| DyingState { death_time };
        let cases = [
            (SwingSource::Punch, None, None, true),
            (
                SwingSource::Punch,
                Some(PlayerGameMode(GameMode::Survival)),
                None,
                true,
            ),
            (
                SwingSource::Punch,
                Some(PlayerGameMode(GameMode::Spectator)),
                None,
                false,
            ),
            (
                SwingSource::Punch,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(dying(0)),
                false,
            ),
            (
                SwingSource::Punch,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(dying(1)),
                false,
            ),
            (SwingSource::Command, None, None, true),
            (
                SwingSource::Command,
                Some(PlayerGameMode(GameMode::Spectator)),
                None,
                true,
            ),
            (
                SwingSource::Command,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(dying(0)),
                true,
            ),
            (
                SwingSource::Command,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(dying(19)),
                true,
            ),
            (
                SwingSource::Command,
                Some(PlayerGameMode(GameMode::Survival)),
                Some(dying(20)),
                false,
            ),
        ];
        for (source, mode, dying, expected) in cases {
            assert_eq!(
                player_can_swing(source, mode.as_ref(), dying.as_ref()),
                expected,
                "source={source:?} mode={mode:?} dying={dying:?}",
            );
        }
    }
}
