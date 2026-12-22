use bevy::prelude::*;
use mcrs_minecraft_client_session::{LocalPlayer, LocalPlayerSpawned};
use mcrs_minecraft_client_world::EyeInWater;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};

const MAX_TICKS: u16 = 600;
const QUICK_TICKS: u16 = 100;
const QUICK_FRACTION: f32 = 0.6;
const RISE: u16 = 1;
const SPECTATOR_RISE: u16 = 10;
const DECAY: u16 = 10;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnderwaterVisionTicks(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Watcher {
    Player,
    Spectator,
}

#[must_use]
pub(crate) fn next_vision_ticks(ticks: u16, in_water: EyeInWater, watcher: Watcher) -> u16 {
    if in_water.0 {
        let rise = match watcher {
            Watcher::Player => RISE,
            Watcher::Spectator => SPECTATOR_RISE,
        };
        ticks.saturating_add(rise).min(MAX_TICKS)
    } else {
        ticks.saturating_sub(DECAY)
    }
}

#[must_use]
pub fn underwater_vision(ticks: u16, in_water: EyeInWater) -> f32 {
    if !in_water.0 {
        return 0.0;
    }
    if ticks >= MAX_TICKS {
        return 1.0;
    }
    let elapsed = f32::from(ticks);
    let quick = (elapsed / f32::from(QUICK_TICKS)).clamp(0.0, 1.0);
    let slow =
        ((elapsed - f32::from(QUICK_TICKS)) / f32::from(MAX_TICKS - QUICK_TICKS)).clamp(0.0, 1.0);
    quick * QUICK_FRACTION + slow * (1.0 - QUICK_FRACTION)
}

fn watcher_of(game_mode: Option<&PlayerGameMode>) -> Watcher {
    match game_mode {
        Some(PlayerGameMode(GameMode::Spectator)) => Watcher::Spectator,
        _ => Watcher::Player,
    }
}

pub(crate) fn tick_underwater_vision(
    player: Single<
        (
            &EyeInWater,
            Option<&PlayerGameMode>,
            &mut UnderwaterVisionTicks,
        ),
        With<LocalPlayer>,
    >,
) {
    let (&in_water, game_mode, mut ticks) = player.into_inner();
    let next = next_vision_ticks(ticks.0, in_water, watcher_of(game_mode));
    ticks.set_if_neq(UnderwaterVisionTicks(next));
}

pub(crate) fn reset_ticks_on(
    event: On<LocalPlayerSpawned>,
    mut players: Query<&mut UnderwaterVisionTicks>,
) {
    if let Ok(mut ticks) = players.get_mut(event.entity) {
        ticks.set_if_neq(UnderwaterVisionTicks(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timer_rises_by_the_mode_and_decays_by_ten() {
        let wet = EyeInWater(true);
        let dry = EyeInWater(false);
        for (name, start, in_water, watcher, ticks, expected) in [
            ("CMFG-WATR-001 survival", 0, wet, Watcher::Player, 600, 600),
            (
                "CMFG-WATR-001 survival plateau",
                0,
                wet,
                Watcher::Player,
                700,
                600,
            ),
            (
                "CMFG-WATR-001 spectator",
                0,
                wet,
                Watcher::Spectator,
                60,
                600,
            ),
            ("CMFG-WATR-001 decay", 600, dry, Watcher::Player, 59, 10),
            (
                "CMFG-WATR-001 decay floor",
                600,
                dry,
                Watcher::Spectator,
                60,
                0,
            ),
            ("CMFG-WATR-001 resume", 100, dry, Watcher::Player, 3, 70),
        ] {
            let mut tv = start;
            for _ in 0..ticks {
                tv = next_vision_ticks(tv, in_water, watcher);
            }
            assert_eq!(tv, expected, "{name}");
        }
    }

    #[test]
    fn the_factor_follows_the_two_slopes_of_the_curve() {
        for (name, ticks, in_water, expected) in [
            (
                "CMFG-WATR-002 eye out of water",
                600,
                EyeInWater(false),
                0.0,
            ),
            ("CMFG-TEST-001 tv=0", 0, EyeInWater(true), 0.0),
            ("CMFG-TEST-001 tv=40", 40, EyeInWater(true), 0.24),
            ("CMFG-TEST-001 tv=50", 50, EyeInWater(true), 0.3),
            ("CMFG-WATR-002 resume tv=70", 70, EyeInWater(true), 0.42),
            ("CMFG-TEST-001 tv=100", 100, EyeInWater(true), 0.6),
            ("CMFG-TEST-001 tv=350", 350, EyeInWater(true), 0.8),
            ("CMFG-TEST-001 tv=600", 600, EyeInWater(true), 1.0),
        ] {
            let w = underwater_vision(ticks, in_water);
            assert!((w - expected).abs() <= 1e-6, "{name}: {w} != {expected}");
        }
    }
}
