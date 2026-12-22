use crate::effect_queue::ApplyNext;
use crate::operator_broadcast::OperatorBroadcast;
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use std::mem;

#[derive(Resource, Debug, Default)]
pub struct CommandOutbox {
    pub effects: Vec<ApplyNext>,
    pub packets: Vec<OutboundPlayerPacket>,
    pub(crate) feedback: Vec<OutboundPlayerPacket>,
    pub(crate) broadcasts: Vec<OperatorBroadcast>,
    pub forked: Vec<SourceState>,
}

pub fn deliver_outbox(world: &mut World) {
    let rules = world.get_resource::<GameRules>();
    let is_on = |rule| rules.is_none_or(|rules| rules.is_on(rule));
    let sends_feedback = is_on(GameRule::SendCommandFeedback);
    let logs_admins = is_on(GameRule::LogAdminCommands);
    let Some(mut outbox) = world.get_resource_mut::<CommandOutbox>() else {
        return;
    };
    let packets = mem::take(&mut outbox.packets);
    let feedback = mem::take(&mut outbox.feedback);
    let broadcasts = mem::take(&mut outbox.broadcasts);
    if let Some(mut messages) = world.get_resource_mut::<Messages<OutboundPlayerPacket>>() {
        messages.write_batch(packets);
        if sends_feedback {
            messages.write_batch(feedback);
        }
    }
    for broadcast in broadcasts {
        if logs_admins && broadcast.receiver != PlayerSession::SERVER {
            tracing::info!("[{}: {}]", broadcast.source_name, broadcast.message);
        }
        if sends_feedback {
            world.trigger(broadcast);
        }
    }
}
