use alloc::string::String;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_text::Text;

#[derive(Clone, Debug)]
pub struct UnsignedPlayerChat {
    pub sender: Uuid,
    pub content: String,
    pub timestamp: u64,
    pub unsigned_content: Option<Text>,
    pub chat_type: ChatTypeId,
    pub sender_name: Text,
    pub target_name: Option<Text>,
}
