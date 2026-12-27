use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::Commands;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob::ExpectedTarget;
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::TargetIntent;

use crate::alert_mobs::TargetAlert;

pub(crate) type OrderedRequest = (EntityUuid, usize, AttackTargetRequest);

#[derive(Default)]
pub(crate) struct TargetOutbox {
    requests: Vec<OrderedRequest>,
    alerts: Vec<TargetAlert>,
}

impl TargetOutbox {
    pub(crate) fn post(
        &mut self,
        mob: Entity,
        key: EntityUuid,
        stored: Option<EntityUuid>,
        intents: &Intents,
    ) {
        if let Some(intent) = intents.target {
            if let TargetIntent::Replace(target) = intent
                && stored != Some(target)
            {
                self.request(mob, key, None);
            }
            self.request(mob, key, intent.target());
        }
        if let Some(alert) = intents.alert {
            self.alerts.push(TargetAlert { mob, alert });
        }
    }

    fn request(&mut self, mob: Entity, key: EntityUuid, target: Option<EntityUuid>) {
        let request = AttackTargetRequest {
            mob,
            target,
            expected: ExpectedTarget::Any,
            cause: TargetCause::Goal,
        };
        self.requests.push((key, self.requests.len(), request));
    }

    pub(crate) fn drain_into(
        &mut self,
        requests: &mut Vec<OrderedRequest>,
        alerts: &mut MessageWriter<TargetAlert>,
    ) {
        requests.append(&mut self.requests);
        alerts.write_batch(self.alerts.drain(..));
    }
}

pub(crate) fn queue_in_order(requests: &mut Vec<OrderedRequest>, mut commands: Commands) {
    requests.sort_unstable_by_key(|&(key, arrival, _)| (key, arrival));
    for (_, _, request) in requests.drain(..) {
        commands.queue(request);
    }
}
