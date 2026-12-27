use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::{Message, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Query};
use bevy_math::Vec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundUseItemOn;
use mcrs_voxel::BlockPos;

#[derive(Message, EntityEvent, Clone, Copy, Debug)]
pub struct UseItemOnRequest {
    #[event_target]
    pub entity: Entity,
    pub hand: Hand,
    pub block_pos: BlockPos,
    pub face: Direction,
    pub cursor: Vec3,
    pub sequence: VarInt,
}

pub(crate) fn handle_use_item_on(
    on: On<Received<ServerboundUseItemOn>>,
    players: Query<(), With<UnloadedClient>>,
    mut writer: MessageWriter<UseItemOnRequest>,
    mut commands: Commands,
) {
    let Some(p) = on.packet() else {
        return;
    };
    if players.contains(on.entity) {
        return;
    }
    let request = UseItemOnRequest {
        entity: on.entity,
        hand: p.hand,
        block_pos: p.block_pos,
        face: p.face,
        cursor: Vec3::new(p.cursor_x, p.cursor_y, p.cursor_z),
        sequence: p.sequence,
    };
    writer.write(request);
    if request.sequence.0 >= 0 {
        commands.trigger(request);
    }
}
