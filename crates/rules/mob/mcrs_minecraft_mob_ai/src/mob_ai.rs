use crate::{GoalWorld, PlayerRows};
use alloc::borrow::Cow;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_mob_view::{Intents, MobView};
use mcrs_minecraft_random::WorldSeed;

pub trait MobAi {
    fn rules(&self) -> &AiRules;

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized;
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

#[derive(Clone, Debug, PartialEq)]
pub struct AiRules {
    pub idle_reset_range: f64,
    pub path_costs: Cow<'static, [PathCost]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathCost {
    pub kind: PathType,
    pub malus: f32,
}
