use crate::Anger;
use crate::GoalWorld;
use crate::TargetCandidates;
use crate::Turn;
use mcrs_minecraft_damage::HurtBy;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::AlertIntent;
use mcrs_minecraft_mob_view::Intents;

use crate::Sight;
use crate::combat_test::combat_test;
use crate::target_goal::TargetGoal;

const UNSEEN_LIMIT: u32 = 150;

const MEMORY_TICKS: u64 = 100;

#[must_use]
pub fn remembered_hurt_by(
    record: Option<HurtBy>,
    anger: Option<&Anger>,
    now: u64,
) -> Option<HurtBy> {
    record.filter(|&hit| {
        now.saturating_sub(hit.tick) <= MEMORY_TICKS
            && !anger.is_some_and(|anger| anger.forgives(hit))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HurtAlert {
    Others,
    Nobody,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct HurtByTarget {
    kept_attack_time: u64,
    attacker: Option<EntityUuid>,
    base: TargetGoal,
}

impl HurtByTarget {
    pub(crate) fn can_start<W, P>(&mut self, turn: &Turn<'_, W, P>) -> bool
    where
        W: TargetCandidates + ?Sized,
        P: ?Sized,
    {
        self.attacker = turn
            .combat
            .hurt_by
            .filter(|hurt_by| hurt_by.tick != self.kept_attack_time)
            .and_then(|hurt_by| turn.world.candidate(hurt_by.attacker))
            .filter(|attacker| combat_test(turn.view, turn.combat.difficulty, attacker, None))
            .map(|attacker| attacker.key);
        self.attacker.is_some()
    }

    pub(crate) fn start<W: ?Sized, P: ?Sized>(
        &mut self,
        turn: &Turn<'_, W, P>,
        alerted: HurtAlert,
        intents: &mut Intents,
    ) {
        let (Some(attacker), Some(hurt_by)) = (self.attacker, turn.combat.hurt_by) else {
            return;
        };
        self.kept_attack_time = hurt_by.tick;
        if alerted == HurtAlert::Others {
            intents.alert = Some(AlertIntent {
                attacker,
                range: turn.combat.follow_range,
            });
        }
        self.base.start(attacker, intents);
    }

    pub(crate) fn can_continue<W, P>(&mut self, turn: &Turn<'_, W, P>) -> bool
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: ?Sized,
    {
        self.base.can_continue(turn, Sight::Required, UNSEEN_LIMIT)
    }

    pub(crate) fn stop<W: ?Sized, P: ?Sized>(
        &mut self,
        turn: &Turn<'_, W, P>,
        intents: &mut Intents,
    ) {
        self.base.stop(turn, intents);
    }
}
