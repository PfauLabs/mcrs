use crate::AiScratch;
use crate::GoalWorld;
use crate::HurtAlert;
use crate::HurtByTarget;
use crate::NearestTarget;
use crate::PlayerRows;
use crate::ResetAnger;
use crate::TargetCandidates;
use crate::Turn;
use mcrs_minecraft_mob_view::Intents;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetSlot {
    HurtBy(HurtByTarget, HurtAlert),
    Nearest(NearestTarget),
    ResetAnger(ResetAnger),
}

impl TargetSlot {
    pub fn can_start<W, P>(&mut self, turn: &Turn<'_, W, P>, scratch: &mut AiScratch) -> bool
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        match self {
            Self::HurtBy(goal, _) => goal.can_start(turn),
            Self::Nearest(goal) => goal.can_start(turn, scratch),
            Self::ResetAnger(goal) => goal.can_start(turn),
        }
    }

    pub fn can_continue<W, P>(&mut self, turn: &Turn<'_, W, P>) -> bool
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: ?Sized,
    {
        match self {
            Self::HurtBy(goal, _) => goal.can_continue(turn),
            Self::Nearest(goal) => goal.can_continue(turn),
            Self::ResetAnger(goal) => goal.can_start(turn),
        }
    }

    pub fn start<W: ?Sized, P: ?Sized>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents) {
        match self {
            Self::HurtBy(goal, alerted) => goal.start(turn, *alerted, intents),
            Self::Nearest(goal) => goal.start(intents),
            Self::ResetAnger(goal) => goal.start(turn, intents),
        }
    }

    pub fn stop<W: ?Sized, P: ?Sized>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents) {
        match self {
            Self::HurtBy(goal, _) => goal.stop(turn, intents),
            Self::Nearest(goal) => goal.stop(turn, intents),
            Self::ResetAnger(_) => {}
        }
    }
}
