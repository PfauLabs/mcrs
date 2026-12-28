use crate::command_messages::{CommandMessages, Feedback};
use crate::command_outbox::{CommandOutbox, deliver_outbox};
use crate::effect_queue::{EffectQueue, QueuedEffect};
use bevy_ecs::prelude::{Commands, Res, ResMut};
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_command_context::{CommandFailure, CommandTargets, Invocation, SERVER_NAME};
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_text::Text;

#[derive(SystemParam)]
pub struct CommandOutput<'w> {
    outbox: ResMut<'w, CommandOutbox>,
    messages: ResMut<'w, CommandMessages>,
    targets: Res<'w, CommandTargets>,
}

impl CommandOutput<'_> {
    pub fn send(&mut self, packet: OutboundPlayerPacket) {
        self.messages.packets.push(packet);
    }

    pub fn tell(&mut self, player: PlayerSession, message: &Text) {
        self.messages.tell(player, message);
    }

    pub fn success(&mut self, invocation: &Invocation, message: Text, feedback: Feedback) {
        self.messages
            .success(&self.targets, invocation, message, feedback);
    }

    #[must_use]
    pub fn source_name(&self, source: &SourceState) -> Option<&str> {
        match (source.player, source.mob) {
            (Some(session), _) => Some(&self.targets.players.get(session)?.name),
            (None, None) => Some(SERVER_NAME),
            (None, Some(_)) => None,
        }
    }

    pub fn fork(&mut self, source: SourceState) {
        self.outbox.forked.push(source);
    }

    pub fn effect<E: Send + Sync + 'static>(&mut self, queue: &mut EffectQueue<E>, effect: E) {
        queue.values.push_back(effect);
        self.outbox.effects.push(QueuedEffect::of::<E>());
    }
}

#[derive(SystemParam)]
pub struct CommandAnswer<'w, 's> {
    output: CommandOutput<'w>,
    commands: Commands<'w, 's>,
}

impl CommandAnswer<'_, '_> {
    pub fn success(&mut self, invocation: &Invocation, message: Text, feedback: Feedback) {
        self.output.success(invocation, message, feedback);
        self.commands.queue(deliver_outbox);
    }

    pub fn fail(&mut self, invocation: &Invocation, failure: CommandFailure) {
        self.output.messages.fail(invocation, failure);
        self.commands.queue(deliver_outbox);
    }
}
