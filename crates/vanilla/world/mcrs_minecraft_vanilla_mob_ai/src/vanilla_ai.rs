use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;

use crate::Chicken;
use crate::Cow;
use crate::FarmAnimalGoals;
use crate::Pig;
use crate::Sheep;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VanillaAi {
    Pig(FarmAnimalGoals<Pig>),
    Cow(FarmAnimalGoals<Cow>),
    Sheep(FarmAnimalGoals<Sheep>),
    Chicken(FarmAnimalGoals<Chicken>),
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
