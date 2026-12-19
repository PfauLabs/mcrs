use crate::op_level::op_level_packets;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{
    CommandTreePackets, PlayerOpLevel, ticking_state, ticking_step,
};
use mcrs_minecraft_engine_tick::TickPace;
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundGameEvent, ClientboundPlayerAbilities, ClientboundPlayerPosition,
};

pub struct LevelState<'a> {
    pub commands: Option<&'a CommandTreePackets>,
    pub pace: Option<&'a TickPace>,
}

pub fn enter_level_packets(
    session: PlayerSession,
    op_level: PlayerOpLevel,
    position: ClientboundPlayerPosition,
    abilities: ClientboundPlayerAbilities,
    time: PacketPayload,
    level: LevelState<'_>,
    mut push: impl FnMut(OutboundPlayerPacket),
) {
    push(to(session, PacketPayload::CurrentDifficulty));
    op_level_packets(session, op_level, level.commands, &mut push);
    push(to(session, PacketPayload::PlayerPosition(position)));
    push(to(session, PacketPayload::PlayerAbilities(abilities)));
    push(to(session, time));
    push(to(
        session,
        PacketPayload::GameEvent(ClientboundGameEvent {
            game_event: GameEventKind::LevelChunksLoadStart,
        }),
    ));
    if let Some(pace) = level.pace {
        push(to(session, ticking_state(pace)));
        push(to(session, ticking_step(pace.steps())));
    }
}
