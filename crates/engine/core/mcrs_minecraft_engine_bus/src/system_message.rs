use crate::outbound;
use crate::outbound::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_text::Text;

#[must_use]
pub fn system_message(session: PlayerSession, content: &Text) -> OutboundPlayerPacket {
    announce_to(PacketTarget::SinglePlayer(session), content)
}

#[must_use]
pub fn announce_to(audience: PacketTarget, content: &Text) -> OutboundPlayerPacket {
    outbound::to_target(
        audience,
        PacketPayload::SystemChat {
            content: content.clone(),
            overlay: false,
        },
    )
}
