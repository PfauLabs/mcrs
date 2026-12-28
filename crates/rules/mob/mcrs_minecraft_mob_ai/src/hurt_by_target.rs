use crate::GoalWorld;
use crate::TargetCandidates;
use crate::Turn;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_view::AlertIntent;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::TargetGoalKind;

use crate::Sight;
use crate::combat_test::combat_test;
use crate::target_goal::TargetGoal;

const UNSEEN_LIMIT: u32 = 150;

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
            .filter(|attacker| {
                !(turn.combat.universal_anger && attacker.kind == EntityType::Player)
                    && combat_test(
                        turn.view.key,
                        turn.view.position,
                        turn.combat.difficulty,
                        attacker,
                        None,
                    )
            })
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
        self.base.start(attacker, TargetGoalKind::HurtBy, intents);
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
        self.base.stop(turn, TargetGoalKind::HurtBy, intents);
    }
}
