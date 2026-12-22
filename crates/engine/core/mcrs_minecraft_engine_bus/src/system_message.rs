use crate::outbound;
use crate::outbound::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSystemChatPacket;
use mcrs_minecraft_text::{RawText, Text};

pub fn system_message(session: PlayerSession, content: &Text) -> Option<OutboundPlayerPacket> {
    let content = RawText::from_text(content).ok()?;
    Some(outbound::to(session, system_chat(content)))
}

pub fn broadcast_message(content: &Text) -> Option<OutboundPlayerPacket> {
    let content = RawText::from_text(content).ok()?;
    Some(outbound::to_target(
        PacketTarget::AllPlayers,
        system_chat(content),
    ))
}

pub fn system_chat(content: RawText<'static>) -> PacketPayload {
    PacketPayload::SystemChat(ClientboundSystemChatPacket {
        content,
        overlay: false,
    })
}
