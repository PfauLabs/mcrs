use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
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
            Self::Pig(mind) => mind.rules(),
            Self::Cow(mind) => mind.rules(),
            Self::Sheep(mind) => mind.rules(),
            Self::Chicken(mind) => mind.rules(),
        }
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        match self {
            Self::Pig(mind) => mind.goals(),
            Self::Cow(mind) => mind.goals(),
            Self::Sheep(mind) => mind.goals(),
            Self::Chicken(mind) => mind.goals(),
        }
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        match self {
            Self::Pig(mind) => mind.evaluate(turn, goals, intents),
            Self::Cow(mind) => mind.evaluate(turn, goals, intents),
            Self::Sheep(mind) => mind.evaluate(turn, goals, intents),
            Self::Chicken(mind) => mind.evaluate(turn, goals, intents),
        }
    }
}
