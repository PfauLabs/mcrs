use crate::op_level::op_level_packet;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{PlayerOpLevel, ticking_state, ticking_step};
use mcrs_minecraft_engine_tick::TickState;
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundGameEvent, ClientboundPlayerAbilities, ClientboundPlayerPosition,
};

pub fn enter_level_packets(
    session: PlayerSession,
    op_level: PlayerOpLevel,
    position: ClientboundPlayerPosition,
    abilities: ClientboundPlayerAbilities,
    time: PacketPayload,
    tick_state: Option<TickState>,
    mut push: impl FnMut(OutboundPlayerPacket),
) {
    push(op_level_packet(session, op_level));
    push(to(session, PacketPayload::PlayerPosition(position)));
    push(to(session, PacketPayload::PlayerAbilities(abilities)));
    push(to(session, time));
    push(to(
        session,
        PacketPayload::GameEvent(ClientboundGameEvent {
            game_event: GameEventKind::LevelChunksLoadStart,
        }),
    ));
    if let Some(state) = tick_state {
        push(to(session, ticking_state(state)));
        push(to(session, ticking_step(state.steps())));
    }
}
