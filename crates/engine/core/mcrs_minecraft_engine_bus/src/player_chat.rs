use alloc::string::String;
use alloc::vec::Vec;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, VarInt};
use mcrs_minecraft_protocol_clientbound::chat::{ChatTypeId, FilterMask};
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundPlayerChat, PlayerChatBody};
use mcrs_minecraft_text::RawText;

#[derive(Clone, Debug)]
pub struct UnsignedPlayerChat {
    pub sender: Uuid,
    pub content: String,
    pub timestamp: u64,
    pub unsigned_content: Option<RawText<'static>>,
    pub chat_type: ChatTypeId,
    pub sender_name: RawText<'static>,
    pub target_name: Option<RawText<'static>>,
}

impl UnsignedPlayerChat {
    #[must_use]
    pub fn packet(&self, global_index: VarInt) -> ClientboundPlayerChat<'_> {
        ClientboundPlayerChat {
            global_index,
            body: self.body(),
        }
    }

    #[must_use]
    pub fn body(&self) -> PlayerChatBody<'_> {
        PlayerChatBody {
            sender: self.sender,
            index: VarInt(0),
            signature: None,
            content: Bounded(&self.content),
            timestamp: self.timestamp,
            salt: 0,
            last_seen: Bounded(Vec::new()),
            unsigned_content: self.unsigned_content.as_ref().map(RawText::reborrow),
            filter: FilterMask::PassThrough,
            chat_type: self.chat_type,
            sender_name: self.sender_name.reborrow(),
            target_name: self.target_name.as_ref().map(RawText::reborrow),
        }
    }
}
