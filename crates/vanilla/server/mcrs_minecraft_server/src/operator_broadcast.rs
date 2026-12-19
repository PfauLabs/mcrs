use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{MessageWriter, On, Res};
use mcrs_minecraft_command_context::CommandTargets;
use mcrs_minecraft_command_effects::OperatorBroadcast;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget, system_chat, to, to_target};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::OpList;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_text::RawText;
use smallvec::SmallVec;

#[derive(Clone)]
pub struct OperatorBroadcastPlugin;

impl Plugin for OperatorBroadcastPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(broadcast_to_operators);
    }
}

fn broadcast_to_operators(
    broadcast: On<OperatorBroadcast>,
    targets: Res<CommandTargets>,
    ops: Option<Res<OpList>>,
    rules: Option<Res<GameRules>>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    let Ok(message) = RawText::from_text(&broadcast.message) else {
        return;
    };
    if broadcast.source != PlayerSession::SERVER
        && rules
            .as_ref()
            .is_some_and(|rules| rules.is_on(GameRule::LogAdminCommands))
    {
        writer.write(to(PlayerSession::SERVER, system_chat(message.clone())));
    }
    let Some(ops) = ops else {
        return;
    };
    if rules.is_some_and(|rules| !rules.is_on(GameRule::SendCommandFeedback)) {
        return;
    }
    let operators: SmallVec<[PlayerSession; 8]> = targets
        .players
        .iter()
        .filter(|player| player.session != broadcast.source && ops.get(&player.uuid).is_some())
        .map(|player| player.session)
        .collect();
    if operators.is_empty() {
        return;
    }
    writer.write(to_target(
        PacketTarget::PlayerSet(operators),
        system_chat(message),
    ));
}
