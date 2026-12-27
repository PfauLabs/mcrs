use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_mob_ai::TargetScratch;
use mcrs_minecraft_mob_view::Intents;

use crate::alert_mobs::TargetAlert;

#[derive(Default)]
pub(crate) struct TargetOutbox {
    pub(crate) scratch: TargetScratch,
    requests: Vec<AttackTargetRequest>,
    alerts: Vec<TargetAlert>,
}

impl TargetOutbox {
    pub(crate) fn post(&mut self, mob: Entity, intents: &Intents) {
        if let Some(target) = intents.target {
            self.requests.push(AttackTargetRequest {
                mob,
                target: target.target(),
                cause: TargetCause::Goal,
            });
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
