use glam::DVec3;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_goals::KeyedRandom;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::PlayerFlags;
use mcrs_minecraft_mob_ai::PlayerRow;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::LookIntent;

use crate::LOOK_AT_PLAYER_COUNT;
use crate::LOOK_AT_PLAYER_WAIT;

pub const LOOK_CHANCE: f64 = 0.02;

pub const LOOK_HOLD: u8 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LookAtPlayerGoal {
    player: Option<EntityId>,
    count: u8,
}

impl LookAtPlayerGoal {
    pub fn can_start<W: GoalWorld + ?Sized, P: PlayerRows + ?Sized>(
        &mut self,
        turn: &Turn<'_, W, P>,
        range: f64,
    ) -> bool {
        if !KeyedRandom::of_turn(turn, LOOK_AT_PLAYER_WAIT).chance(LOOK_CHANCE) {
            return false;
        }
        self.player = nearest_player(turn, range).map(|row| row.player);
        self.player.is_some()
    }

    pub fn start<W: ?Sized, P: ?Sized>(&mut self, turn: &Turn<'_, W, P>) {
        let draw = KeyedRandom::of_turn(turn, LOOK_AT_PLAYER_COUNT).below(40);
        let total = 40 + draw;
        self.count = u8::try_from(total / 2 + total % 2).unwrap_or(u8::MAX);
    }

    pub fn tick<W: ?Sized, P: PlayerRows + ?Sized>(
        &mut self,
        turn: &Turn<'_, W, P>,
        intents: &mut Intents,
    ) {
        if let Some(row) = self.row(turn)
            && row.flags.contains(PlayerFlags::ALIVE)
        {
            intents.look = Some(LookIntent::At {
                point: row.eye(),
                turn_speed: None,
                pitch_limit: None,
                hold: LOOK_HOLD,
            });
        }
        self.count = self.count.saturating_sub(1);
    }

    #[must_use]
    pub fn can_continue<W: ?Sized, P: PlayerRows + ?Sized>(
        &self,
        turn: &Turn<'_, W, P>,
        range: f64,
    ) -> bool {
        self.count > 0
            && self.row(turn).is_some_and(|row| {
                row.flags.contains(PlayerFlags::ALIVE)
                    && row.position.distance_squared(turn.view.position) <= range * range
            })
    }

    pub fn stop(&mut self) {
        self.player = None;
    }

    fn row<W: ?Sized, P: PlayerRows + ?Sized>(&self, turn: &Turn<'_, W, P>) -> Option<PlayerRow> {
        let player = self.player?;
        turn.players.players().find(|row| row.player == player)
    }
}

pub fn nearest_player<W: GoalWorld + ?Sized, P: PlayerRows + ?Sized>(
    turn: &Turn<'_, W, P>,
    range: f64,
) -> Option<PlayerRow> {
    let view = turn.view;
    let eye = DVec3::new(
        view.position.x,
        view.position.y + f64::from(view.eye_height),
        view.position.z,
    );
    let mut best: Option<(f64, PlayerRow)> = None;
    for row in turn.players.players() {
        if !row.is_qualified() || row.vehicle == Some(view.mob) {
            continue;
        }
        let reach = (range * f64::from(row.visibility)).max(2.0);
        if row.position.distance_squared(view.position) > reach * reach {
            continue;
        }
        let distance = row.position.distance_squared(eye);
        let closer = best.is_none_or(|(best_distance, best_row)| {
            distance < best_distance || (distance == best_distance && row.key < best_row.key)
        });
        if closer && turn.world.line_of_sight(eye, row.eye()) {
            best = Some((distance, row));
        }
    }
    best.map(|(_, row)| row)
}
