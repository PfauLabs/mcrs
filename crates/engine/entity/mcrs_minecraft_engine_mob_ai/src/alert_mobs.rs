use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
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
    mobs: Query<(&EntityUuid, &EntityType, &Body)>,
    mut sorted: Local<Vec<(EntityUuid, TargetAlert)>>,
    mut requests: MessageWriter<AttackTargetRequest>,
) {
    sorted.extend(
        alerts
            .read()
            .filter_map(|&alert| Some((*mobs.get(alert.mob).ok()?.0, alert))),
    );
    sorted.sort_by_key(|(proposer, _)| *proposer);
    for (proposer, TargetAlert { mob, alert }) in sorted.drain(..) {
        let Ok((_, &kind, body)) = mobs.get(mob) else {
            continue;
        };
        let bounds = alert_box(body.state().position, alert.range);
        candidates.each_of_types(bounds, &[kind], |receiver| {
            if receives_alert(&receiver, proposer)
                && let Some(mob) = candidates.entity(receiver.key)
            {
                requests.write(AttackTargetRequest {
                    mob,
                    target: Some(alert.attacker),
                    cause: TargetCause::Alert,
                });
            }
        });
    }
}
