use crate::TargetCandidates;
use crate::Turn;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::UniversalAngerIntent;

use crate::HurtAlert;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ResetAnger {
    alerted: HurtAlert,
    kept_attack_time: u64,
}

impl ResetAnger {
    #[must_use]
    pub fn new(alerted: HurtAlert) -> Self {
        Self {
            alerted,
            kept_attack_time: 0,
        }
    }

    pub(crate) fn can_start<W, P>(&self, turn: &Turn<'_, W, P>) -> bool
    where
        W: TargetCandidates + ?Sized,
        P: ?Sized,
    {
        turn.combat.universal_anger
            && turn.combat.hurt_by.is_some_and(|hurt_by| {
                hurt_by.tick > self.kept_attack_time
                    && turn
                        .world
                        .candidate(hurt_by.attacker)
                        .is_some_and(|attacker| attacker.kind == EntityType::Player)
            })
    }

    pub(crate) fn start<W: ?Sized, P: ?Sized>(
        &mut self,
        turn: &Turn<'_, W, P>,
        intents: &mut Intents,
    ) {
        let Some(hurt_by) = turn.combat.hurt_by else {
            return;
        };
        self.kept_attack_time = hurt_by.tick;
        intents.universal_anger = Some(UniversalAngerIntent {
            others_within: (self.alerted == HurtAlert::Others).then_some(turn.combat.follow_range),
        });
    }
}
