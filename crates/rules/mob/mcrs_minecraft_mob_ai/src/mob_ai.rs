use crate::{GoalWorld, PlayerRows};
use mcrs_minecraft_mob_view::{Intents, MobView};
use mcrs_minecraft_random::WorldSeed;

pub trait MobAi {
    fn rules(&self) -> &'static AiRules;

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized;

    fn holds_jump<W, P>(&self, _turn: &Turn<'_, W, P>) -> bool
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        false
    }
}

#[derive(Debug)]
pub struct Turn<'a, W: ?Sized, P: ?Sized> {
    pub tick: u64,
    pub tick_count: u64,
    pub seed: WorldSeed,
    pub view: &'a MobView,
    pub players: &'a P,
    pub world: &'a W,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiRules {
    pub idle_reset_range: f64,
    pub floats: bool,
}
