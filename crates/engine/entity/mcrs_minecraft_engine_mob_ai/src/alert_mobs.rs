use bevy_ecs::entity::Entity;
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
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_combat::alert_box;
use mcrs_minecraft_mob_combat::receives_alert;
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
    difficulty: Option<Res<WorldDifficulty>>,
    mobs: Query<(&EntityUuid, &EntityType, &Body, Option<&AttackTarget>)>,
    mut sorted: Local<Vec<(EntityUuid, TargetAlert)>>,
    mut alerted: Local<Vec<EntityUuid>>,
    mut commands: Commands,
) {
    let difficulty = difficulty
        .as_deref()
        .copied()
        .unwrap_or_default()
        .difficulty();
    sorted.extend(
        alerts
            .read()
            .filter_map(|&alert| Some((*mobs.get(alert.mob).ok()?.0, alert))),
    );
    sorted.sort_by_key(|(proposer, _)| *proposer);
    alerted.clear();
    for (proposer, TargetAlert { mob, alert }) in sorted.drain(..) {
        let Ok((_, &kind, body, target)) = mobs.get(mob) else {
            continue;
        };
        if target.and_then(|target| target.get()) != Some(alert.attacker) {
            continue;
        }
        let bounds = alert_box(body.state().position, alert.range);
        candidates.each_of_types(bounds, &[kind], |receiver| {
            if alerted.contains(&receiver.key)
                || !receives_alert(&candidates, difficulty, &receiver, proposer)
            {
                return;
            }
            let Some(mob) = candidates.entity(receiver.key) else {
                return;
            };
            alerted.push(receiver.key);
            let request = |target| AttackTargetRequest {
                mob,
                target,
                cause: TargetCause::Alert,
            };
            let release = receiver.attack_target.map(|_| request(None));
            for request in release.into_iter().chain([request(Some(alert.attacker))]) {
                commands.queue(move |world: &mut World| request.apply(world));
            }
        });
    }
}
