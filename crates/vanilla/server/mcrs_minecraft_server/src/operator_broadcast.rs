use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{MessageWriter, On, Res};
use mcrs_minecraft_command_context::CommandTargets;
use mcrs_minecraft_command_effects::OperatorBroadcast;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget, announce_to};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::OpList;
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
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    let Some(ops) = ops else {
        return;
    };
    let operators: SmallVec<[PlayerSession; 2]> = targets
        .players
        .iter()
        .filter(|player| player.session != broadcast.receiver && ops.get(&player.uuid).is_some())
        .map(|player| player.session)
        .collect();
    if operators.is_empty() {
        return;
    }
    writer.write_batch(announce_to(
        PacketTarget::PlayerSet(operators),
        &broadcast.admin_text(),
    ));
}
