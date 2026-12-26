use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;

use crate::ChickenGoals;
use crate::CowGoals;
use crate::PigGoals;
use crate::SheepGoals;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VanillaAi {
    Pig(PigGoals),
    Cow(CowGoals),
    Sheep(SheepGoals),
    Chicken(ChickenGoals),
}

impl MobAi for VanillaAi {
    fn rules(&self) -> &'static AiRules {
        match self {
            Self::Pig(goals) => goals.rules(),
            Self::Cow(goals) => goals.rules(),
            Self::Sheep(goals) => goals.rules(),
            Self::Chicken(goals) => goals.rules(),
        }
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        match self {
            Self::Pig(goals) => goals.evaluate(turn, intents),
            Self::Cow(goals) => goals.evaluate(turn, intents),
            Self::Sheep(goals) => goals.evaluate(turn, intents),
            Self::Chicken(goals) => goals.evaluate(turn, intents),
        }
    }

    fn holds_jump<W, P>(&self, turn: &Turn<'_, W, P>) -> bool
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        match self {
            Self::Pig(goals) => goals.holds_jump(turn),
            Self::Cow(goals) => goals.holds_jump(turn),
            Self::Sheep(goals) => goals.holds_jump(turn),
            Self::Chicken(goals) => goals.holds_jump(turn),
        }
    }
}
