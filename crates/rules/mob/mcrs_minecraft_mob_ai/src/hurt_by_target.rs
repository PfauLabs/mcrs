use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::AlertIntent;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::TargetIntent;

use crate::Combat;
use crate::GoalWorld;
use crate::Sight;
use crate::TargetCandidates;
use crate::TargetGoal;
use crate::Turn;
use crate::combat_test;

const UNSEEN_LIMIT: u32 = 150;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct HurtByTarget {
    kept_attack_time: u64,
    attacker: Option<EntityUuid>,
    base: TargetGoal,
}

impl HurtByTarget {
    pub fn can_start<W, P, C>(&mut self, turn: &Turn<'_, W, P>, combat: &Combat<'_, C>) -> bool
    where
        W: ?Sized,
        P: ?Sized,
        C: TargetCandidates + ?Sized,
    {
        self.attacker = combat
            .hurt_by
            .filter(|hurt_by| hurt_by.tick != self.kept_attack_time)
            .and_then(|hurt_by| combat.candidates.candidate(hurt_by.attacker))
            .filter(|attacker| combat_test(turn.view, combat.difficulty, attacker, None))
            .map(|attacker| attacker.key);
        self.attacker.is_some()
    }

    pub fn start<C: ?Sized>(&mut self, combat: &Combat<'_, C>, intents: &mut Intents) {
        let Some(attacker) = self.attacker else {
            return;
        };
        intents.target = Some(TargetIntent::Set(attacker));
        intents.alert = Some(AlertIntent {
            attacker,
            range: combat.follow_range,
        });
        if let Some(hurt_by) = combat.hurt_by {
            self.kept_attack_time = hurt_by.tick;
        }
        self.base.start(Some(attacker));
    }

    pub fn can_continue<W, P, C>(
        &mut self,
        turn: &Turn<'_, W, P>,
        combat: &Combat<'_, C>,
        intents: &mut Intents,
    ) -> bool
    where
        W: GoalWorld + ?Sized,
        P: ?Sized,
        C: TargetCandidates + ?Sized,
    {
        self.base
            .can_continue(turn, combat, Sight::Required, UNSEEN_LIMIT, intents)
    }

    pub fn stop(&mut self, intents: &mut Intents) {
        self.base.stop(intents);
    }
}
