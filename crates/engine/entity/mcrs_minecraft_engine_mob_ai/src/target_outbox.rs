use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::Commands;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob::ExpectedTarget;
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::TargetGoalKind;
use mcrs_minecraft_mob_view::TargetIntent;

use crate::alert_mobs::TargetAlert;
use crate::anger_mobs::UniversalAngerSpread;

pub(crate) type OrderedRequest = (EntityUuid, usize, AttackTargetRequest);

#[derive(Default)]
pub(crate) struct TargetOutbox {
    requests: Vec<OrderedRequest>,
    alerts: Vec<TargetAlert>,
    spreads: Vec<UniversalAngerSpread>,
}

impl TargetOutbox {
    pub(crate) fn post(&mut self, mob: Entity, key: EntityUuid, intents: &Intents) {
        if let Some(intent) = intents.target {
            self.request(mob, key, intent);
        }
        if let Some(alert) = intents.alert {
            self.alerts.push(TargetAlert {
                mob,
                attacker: alert.attacker,
                range: alert.range,
            });
        }
        if let Some(intent) = intents.universal_anger {
            self.spreads.push(UniversalAngerSpread { mob, intent });
        }
    }

    fn request(&mut self, mob: Entity, key: EntityUuid, intent: TargetIntent) {
        let request = AttackTargetRequest {
            mob,
            target: intent.target,
            expected: ExpectedTarget::Any,
            cause: match intent.goal {
                TargetGoalKind::HurtBy => TargetCause::HurtBy,
                TargetGoalKind::Nearest => TargetCause::Nearest,
            },
        };
        self.push(key, request);
    }

    pub(crate) fn push(&mut self, key: EntityUuid, request: AttackTargetRequest) {
        self.requests.push((key, self.requests.len(), request));
    }

    pub(crate) fn drain_into(
        &mut self,
        requests: &mut Vec<OrderedRequest>,
        alerts: &mut MessageWriter<TargetAlert>,
        spreads: &mut MessageWriter<UniversalAngerSpread>,
    ) {
        requests.append(&mut self.requests);
        alerts.write_batch(self.alerts.drain(..));
        spreads.write_batch(self.spreads.drain(..));
    }
}

pub(crate) const fn plugin_take(mob: Entity, target: EntityUuid) -> AttackTargetRequest {
    AttackTargetRequest {
        mob,
        target: Some(target),
        expected: ExpectedTarget::Any,
        cause: TargetCause::Plugin,
    }
}

pub(crate) const fn plugin_release(mob: Entity, target: EntityUuid) -> AttackTargetRequest {
    AttackTargetRequest {
        mob,
        target: None,
        expected: ExpectedTarget::Stored(Some(target)),
        cause: TargetCause::Plugin,
    }
}

pub(crate) fn queue_in_order(requests: &mut Vec<OrderedRequest>, mut commands: Commands) {
    requests.sort_unstable_by_key(|&(key, arrival, _)| (key, arrival));
    for (_, _, request) in requests.drain(..) {
        commands.queue(request);
    }
}
