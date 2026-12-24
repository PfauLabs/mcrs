use crate::outbound;
use crate::outbound::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSystemChatPacket;
use mcrs_minecraft_text::{RawText, Text};

pub fn system_message(session: PlayerSession, content: &Text) -> Option<OutboundPlayerPacket> {
    announce_to(PacketTarget::SinglePlayer(session), content)
}

pub fn announce_to(audience: PacketTarget, content: &Text) -> Option<OutboundPlayerPacket> {
    let content = RawText::from_text(content).ok()?;
    Some(outbound::to_target(audience, system_chat(content)))
}

fn system_chat(content: RawText<'static>) -> PacketPayload {
    PacketPayload::SystemChat(ClientboundSystemChatPacket {
        content,
        overlay: false,
    })
}
