use crate::{Cadence, PlayerRow};
use mcrs_minecraft_mob_view::{Intents, MobView};

pub trait MobBrain<W: ?Sized> {
    fn rules(&self) -> &'static BrainRules;

    fn evaluate(&mut self, turn: &Turn<'_, W>, intents: &mut Intents) -> u64;
}

#[derive(Debug)]
pub struct Turn<'a, W: ?Sized> {
    pub tick: u64,
    pub seed: WorldSeed,
    pub max_lag: u8,
    pub cadence: Cadence,
    pub view: &'a MobView,
    pub players: &'a [PlayerRow],
    pub world: &'a W,
}

impl<W: ?Sized> Turn<'_, W> {
    #[must_use]
    pub fn next_evaluation(&self) -> u64 {
        self.cadence.next_evaluation(self.tick.saturating_add(1))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WorldSeed(pub u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrainRules {
    pub player_range: f64,
    pub idle_limit: u32,
    pub idle_reset_range: f64,
}
