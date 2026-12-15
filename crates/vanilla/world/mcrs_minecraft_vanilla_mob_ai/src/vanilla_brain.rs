use mcrs_minecraft_mob_ai::BrainRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobBrain;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;

use crate::ChickenBrain;
use crate::CowBrain;
use crate::PigBrain;
use crate::SheepBrain;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VanillaBrain {
    Pig(PigBrain),
    Cow(CowBrain),
    Sheep(SheepBrain),
    Chicken(ChickenBrain),
}

impl<W: GoalWorld + ?Sized> MobBrain<W> for VanillaBrain {
    fn rules(&self) -> &'static BrainRules {
        match self {
            Self::Pig(brain) => MobBrain::<W>::rules(brain),
            Self::Cow(brain) => MobBrain::<W>::rules(brain),
            Self::Sheep(brain) => MobBrain::<W>::rules(brain),
            Self::Chicken(brain) => MobBrain::<W>::rules(brain),
        }
    }

    fn evaluate(&mut self, turn: &Turn<'_, W>, intents: &mut Intents) -> u64 {
        match self {
            Self::Pig(brain) => brain.evaluate(turn, intents),
            Self::Cow(brain) => brain.evaluate(turn, intents),
            Self::Sheep(brain) => brain.evaluate(turn, intents),
            Self::Chicken(brain) => brain.evaluate(turn, intents),
        }
    }
}
