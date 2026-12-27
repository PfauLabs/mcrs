use crate::effect_queue::QueuedEffect;
use crate::operator_broadcast::OperatorBroadcast;
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, system_message};
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use std::mem;

#[derive(Resource, Debug, Default)]
pub struct CommandOutbox {
    pub effects: Vec<QueuedEffect>,
    pub packets: Vec<OutboundPlayerPacket>,
    pub(crate) feedback: Vec<OutboundPlayerPacket>,
    pub(crate) broadcasts: Vec<OperatorBroadcast>,
    pub forked: Vec<SourceState>,
}

pub fn discard_outbox(world: &mut World, line: &str) {
    let Some(mut outbox) = world.get_resource_mut::<CommandOutbox>() else {
        return;
    };
    outbox.forked.clear();
    let messages = outbox.packets.len() + outbox.feedback.len() + outbox.broadcasts.len();
    outbox.packets.clear();
    outbox.feedback.clear();
    outbox.broadcasts.clear();
    let effects = mem::take(&mut outbox.effects);
    for effect in &effects {
        (effect.discard)(world);
    }
    if messages > 0 || !effects.is_empty() {
        tracing::warn!(
            "a system of `{line}` wrote before it loaded its data: this output is dropped, and \
             the system runs again"
        );
    }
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
        if logs_admins {
            let of_players = broadcasts
                .iter()
                .filter(|broadcast| broadcast.receiver != PlayerSession::SERVER);
            messages.write_batch(
                of_players.map(|broadcast| {
                    system_message(PlayerSession::SERVER, &broadcast.admin_text())
                }),
            );
        }
    }
    if sends_feedback {
        for broadcast in broadcasts {
            world.trigger(broadcast);
        }
    }
}
