use crate::command_outbox::{CommandOutbox, deliver_outbox};
use crate::effect_queue::{EffectQueue, apply_next};
use crate::operator_broadcast::OperatorBroadcast;
use bevy_ecs::prelude::{Commands, Res, ResMut};
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_command_context::{CommandFailure, CommandTargets, Invocation};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, system_message};
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_text::{IntoText, Text};

pub const SERVER_NAME: &str = "Server";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feedback {
    Source,
    SourceAndOperators,
}

#[derive(SystemParam)]
pub struct CommandOutput<'w> {
    outbox: ResMut<'w, CommandOutbox>,
    targets: Res<'w, CommandTargets>,
}

impl CommandOutput<'_> {
    pub fn send(&mut self, packet: OutboundPlayerPacket) {
        self.outbox.packets.push(packet);
    }

    pub fn tell(&mut self, player: PlayerSession, message: &Text) {
        let packet = system_message(player, message);
        if player == PlayerSession::SERVER {
            self.outbox.packets.extend(packet);
        } else {
            self.outbox.feedback.extend(packet);
        }
    }

    pub fn success(&mut self, invocation: &Invocation, message: Text, feedback: Feedback) {
        self.tell(invocation.output, &message);
        if feedback == Feedback::Source {
            return;
        }
        let source = match (invocation.source.player, invocation.source.mob) {
            (Some(session), _) => {
                let Some(player) = self.targets.players.get(session) else {
                    return;
                };
                player.display_name()
            }
            (None, None) => SERVER_NAME.into_text(),
            (None, Some(_)) => return,
        };
        let Some(source_name) = self.source_name(&invocation.source).map(str::to_owned) else {
            return;
        };
        self.outbox.broadcasts.push(OperatorBroadcast {
            receiver: invocation.output,
            source_name,
            source,
            message,
        });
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
        self.outbox.effects.push(apply_next::<E>);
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
        self.output
            .outbox
            .packets
            .extend(system_message(invocation.output, &failure.text()));
        self.commands.queue(deliver_outbox);
    }
}
