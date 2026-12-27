use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob::ExpectedTarget;
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::TargetIntent;

use crate::alert_mobs::TargetAlert;

#[derive(Default)]
pub(crate) struct TargetOutbox {
    requests: Vec<AttackTargetRequest>,
    alerts: Vec<TargetAlert>,
}

impl TargetOutbox {
    pub(crate) fn post(&mut self, mob: Entity, stored: Option<EntityUuid>, intents: &Intents) {
        if let Some(intent) = intents.target {
            let request = |target| AttackTargetRequest {
                mob,
                target,
                expected: ExpectedTarget::Any,
                cause: TargetCause::Goal,
            };
            if let TargetIntent::Replace(target) = intent
                && stored != Some(target)
            {
                self.requests.push(request(None));
            }
            self.requests.push(request(intent.target()));
        }
        if let Some(alert) = intents.alert {
            self.alerts.push(TargetAlert { mob, alert });
        }
    }

    pub(crate) fn send(
        &mut self,
        requests: &mut MessageWriter<AttackTargetRequest>,
        alerts: &mut MessageWriter<TargetAlert>,
    ) {
        requests.write_batch(self.requests.drain(..));
        alerts.write_batch(self.alerts.drain(..));
    }
}
