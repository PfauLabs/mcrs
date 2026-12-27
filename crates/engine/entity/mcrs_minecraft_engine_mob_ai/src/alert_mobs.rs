use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::message::Message;
use bevy_ecs::message::MessageReader;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_entity_motion::Body;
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
    mobs: Query<(&EntityUuid, &EntityType, &Body, Option<&AttackTarget>)>,
    mut sorted: Local<Vec<(EntityUuid, usize, TargetAlert)>>,
    mut alerted: Local<EntityHashSet>,
    mut commands: Commands,
) {
    let difficulty = difficulty.difficulty();
    sorted.extend(
        alerts
            .read()
            .enumerate()
            .filter_map(|(arrival, &alert)| Some((*mobs.get(alert.mob).ok()?.0, arrival, alert))),
    );
    sorted.sort_unstable_by_key(|(proposer, arrival, _)| (*proposer, *arrival));
    alerted.clear();
    for (proposer, _, TargetAlert { mob, alert }) in sorted.drain(..) {
        let Ok((_, &kind, body, target)) = mobs.get(mob) else {
            continue;
        };
        if target.and_then(|target| target.get()) != Some(alert.attacker) {
            continue;
        }
        let bounds = alert_box(body.state().position, alert.range);
        candidates.each_of_types(bounds, &[kind], |receiver| {
            let Some(mob) = candidates.entity(receiver.key) else {
                return;
            };
            if alerted.contains(&mob)
                || !receives_alert(&candidates, difficulty, &receiver, proposer)
            {
                return;
            }
            alerted.insert(mob);
            let request = AttackTargetRequest {
                mob,
                target: Some(alert.attacker),
                expected: ExpectedTarget::Stored(receiver.attack_target),
                cause: TargetCause::Alert,
            };
            commands.queue(move |world: &mut World| request.apply(world));
        });
    }
}
