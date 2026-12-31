use alloc::vec::Vec;
use bevy_app::{App, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_minecraft_damage::DyingState;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::Dying;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_replication::Recipients;
use mcrs_minecraft_swing::{SwingAnimation, SwingKind, SwingModifiers, SwingTracker};

const DEFAULT_DURATION: i32 = 6;

pub struct PlayerSwingPlugin;

impl Plugin for PlayerSwingPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<Player, PlayerSwing>() {
            tracing::error!("a player does not require its swing state: {error}");
        }
        app.init_resource::<BirthClock>();
        app.add_observer(start_swing);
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

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SwingPlayer {
    #[event_target]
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
    pub fn animated(
        player: Entity,
        source: SwingSource,
        hand: Hand,
        animation: SwingAnimation,
    ) -> Self {
        let kind = match animation.kind {
            SwingKind::None => SwingAnimationKind::None,
            SwingKind::Whack => SwingAnimationKind::Whack,
            SwingKind::Stab => SwingAnimationKind::Stab,
        };
        Self::new(player, source, hand, kind, animation.duration.max(0))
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

fn start_swing(
    requested: On<SwingPlayer>,
    clock: Res<BirthClock>,
    mut players: Query<(
        Option<&PlayerGameMode>,
        Option<&ActiveEffects>,
        Option<&Dying>,
        &mut PlayerSwing,
    )>,
    mut pending: Option<ResMut<PendingPlayerSwings>>,
) {
    let request = *requested.event();
    let now = clock.0;
    let Ok((mode, effects, dying, mut swing)) = players.get_mut(request.player) else {
        return;
    };
    if !player_can_swing(request.source, mode, dying.map(Dying::state)) || !swing.0.can_start(now) {
        return;
    }
    let modifiers = effects
        .map(|effects| SwingModifiers::from_effects(effects.amplifiers()))
        .unwrap_or_default();
    let duration = request.duration.max(0);
    if swing.0.try_start(now, duration, modifiers).is_some()
        && let Some(pending) = pending.as_deref_mut()
    {
        pending.swings.push(SwingPlayer {
            duration,
            ..request
        });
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
