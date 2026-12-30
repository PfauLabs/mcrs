use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_text::Text;

#[derive(Clone, Debug)]
pub struct DisguisedLine {
    pub message: Text,
    pub chat_type: ChatTypeId,
    pub sender_name: Text,
    pub target_name: Option<Text>,
}
