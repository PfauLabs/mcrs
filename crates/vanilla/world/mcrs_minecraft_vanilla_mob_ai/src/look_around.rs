use mcrs_minecraft_goals::KeyedRandom;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::LookIntent;

use crate::LOOK_AROUND_START;
use crate::LOOK_AROUND_WAIT;
use crate::LOOK_CHANCE;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LookAroundGoal {
    last_tick_count: Option<u64>,
}

impl LookAroundGoal {
    pub fn can_start<W: ?Sized, P: ?Sized>(turn: &Turn<'_, W, P>) -> bool {
        KeyedRandom::of_turn(turn, LOOK_AROUND_WAIT).chance(LOOK_CHANCE)
    }

    pub fn start<W: ?Sized, P: ?Sized>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents) {
        let mut random = KeyedRandom::of_turn(turn, LOOK_AROUND_START);
        let angle = random.unit() * core::f64::consts::TAU;
        let look_time = 20 + u64::from(random.below(20));
        self.last_tick_count = Some(turn.tick_count.saturating_add(look_time));
        intents.look = Some(LookIntent::Around {
            cos: libm::cos(angle) as f32,
            sin: libm::sin(angle) as f32,
        });
    }

    #[must_use]
    pub fn can_continue<W: ?Sized, P: ?Sized>(&self, turn: &Turn<'_, W, P>) -> bool {
        self.last_tick_count
            .is_some_and(|last| turn.tick_count <= last)
    }

    pub fn stop(&mut self, intents: &mut Intents) {
        self.last_tick_count = None;
        intents.look = Some(LookIntent::EndAround);
    }
}
