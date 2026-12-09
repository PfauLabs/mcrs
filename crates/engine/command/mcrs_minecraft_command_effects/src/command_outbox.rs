use crate::effect_queue::ApplyNext;
use crate::operator_broadcast::OperatorBroadcast;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_command_context::SourceState;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;

#[derive(Resource, Debug, Default)]
pub struct CommandOutbox {
    pub effects: Vec<ApplyNext>,
    pub packets: Vec<OutboundPlayerPacket>,
    pub broadcasts: Vec<OperatorBroadcast>,
    pub forked: Vec<SourceState>,
}
