use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::message::Message;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob::ExpectedTarget;
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::alert_box;
use mcrs_minecraft_mob_ai::receives_alert;
use mcrs_minecraft_mob_view::AlertIntent;

use crate::ai_candidates::AiCandidates;

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub(crate) struct TargetAlert {
    pub(crate) mob: Entity,
    pub(crate) alert: AlertIntent,
}

pub(crate) fn alert_mobs(
    mut alerts: MessageReader<TargetAlert>,
    candidates: AiCandidates,
    difficulty: Res<WorldDifficulty>,
    mobs: Query<(&EntityUuid, &EntityType, &Transform, &AttackTarget), With<Contacts>>,
    mut sorted: Local<Vec<(EntityUuid, TargetAlert)>>,
    mut alerted: Local<EntityHashSet>,
    mut commands: Commands,
) {
    let difficulty = difficulty.difficulty();
    sorted.extend(
        alerts
            .read()
            .filter_map(|&alert| Some((*mobs.get(alert.mob).ok()?.0, alert))),
    );
    sorted.sort_unstable_by_key(|(proposer, _)| *proposer);
    alerted.clear();
    for (proposer, TargetAlert { mob, alert }) in sorted.drain(..) {
        let Ok((_, &kind, transform, target)) = mobs.get(mob) else {
            continue;
        };
        if target.get() != Some(alert.attacker) {
            continue;
        }
        let bounds = alert_box(transform.translation, alert.range);
        candidates.each_of_types(bounds, &[kind], |receiver| {
            let Some(mob) = candidates.entity(receiver.key) else {
                return;
            };
            if alerted.contains(&mob)
                || !receives_alert(&candidates, difficulty, &receiver, proposer, alert.attacker)
            {
                return;
            }
            alerted.insert(mob);
            commands.queue(AttackTargetRequest {
                mob,
                target: Some(alert.attacker),
                expected: ExpectedTarget::Stored(receiver.attack_target),
                cause: TargetCause::Alert,
            });
        });
    }
}
