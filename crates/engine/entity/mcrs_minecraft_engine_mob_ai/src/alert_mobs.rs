use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_core::WorldDifficulty;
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
use mcrs_minecraft_motion_state::Transform;

use crate::ai_candidates::AiCandidates;

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct TargetAlert {
    pub mob: Entity,
    pub attacker: EntityUuid,
    pub range: f64,
}

pub(crate) fn alert_mobs(
    mut alerts: MessageReader<TargetAlert>,
    candidates: AiCandidates,
    difficulty: Res<WorldDifficulty>,
    mobs: Query<(&EntityUuid, &EntityType, &Transform, Option<&AttackTarget>), With<Contacts>>,
    mut sorted: Local<Vec<(EntityUuid, TargetAlert)>>,
    mut commands: Commands,
) {
    let difficulty = difficulty.difficulty();
    sorted.extend(
        alerts
            .read()
            .filter_map(|&alert| Some((*mobs.get(alert.mob).ok()?.0, alert))),
    );
    sorted.sort_unstable_by_key(|(proposer, _)| *proposer);
    for (
        proposer,
        TargetAlert {
            mob,
            attacker,
            range,
        },
    ) in sorted.drain(..)
    {
        let Ok((_, &kind, transform, target)) = mobs.get(mob) else {
            continue;
        };
        if target.is_none_or(|target| target.get() != attacker) {
            continue;
        }
        let bounds = alert_box(transform.translation, range);
        candidates.each_of_types(bounds, &[kind], |receiver| {
            let Some(mob) = candidates.entity(receiver.key) else {
                return;
            };
            if !receives_alert(&candidates, difficulty, &receiver, proposer, attacker) {
                return;
            }
            commands.queue(AttackTargetRequest {
                mob,
                target: Some(attacker),
                expected: ExpectedTarget::Stored(receiver.attack_target),
                cause: TargetCause::Alert,
            });
        });
    }
}
