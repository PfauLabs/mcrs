use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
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

impl<W: GoalWorld + ?Sized> MobAi<W> for VanillaAi {
    fn rules(&self) -> &'static AiRules {
        match self {
            Self::Pig(goals) => MobAi::<W>::rules(goals),
            Self::Cow(goals) => MobAi::<W>::rules(goals),
            Self::Sheep(goals) => MobAi::<W>::rules(goals),
            Self::Chicken(goals) => MobAi::<W>::rules(goals),
        }
    }

    fn evaluate(&mut self, turn: &Turn<'_, W>, intents: &mut Intents) -> u64 {
        match self {
            Self::Pig(goals) => goals.evaluate(turn, intents),
            Self::Cow(goals) => goals.evaluate(turn, intents),
            Self::Sheep(goals) => goals.evaluate(turn, intents),
            Self::Chicken(goals) => goals.evaluate(turn, intents),
        }
    }
}
