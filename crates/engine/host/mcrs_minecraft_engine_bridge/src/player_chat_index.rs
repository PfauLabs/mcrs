use mcrs_minecraft_protocol::frame::PacketHead;
use mcrs_minecraft_protocol::{Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerChat;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlayerChatIndex(i32);

impl PlayerChatIndex {
    #[must_use]
    pub(crate) fn next(self) -> VarInt {
        VarInt(self.0)
    }

    pub(crate) fn head(self) -> PacketHead {
        PacketHead::new(ClientboundPlayerChat::ID, self.next())
    }

    pub(crate) fn advance(&mut self) {
        self.0 = self.0.wrapping_add(1);
    }

    pub(crate) fn start_play(&mut self) {
        self.0 = 0;
    }
}
