use crate::operator_broadcast::OperatorBroadcast;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_command_context::{CommandFailure, CommandTargets, Invocation};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, system_message};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_text::Text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feedback {
    Source,
    SourceAndOperators,
}

#[derive(Resource, Debug, Default)]
pub struct CommandMessages {
    pub packets: Vec<OutboundPlayerPacket>,
    pub(crate) feedback: Vec<OutboundPlayerPacket>,
    pub(crate) broadcasts: Vec<OperatorBroadcast>,
}

impl CommandMessages {
    pub(crate) fn tell(&mut self, player: PlayerSession, message: &Text) {
        let packet = system_message(player, message);
        if player == PlayerSession::SERVER {
            self.packets.push(packet);
        } else {
            self.feedback.push(packet);
        }
    }

    pub(crate) fn success(
        &mut self,
        targets: &CommandTargets,
        invocation: &Invocation,
        message: Text,
        feedback: Feedback,
    ) {
        self.tell(invocation.output, &message);
        if feedback == Feedback::Source {
            return;
        }
        let Some(source) = targets.source_name(&invocation.source) else {
            return;
        };
        self.broadcasts.push(OperatorBroadcast {
            receiver: invocation.output,
            source,
            message,
        });
    }

    pub(crate) fn fail(&mut self, invocation: &Invocation, failure: CommandFailure) {
        self.packets
            .push(system_message(invocation.output, &failure.text()));
    }
}
